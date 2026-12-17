//! 生命周期管理：单实例、单页面、崩溃后按退避重启、退出时优雅关闭。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tokio::sync::{Mutex, Notify};

use crate::discovery::discover;
use crate::error::BrowserError;
use crate::launch::{EngineProcess, LaunchOptions};
use crate::page::PageSession;
use crate::record::{self, GifResult, RecordingStarted, RecordingState};
use crate::state::{BrowserStateSnapshot, StateSink, StateViewport, CURRENT_DPR};
use crate::stream::{
    self, ColorScheme, DeviceProfile, ScreenshotFrame, StreamGeneration, StreamHandle,
    StreamViewport,
};
use crate::transport::CdpConnection;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
/// 自动收割的唤醒余量：抓帧任务按时刻表在时长上限附近退出，留一点窗口让最后一帧入缓冲。
const AUTO_HARVEST_MARGIN_MS: u64 = 300;
/// 最后一个模型动作后多久回收实例：面板关了、模型也不再调用，进程不该常驻。
/// 实例 = 进程，回收即实例消失；登录态留在 user-data-dir 里，下次调用现场拉起。
const IDLE_TTL: Duration = Duration::from_secs(600);
/// 订阅心跳有效期：前端约每 30 秒续一次；超过这个时长没续就视为窗口已不可见。
const SUBSCRIBER_TTL: Duration = Duration::from_secs(120);
struct Running {
    process: EngineProcess,
    connection: Arc<CdpConnection>,
    page: Arc<PageSession>,
    /// 磁贴缩略图 watcher：挂在这里，Running 被 take 走即 drop 掉它（任务 abort）。
    /// 拉起成功那一刻才装（需要当次 `session_id` 对账），装前为 None。
    thumbnail: Option<stream::ThumbnailWatcher>,
}

struct State {
    running: Option<Running>,
    consecutive_failures: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LifecycleStatus {
    Stopped,
    Starting,
    Running,
    Failed,
}

/// 对外广播的生命周期账本。`version` 与状态迁移在同一把锁内推进，
/// 发送在锁外做；并发迁移的发送顺序可能颠倒，由前端按版本号丢弃旧快照。
struct Lifecycle {
    version: u64,
    status: LifecycleStatus,
    session_id: String,
    epoch: u64,
    url: String,
    title: String,
    /// 磁贴缩略图（`data:image/jpeg;base64,...`）；起流首张生成前为 `None`。
    thumbnail: Option<String>,
    /// 全幅缩略图（未裁剪、保持宽高比）；与 `thumbnail` 同一张截图、同一次生成、同一个清空时机。
    full_thumbnail: Option<String>,
    stream_active: bool,
    failure: Option<String>,
}

impl Lifecycle {
    fn new(version: u64) -> Self {
        Self {
            version,
            status: LifecycleStatus::Stopped,
            session_id: String::new(),
            epoch: 0,
            url: String::new(),
            title: String::new(),
            thumbnail: None,
            full_thumbnail: None,
            stream_active: false,
            failure: None,
        }
    }

    fn snapshot(&self, viewport: StateViewport) -> BrowserStateSnapshot {
        match self.status {
            LifecycleStatus::Stopped => BrowserStateSnapshot::Stopped {
                version: self.version,
            },
            LifecycleStatus::Starting => BrowserStateSnapshot::Starting {
                version: self.version,
            },
            LifecycleStatus::Failed => BrowserStateSnapshot::Failed {
                version: self.version,
                reason: self
                    .failure
                    .clone()
                    .unwrap_or_else(|| "浏览器状态未知".to_string()),
            },
            LifecycleStatus::Running => BrowserStateSnapshot::Running {
                version: self.version,
                session_id: self.session_id.clone(),
                epoch: self.epoch,
                url: self.url.clone(),
                title: self.title.clone(),
                viewport,
                dpr: CURRENT_DPR,
                stream_active: self.stream_active,
                thumbnail: self.thumbnail.clone(),
                full_thumbnail: self.full_thumbnail.clone(),
            },
        }
    }
}

pub struct BrowserManager {
    profile_dir: PathBuf,
    extra_args: Vec<String>,
    state: Mutex<State>,
    /// 拉起闸门：并发工具调用共享同一次启动，不会叠出两个进程。
    /// 锁序：先拿它，再拿 `state`；启动期间的等待不得持 `state`，否则状态广播无法出锁。
    launch_op: Mutex<()>,
    /// 生命周期账本与状态广播。
    lifecycle: Mutex<Lifecycle>,
    /// 快照版本号来源：由登记表注入时全进程共用一条单调序列，实例重建不会退回旧号；
    /// 单测直接构造时为空，退回本实例自己的局部序列。
    version_source: Option<Arc<AtomicU64>>,
    local_version: AtomicU64,
    /// 宿主注入的状态广播落点；未注入时（单测）为空操作。
    state_sink: OnceLock<StateSink>,
    /// 拉起序号，只用于生成不透明的 `sessionId`。
    launch_seq: AtomicU64,
    /// 当前推流的控制块（停止通知、回调与任务句柄）。**与 `state` 分两把锁**：截图任务
    /// 每帧都要拿 `state` 取页面，若共用一把锁，`stop_stream()` 就得等一次截图跑完
    /// （最长 3 秒超时）。回调存在这里，换档重启 screencast 时不用调用方再给一次。
    stream: Mutex<Option<StreamHandle>>,
    /// 起流 / 停流 / 换档重启三个入口的串行闸门。
    ///
    /// 重启期间槽位会被 `take()` 成空：不串行化的话，并发 `stop_stream` 看到空槽直接
    /// 返回、随后新流装入（停流后复活）；并发 `subscribe` 装入的句柄会被覆盖，
    /// 旧任务脱离成孤儿，两条任务同时 ack/emit 同一页面。
    /// 锁序固定：先拿这把，再拿 `stream` 槽锁。
    stream_op: Mutex<()>,
    /// 当前设备档。截图任务每帧读它核对尺寸，换档时改它。
    device: Mutex<DeviceProfile>,
    /// 当前明暗偏好。跟设备档同一层级记账，换档回包要带回给前端对账。
    color_scheme: Mutex<ColorScheme>,
    /// 当前录制（没有在录是 None；已到时自停、等待自动收割的也在这里）。
    /// 用 `Arc` 包一层是为了让延后收割任务只持有槽位本身，不必持有整个 manager。
    recording: Arc<Mutex<Option<RecordingState>>>,
    /// 最近一次到时自动收割完成的 GIF：没有活跃录制时由 `stop_recording` 取走，只能取一次。
    completed_recording: Arc<Mutex<Option<GifResult>>>,
    /// 自动收割已从槽位取走录制、正在编码。手动 stop 撞上这段时间时据此等产物。
    recording_finishing: Arc<AtomicBool>,
    /// 自动收割收尾（成功入槽或失败清槽）后唤醒等待中的手动 stop。
    recording_finished: Arc<Notify>,
    /// 推流订阅者：键是窗口标签，值是最近一次心跳时间。
    ///
    /// `0 → 1` 起 screencast，`1 → 0` 立即停推流但保留进程与页面；
    /// 超时未续心跳的订阅者由后台维护循环清理。
    subscribers: Mutex<BTreeMap<String, Instant>>,
    /// 最近一次「用户可感知的动作」时间：模型工具调用、面板点击/标注等。
    /// 只影响空闲回收，不因面板打开而续命。
    last_activity: Mutex<Instant>,
}

impl BrowserManager {
    pub fn new(profile_dir: PathBuf) -> Self {
        Self::build(profile_dir, None)
    }

    /// 登记表创建实例：版本号从进程级单调源取，保证实例重建后首个快照仍大于前端
    /// 已经见过的版本号；否则前端按版本去重会把新实例的 Starting/Running 全丢掉。
    pub(crate) fn new_in_registry(profile_dir: PathBuf, version_source: Arc<AtomicU64>) -> Self {
        Self::build(profile_dir, Some(version_source))
    }

    fn build(profile_dir: PathBuf, version_source: Option<Arc<AtomicU64>>) -> Self {
        let initial_version = version_source
            .as_ref()
            .map(|source| source.fetch_add(1, Ordering::Relaxed) + 1)
            .unwrap_or(0);
        Self {
            profile_dir,
            extra_args: Vec::new(),
            state: Mutex::new(State {
                running: None,
                consecutive_failures: 0,
            }),
            launch_op: Mutex::new(()),
            lifecycle: Mutex::new(Lifecycle::new(initial_version)),
            version_source,
            local_version: AtomicU64::new(0),
            state_sink: OnceLock::new(),
            launch_seq: AtomicU64::new(0),
            stream: Mutex::new(None),
            stream_op: Mutex::new(()),
            device: Mutex::new(DeviceProfile::Desktop),
            color_scheme: Mutex::new(ColorScheme::Light),
            recording: Arc::new(Mutex::new(None)),
            completed_recording: Arc::new(Mutex::new(None)),
            recording_finishing: Arc::new(AtomicBool::new(false)),
            recording_finished: Arc::new(Notify::new()),
            subscribers: Mutex::new(BTreeMap::new()),
            last_activity: Mutex::new(Instant::now()),
        }
    }

    /// 安装状态广播落点；重复调用忽略后来者。
    pub fn set_state_sink(&self, sink: StateSink) {
        let _ = self.state_sink.set(sink);
    }

    /// 广播在状态锁外进行：送事件失败或宿主未注入都不影响生命周期推进。
    fn publish_snapshot(&self, snapshot: BrowserStateSnapshot) {
        if let Some(sink) = self.state_sink.get() {
            sink(snapshot);
        }
    }

    /// 不透明会话标识：每次成功拉起重新生成，进程存活期间不变。
    fn next_session_id(&self) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let seq = self.launch_seq.fetch_add(1, Ordering::Relaxed) + 1;
        format!("{nanos:x}-{seq}")
    }

    /// 取下一个快照版本号：注入单调源时全进程递增，未注入（单测）时退回局部序列。
    fn next_version(&self) -> u64 {
        match &self.version_source {
            Some(source) => source.fetch_add(1, Ordering::Relaxed) + 1,
            None => self.local_version.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }

    async fn state_viewport(&self) -> StateViewport {
        StateViewport::of(self.device().await, self.color_scheme().await)
    }

    async fn emit_starting(&self) {
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            lifecycle.status = LifecycleStatus::Starting;
            lifecycle.failure = None;
            lifecycle.version = self.next_version();
            BrowserStateSnapshot::Starting {
                version: lifecycle.version,
            }
        };
        self.publish_snapshot(snapshot);
    }

    async fn emit_running_started(&self) -> String {
        let viewport = self.state_viewport().await;
        let session_id = self.next_session_id();
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            lifecycle.status = LifecycleStatus::Running;
            lifecycle.session_id = session_id.clone();
            lifecycle.epoch = 0;
            lifecycle.stream_active = false;
            lifecycle.url.clear();
            lifecycle.title.clear();
            lifecycle.thumbnail = None;
            lifecycle.full_thumbnail = None;
            lifecycle.failure = None;
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
        session_id
    }

    async fn emit_failed(&self, reason: String) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            lifecycle.status = LifecycleStatus::Failed;
            lifecycle.stream_active = false;
            lifecycle.failure = Some(reason);
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    async fn emit_stopped(&self) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status == LifecycleStatus::Stopped {
                return;
            }
            lifecycle.status = LifecycleStatus::Stopped;
            lifecycle.stream_active = false;
            lifecycle.failure = None;
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    /// 推流槽位变化：`bump_epoch` 只在真的 spawn 出新 screencast 任务时为真。
    ///
    /// 非强制模式仅在 `streamActive` 真变化时才升版本；避免无关快照把前端
    /// 的自动起流去重键推着走。
    async fn set_stream_active(&self, active: bool, bump_epoch: bool) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status != LifecycleStatus::Running {
                return;
            }
            if !bump_epoch && lifecycle.stream_active == active {
                return;
            }
            if bump_epoch {
                lifecycle.epoch = lifecycle.epoch.saturating_add(1);
            }
            lifecycle.stream_active = active;
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    /// 档位或明暗变化后重播当前 running 快照（字段确实变了才调用）。
    async fn emit_running_viewport(&self) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status != LifecycleStatus::Running {
                return;
            }
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    /// 起一代新推流：升 epoch、标记推流活跃并广播，返回随帧下发的世代标识。
    ///
    /// 必须在新任务 `spawn` 之前调用：帧里的 `(sessionId, epoch)` 与生命周期账本
    /// 同一来源，前端才能按两者认领。
    async fn begin_stream_generation(&self) -> StreamGeneration {
        if let Some(generation) = self.bump_epoch_and_activate().await {
            return generation;
        }
        // 非 running 时不起流，世代取账本当前值（不会产生可认领的新帧）。
        let lifecycle = self.lifecycle.lock().await;
        StreamGeneration {
            session_id: lifecycle.session_id.clone(),
            epoch: lifecycle.epoch,
        }
    }

    /// 升一代并标记推流活跃；非 running 时返回 `None`。
    async fn bump_epoch_and_activate(&self) -> Option<StreamGeneration> {
        let viewport = self.state_viewport().await;
        let (snapshot, generation) = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status != LifecycleStatus::Running {
                return None;
            }
            lifecycle.epoch = lifecycle.epoch.saturating_add(1);
            lifecycle.stream_active = true;
            lifecycle.version = self.next_version();
            let generation = StreamGeneration {
                session_id: lifecycle.session_id.clone(),
                epoch: lifecycle.epoch,
            };
            (lifecycle.snapshot(viewport), generation)
        };
        self.publish_snapshot(snapshot);
        Some(generation)
    }

    /// 当前视口 + 地址 + 世代。热重连与换档回包共用，保证前端拿到的对账字段同源。
    async fn viewport_now(&self) -> StreamViewport {
        let viewport = self.state_viewport().await;
        let lifecycle = self.lifecycle.lock().await;
        let mut out = StreamViewport::of_with_scheme(viewport.device, viewport.color_scheme);
        out.url = lifecycle.url.clone();
        out.title = lifecycle.title.clone();
        out.session_id = lifecycle.session_id.clone();
        out.epoch = lifecycle.epoch;
        out
    }

    /// 记下导航后的地址与标题，并在值真的变化时广播 running 快照。
    ///
    /// 磁贴只读 `browser.state` / `browser_get_state`，不订阅帧；不广播的话，
    /// 磁贴要等下一次无关状态迁移才看得到新地址。
    pub async fn remember_location(&self, url: String, title: String) {
        self.apply_location(Some(url), Some(title)).await;
    }

    /// 页面自身跳转（页内点链接，不经过命令层）后更新地址；标题等命令层回读时再刷新。
    pub async fn remember_navigated_url(&self, url: String) {
        if url.is_empty() {
            return;
        }
        self.apply_location(Some(url), None).await;
    }

    /// 写入已知地址/标题；只有值变化才升版本广播，避免重复快照推动前端去重键。
    async fn apply_location(&self, url: Option<String>, title: Option<String>) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status != LifecycleStatus::Running {
                return;
            }
            let mut changed = false;
            if let Some(url) = url {
                if lifecycle.url != url {
                    lifecycle.url = url;
                    changed = true;
                }
            }
            if let Some(title) = title {
                if lifecycle.title != title {
                    lifecycle.title = title;
                    changed = true;
                }
            }
            if !changed {
                return;
            }
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    /// 写入两张缩略图（方形磁贴图 + 全幅图）并广播 running 快照：只认拉起时的
    /// `session_id`，且账本仍在 Running。
    ///
    /// 两张图出自同一张截图、同一次生成，一起落账、一起广播，不存在只换了一张的中间态。
    /// watcher 挂在 Running 上，随实例换代；旧实例的图若在新实例拉起后才抓完，
    /// 会在这里被挡下，不会覆盖新图。检查与落账同一把账本锁，不存在先查后写的窗口。
    pub async fn remember_thumbnail(
        &self,
        session_id: &str,
        thumbnail: String,
        full_thumbnail: String,
    ) {
        let viewport = self.state_viewport().await;
        let snapshot = {
            let mut lifecycle = self.lifecycle.lock().await;
            if lifecycle.status != LifecycleStatus::Running || lifecycle.session_id != session_id {
                return;
            }
            lifecycle.thumbnail = Some(thumbnail);
            lifecycle.full_thumbnail = Some(full_thumbnail);
            lifecycle.version = self.next_version();
            lifecycle.snapshot(viewport)
        };
        self.publish_snapshot(snapshot);
    }

    /// 换档后补拍缩略图：不等下一次导航，直接按当前（已校验落定的）视口抓一张，
    /// 产出两张图一起落账。失败只记日志，不影响换档本身的结果。
    async fn spawn_thumbnail_refresh(self: &Arc<Self>, page: &Arc<PageSession>) {
        let session_id = self.lifecycle.lock().await.session_id.clone();
        let manager = Arc::downgrade(self);
        let page = page.clone();
        tokio::spawn(async move {
            if let Err(err) =
                stream::capture_and_publish_thumbnail(&manager, &page, &session_id).await
            {
                log::warn!("[LLM 浏览器] 跳过 任务=磁贴缩略图 原因={err}");
            }
        });
    }

    /// 只读快照：绝不拉起。发现实例已死时只收尸并广播 `failed`，不重启。
    pub async fn snapshot(&self) -> BrowserStateSnapshot {
        let _ = self.try_get_running().await;
        let viewport = self.state_viewport().await;
        let lifecycle = self.lifecycle.lock().await;
        lifecycle.snapshot(viewport)
    }

    /// 当前是否有活着的浏览器运行（连接未关、进程还在）。
    ///
    /// 与 [`Self::ensure_running`] / [`Self::try_get_running`] 的存活判据同一口径。
    pub async fn is_running(&self) -> bool {
        let mut state = self.state.lock().await;
        state
            .running
            .as_mut()
            .is_some_and(|running| !running.connection.is_closed() && running.process.is_alive())
    }

    /// 订阅截图推流（`browser_stream_start` 的后端语义）。
    ///
    /// 同一窗口重复调用幂等：订阅集合去重，已有推流直接回当前视口并热重连；
    /// 只有 `0 → 1` 才真正起 screencast（同时沿用 P1 的起流首帧补拍）。
    /// 没有存活实例时返回 `NotRunning`——订阅入口绝不拉起进程。
    pub async fn subscribe<F>(
        self: &Arc<Self>,
        key: &str,
        on_frame: F,
    ) -> Result<StreamViewport, BrowserError>
    where
        F: Fn(ScreenshotFrame) + Send + Sync + 'static,
    {
        let _op = self.stream_op.lock().await;
        self.subscribers
            .lock()
            .await
            .insert(key.to_string(), Instant::now());
        self.touch_activity().await;
        if self.stream.lock().await.is_some() {
            return Ok(self.viewport_now().await);
        }
        match self.start_stream_locked(Arc::new(on_frame)).await {
            Ok(viewport) => Ok(viewport),
            Err(err) => {
                self.subscribers.lock().await.remove(key);
                Err(err)
            }
        }
    }

    /// 退订：最后一个订阅者离开时立即停推流，进程与页面状态原样保留。
    pub async fn unsubscribe(&self, key: &str) {
        let _op = self.stream_op.lock().await;
        let empty = {
            let mut subscribers = self.subscribers.lock().await;
            subscribers.remove(key);
            subscribers.is_empty()
        };
        if empty {
            self.stop_stream_locked().await;
        }
    }

    /// 续订阅心跳；返回 `false` 表示该窗口已不在订阅集合（前端应重新订阅）。
    pub async fn touch_subscriber(&self, key: &str) -> bool {
        let mut subscribers = self.subscribers.lock().await;
        match subscribers.get_mut(key) {
            Some(at) => {
                *at = Instant::now();
                true
            }
            None => false,
        }
    }

    /// 记录一次用户可感知的活动（模型工具调用、面板点击/标注），重置空闲回收计时。
    pub async fn touch_activity(&self) {
        *self.last_activity.lock().await = Instant::now();
    }

    /// 最近一次活动时间；进程并发上限回收按它挑最久未用的进程。
    pub async fn last_activity_at(&self) -> Instant {
        *self.last_activity.lock().await
    }

    /// 显式关闭：停录、停推流、关进程。登录态在持久化 profile 里，下次调用直接复用。
    pub async fn close(&self) {
        self.shutdown().await;
    }

    /// 已持有 `stream_op` 的起流实现：按 manager 当前设备档起一条新推流。
    async fn start_stream_locked(
        self: &Arc<Self>,
        callback: stream::FrameCallback,
    ) -> Result<StreamViewport, BrowserError> {
        // 正常调用时槽位为空；保留一次收口以防并发自愈留下的残流。
        self.stop_stream_locked().await;
        let page = self
            .try_get_running()
            .await
            .ok_or(BrowserError::NotRunning)?;
        let mut device = self.device().await;
        // 页面账本可能落后于 manager：起流前只下发设备档 metrics 对齐，不做校验截图。
        // 起流走的是 screencast 串流，首帧由推流/补拍产生；在这里额外抓一帧
        // Page.captureScreenshot 既拖慢订阅，页面忙时还会超时把面板打成「出错了」。
        let previous_device = page.device_profile();
        if device != previous_device {
            // 录制中换档会让在录的帧尺寸对不上首帧，直接拒绝。
            self.ensure_device_change_allowed().await?;
            if let Err(err) = stream::apply_device(&page, device).await {
                match err {
                    BrowserError::Closed | BrowserError::Pipe { .. } => {
                        *self.device.lock().await = page.device_profile();
                        return Err(err);
                    }
                    err => {
                        // 下发 metrics 失败不阻断起流：按页面实际档位继续。
                        let actual = page.device_profile();
                        *self.device.lock().await = actual;
                        log::warn!(
                            "[LLM 浏览器] 失败 任务=起流对齐设备档 目标={device:?} 实际={actual:?} 原因={err} 动作=按实际档位继续起流"
                        );
                        device = actual;
                    }
                }
            }
        }
        // 明暗跟档位同一层级：起流时把当前偏好下发一遍，失败只记 warn，不阻断推流。
        let scheme = self.color_scheme().await;
        if let Err(err) = stream::apply_color_scheme(&page, scheme).await {
            log::warn!(
                "[LLM 浏览器] 跳过 任务=起流时下发明暗偏好 偏好={scheme:?} 原因={err}"
            );
        }
        // 先升世代再 spawn：新任务的每一帧都带这次返回的 `(sessionId, epoch)`。
        let generation = self.begin_stream_generation().await;
        let handle = stream::spawn(self, page.clone(), callback, generation.clone());
        *self.stream.lock().await = Some(handle);
        let mut viewport =
            StreamViewport::of_with_scheme(device, scheme).with_generation(&generation);
        // 起流时读一次地址：面板挂载即可回填，不必等首帧；失败不阻断推流。
        match page.read_location().await {
            Ok(location) => {
                viewport.url = location.url.clone();
                viewport.title = location.title.clone();
                self.remember_location(location.url, location.title).await;
            }
            Err(err) => log::warn!("[LLM 浏览器] 跳过 任务=起流读取页面地址 原因={err}"),
        }
        self.touch_activity().await;
        Ok(viewport)
    }

    /// 清掉超时未续心跳的订阅；全部超时则停推流（进程保留）。
    pub(crate) async fn expire_subscribers(&self) {
        let _op = self.stream_op.lock().await;
        let expired: Vec<String> = {
            let mut subscribers = self.subscribers.lock().await;
            let now = Instant::now();
            let mut expired = Vec::new();
            subscribers.retain(|key, at| {
                let fresh = now.saturating_duration_since(*at) < SUBSCRIBER_TTL;
                if !fresh {
                    expired.push(key.clone());
                }
                fresh
            });
            expired
        };
        if expired.is_empty() {
            return;
        }
        for key in &expired {
            log::info!("[LLM 浏览器] 跳过 任务=推流订阅 原因=心跳超时 窗口={key}");
        }
        let empty = self.subscribers.lock().await.is_empty();
        if empty && self.stream.lock().await.is_some() {
            self.stop_stream_locked().await;
            log::info!("[LLM 浏览器] 完成 任务=停止推流 原因=订阅者已全部离开 进程=保留");
        }
    }

    /// 空闲可回收判定：未录制、无订阅、超过空闲上限且进程存活，返回已空闲时长。
    /// 真正关闭由登记表在锁外执行，避免优雅关闭拖住其他实例的拉起与删除。
    pub(crate) async fn idle_reclaim_elapsed(&self) -> Option<Duration> {
        if self.is_recording().await || self.has_subscribers().await {
            return None;
        }
        let idle = self.last_activity_at().await.elapsed();
        if idle < IDLE_TTL || !self.is_running().await {
            return None;
        }
        Some(idle)
    }

    /// 是否有登记在册的推流订阅者（含尚未清理的超时登记）。
    pub(crate) async fn has_subscribers(&self) -> bool {
        !self.subscribers.lock().await.is_empty()
    }

    /// 当前设备档。
    pub async fn device(&self) -> DeviceProfile {
        *self.device.lock().await
    }

    /// 当前明暗偏好。
    pub async fn color_scheme(&self) -> ColorScheme {
        *self.color_scheme.lock().await
    }

    /// 换设备档：同档直接返回当前值，什么都不做（前端切档会高频调用，必须廉价）。
    ///
    /// 换档时机严格串行：停旧 screencast → 下发新 metrics 并校验 → 按新尺寸重开；
    /// 校验失败整条失败（CDP 与账本一起回滚），随后按旧档恢复预览。
    pub async fn set_device(self: &Arc<Self>, device: DeviceProfile) -> Result<StreamViewport, BrowserError> {
        self.set_device_with_scheme(device, None).await
    }

    /// 换设备档并可同时定明暗偏好（`None` 表示保持当前偏好不动）。
    ///
    /// 同档同偏好（或只换档不带偏好）时只在档位真变了才动页面；只改偏好不触发
    /// 布局落定与首帧校验——那是档位尺寸变化才需要的动作，偏好不改尺寸。
    pub async fn set_device_with_scheme(
        self: &Arc<Self>,
        device: DeviceProfile,
        color_scheme: Option<ColorScheme>,
    ) -> Result<StreamViewport, BrowserError> {
        let current_device = self.device().await;
        let current_scheme = self.color_scheme().await;
        let target_scheme = color_scheme.unwrap_or(current_scheme);
        if current_device == device && target_scheme == current_scheme {
            return Ok(self.viewport_now().await);
        }
        if device != current_device {
            self.ensure_device_change_allowed().await?;
        }
        let page = self
            .try_get_running()
            .await
            .ok_or(BrowserError::NotRunning)?;
        if device != current_device {
            // 切档必须串行：先停旧 screencast（旧 maxWidth/maxHeight）并等它真正退出，
            // 再改 metrics 并校验，最后按新尺寸重开。否则旧流会带着旧 maxWidth 在
            // 新 metrics 下继续出帧，被压成脏尺寸后整帧丢弃（AGY 复核的交叉缩放）。
            let _op = self.stream_op.lock().await;
            log::info!(
                target: "p_ai",
                "[LLM 浏览器] 开始 任务=切换设备档 目标={device:?} 动作=停旧流并等退出"
            );
            let resume = self.stop_stream_for_switch_locked().await;
            // 校验不通过就整条失败：档位不写入、page 侧账本与 CDP 档位一起回滚，
            // 回执也不报目标档（#290 D2 的硬约束）。回滚逻辑在 stream::switch_device_verified。
            if let Err(err) =
                stream::switch_device_verified(&*page, device, page.device_profile()).await
            {
                *self.device.lock().await = page.device_profile();
                // 校验失败时 CDP 已回滚到旧档：把预览恢复回来，别让面板黑着。
                if let Some(callback) = resume {
                    self.spawn_stream_locked(page.clone(), callback).await;
                }
                return Err(err);
            }
            *self.device.lock().await = device;
            let resumed_generation = match resume {
                Some(callback) => Some(self.spawn_stream_locked(page.clone(), callback).await),
                None => None,
            };
            log::info!(
                target: "p_ai",
                "[LLM 浏览器] 完成 任务=切换设备档 设备={device:?} 动作=按新尺寸重开推流"
            );
            // 明暗不改尺寸，放在重开之后下发，不影响上面的串行顺序。
            if target_scheme != current_scheme {
                stream::apply_color_scheme(&page, target_scheme).await?;
                *self.color_scheme.lock().await = target_scheme;
            }
            // 切档成功必须让所有观察者看到新视口；重开过推流时世代已在 spawn 前推进。
            if resumed_generation.is_none() {
                self.emit_running_viewport().await;
            }
            // 换档改了视口尺寸，旧缩略图的宽高比对不上新档：异步补拍两张缩略图，
            // 不串流的 Web/VS Code 面板靠它换画面。校验已等过布局落定，抓到的就是新档尺寸。
            self.spawn_thumbnail_refresh(&page).await;
            return Ok(self.viewport_now().await);
        }
        if target_scheme != current_scheme {
            stream::apply_color_scheme(&page, target_scheme).await?;
            *self.color_scheme.lock().await = target_scheme;
            self.emit_running_viewport().await;
        }
        Ok(self.viewport_now().await)
    }

    /// 停掉当前推流并等它退出（停不掉就终止任务、主动停 screencast）。
    pub async fn stop_stream(&self) {
        let _op = self.stream_op.lock().await;
        self.stop_stream_locked().await;
    }

    /// 已持有 `stream_op` 的停流实现；供 `subscribe` / `unsubscribe` 内部复用，避免重复加锁。
    async fn stop_stream_locked(&self) {
        let handle = self.stream.lock().await.take();
        let Some(handle) = handle else {
            return;
        };
        handle.request_stop();
        Self::drain_stream(handle).await;
        self.set_stream_active(false, false).await;
    }

    /// 已持有 `stream_op`：停掉当前推流并取回回调，供切档后按新尺寸重开。
    ///
    /// 返回 `None` 表示本来就没在推流，切档后也不必起流。
    async fn stop_stream_for_switch_locked(&self) -> Option<stream::FrameCallback> {
        let handle = self.stream.lock().await.take()?;
        let callback = handle.callback.clone();
        handle.request_stop();
        Self::drain_stream(handle).await;
        Some(callback)
    }

    /// 已持有 `stream_op`：用原回调在 `page` 上按当前档位重开推流并装入槽位。
    ///
    /// 先升世代再 spawn：面板收到换档回包时，新世代的帧已经可以认领。
    async fn spawn_stream_locked(
        self: &Arc<Self>,
        page: Arc<PageSession>,
        callback: stream::FrameCallback,
    ) -> StreamGeneration {
        let generation = self.begin_stream_generation().await;
        let next = stream::spawn(self, page, callback, generation.clone());
        *self.stream.lock().await = Some(next);
        generation
    }

    /// 等推流任务退出；超时就终止任务并主动发 `Page.stopScreencast`。
    ///
    /// 不能只置标志就走人：旧任务若晚一步发 stop，会把新任务的 screencast 停掉。
    /// `abort()` 只是请求，必须再 `await` 真正收口，否则它仍可能在旧 worker 上跑到
    /// `run()` 末尾的 `stopScreencast`，而新任务已经 start。
    async fn drain_stream(handle: StreamHandle) {
        let StreamHandle {
            mut done, page, ..
        } = handle;
        if tokio::time::timeout(stream::STREAM_JOIN_TIMEOUT, &mut done)
            .await
            .is_err()
        {
            log::warn!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=等待推流退出 原因=超时 动作=终止任务并主动停 screencast"
            );
            done.abort();
            let _ = (&mut done).await;
            let _ = page.call("Page.stopScreencast", json!({})).await;
        }
    }

    /// 推流任务自己收工时清槽：只有槽里还是自己那条才清，避免误伤刚重启的新流。
    ///
    /// 自行收工（进程崩溃、回退路径退出）时同步收口状态：进程已死由
    /// [`Self::try_get_running`] 收尸并广播 `failed`；进程还活着只落回 `streamActive=false`。
    pub(crate) async fn clear_stream(&self, id: u64) {
        let owned = {
            let mut slot = self.stream.lock().await;
            if slot.as_ref().is_some_and(|current| current.id == id) {
                *slot = None;
                true
            } else {
                false
            }
        };
        if !owned {
            return;
        }
        if self.try_get_running().await.is_some() {
            self.set_stream_active(false, false).await;
        }
    }

    /// screencast 原地自愈重启后升一代并返回新世代；`Lagged` 重启的补拍帧据此打标。
    pub(crate) async fn note_stream_restarted(&self) -> Option<StreamGeneration> {
        self.bump_epoch_and_activate().await
    }

    /// 是否有正在录制的 GIF（已到时自停、等停录取走的不算）。
    pub async fn is_recording(&self) -> bool {
        self.recording
            .lock()
            .await
            .as_ref()
            .is_some_and(|state| state.is_active())
    }

    /// 录制中禁止换设备档：这是明确口径，不靠「编码时按实际尺寸处理」兜。
    /// 页面导航不拦（见 record 模块头注释）。
    async fn ensure_device_change_allowed(&self) -> Result<(), BrowserError> {
        if self.is_recording().await {
            return Err(BrowserError::Cdp {
                method: "Emulation.setDeviceMetricsOverride".to_string(),
                message: "GIF 录制中不能换设备档，请先停止录制".to_string(),
            });
        }
        Ok(())
    }

    /// 开始录制（默认参数：10fps、最长 15 秒）。回执带录制 id 与本次实际上限。
    pub async fn start_recording(
        &self,
        output_dir: PathBuf,
    ) -> Result<RecordingStarted, BrowserError> {
        self.start_recording_with_options(output_dir, None, None).await
    }

    /// 开始录制（可指定帧率/时长，均钳到硬上限内）。录制中重复开始直接拒绝。
    ///
    /// 到点后由本实例自己延后收割（见 [`Self::schedule_auto_harvest`]），不依赖外部 stop。
    pub async fn start_recording_with_options(
        &self,
        output_dir: PathBuf,
        fps: Option<u32>,
        duration_ms: Option<u64>,
    ) -> Result<RecordingStarted, BrowserError> {
        if self.is_recording().await {
            return Err(BrowserError::Cdp {
                method: "browser_recording_start".to_string(),
                message: "已在录制中，请先停止当前录制".to_string(),
            });
        }
        // 上一段已到时自停：走自动收割同一路径落盘并放进完成槽位，不能像以前那样直接丢帧——
        // 产物可能还等着晚一步的 stop 来取。
        let stale = {
            let mut slot = self.recording.lock().await;
            if slot.as_ref().is_some_and(|current| current.is_active()) {
                return Err(BrowserError::Cdp {
                    method: "browser_recording_start".to_string(),
                    message: "已在录制中，请先停止当前录制".to_string(),
                });
            }
            slot.take()
        };
        if let Some(stale) = stale {
            harvest_into_slot(
                stale,
                self.completed_recording.clone(),
                self.recording_finishing.clone(),
                self.recording_finished.clone(),
            )
            .await;
        }
        std::fs::create_dir_all(&output_dir).map_err(|err| BrowserError::Profile {
            reason: format!(
                "录制输出目录准备失败 {}：{err}",
                output_dir.display()
            ),
        })?;
        let page = self
            .try_get_running()
            .await
            .ok_or(BrowserError::NotRunning)?;
        let fps = record::clamp_fps(fps);
        let duration_ms = record::clamp_duration_ms(duration_ms);
        let id = format!(
            "rec-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis())
                .unwrap_or(0)
        );
        let state = RecordingState::spawn(page, id.clone(), fps, duration_ms, output_dir);
        // 起任务后复查一次槽位：并发的两次 start 只有第一个能占住，第二个当场停掉自己起的任务。
        {
            let mut slot = self.recording.lock().await;
            if slot.as_ref().is_some_and(|current| current.is_active()) {
                state.stop.store(true, Ordering::Release);
                return Err(BrowserError::Cdp {
                    method: "browser_recording_start".to_string(),
                    message: "已在录制中，请先停止当前录制".to_string(),
                });
            }
            *slot = Some(state);
        }
        self.schedule_auto_harvest(id.clone(), duration_ms);
        log::info!(
            "[LLM 浏览器] 开始 任务=GIF 录制 id={id} fps={fps} 最长毫秒={duration_ms}"
        );
        Ok(RecordingStarted {
            id,
            max_duration_ms: duration_ms,
            fps,
        })
    }

    /// 到点自动收割：睡到「实际钳过的时长 + 余量」后，从槽位取走同一段录制并按手动 stop
    /// 的同一编码路径落盘。取槽前核对 id，避免误收同一实例上新开的那段录制。
    fn schedule_auto_harvest(&self, recording_id: String, duration_ms: u64) {
        let recording = self.recording.clone();
        let completed = self.completed_recording.clone();
        let finishing = self.recording_finishing.clone();
        let finished_notify = self.recording_finished.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(
                duration_ms.saturating_add(AUTO_HARVEST_MARGIN_MS),
            ))
            .await;
            let state = {
                let mut slot = recording.lock().await;
                if !slot
                    .as_ref()
                    .is_some_and(|current| current.id == recording_id)
                {
                    return;
                }
                let Some(state) = slot.take() else {
                    return;
                };
                finishing.store(true, Ordering::Release);
                state
            };
            harvest_into_slot(state, completed, finishing, finished_notify).await;
        });
    }

    /// 停止录制并编码落盘，回产物信息。
    ///
    /// 三条成功路径：手动抢到录制 → 当场编码返回；自动收割已经抢走并在编码 → 等它入完成
    /// 槽位再取；没有活跃录制但自动产物还没被取 → 直接从完成槽位取。产物只能取一次。
    pub async fn stop_recording(&self) -> Result<GifResult, BrowserError> {
        let taken = self.recording.lock().await.take();
        if let Some(state) = taken {
            return finish_recording(state, GifFinishTrigger::Manual).await;
        }
        if let Some(gif) = self.completed_recording.lock().await.take() {
            return Ok(gif);
        }
        if self.recording_finishing.load(Ordering::Acquire) {
            while tokio::time::timeout(
                Duration::from_secs(10),
                self.recording_finished.notified(),
            )
            .await
            .is_ok()
            {
                if let Some(gif) = self.completed_recording.lock().await.take() {
                    return Ok(gif);
                }
                if !self.recording_finishing.load(Ordering::Acquire) {
                    break;
                }
            }
        }
        Err(BrowserError::Cdp {
            method: "browser_recording_stop".to_string(),
            message: "当前没有进行中的录制".to_string(),
        })
    }

    /// 保证浏览器在跑并返回当前唯一页面；并发调用共享同一页面。
    ///
    /// **只允许模型侧工具调用**：没有存活实例就现场拉起。前端查询、订阅、
    /// 推流一律走 [`Self::try_get_running`]，否则用户点开面板就会开机。
    pub async fn ensure_running(self: &Arc<Self>) -> Result<Arc<PageSession>, BrowserError> {
        // 模型每次调用都算活动：空闲计时从最后一次真实使用开始算。
        self.touch_activity().await;
        let _op = self.launch_op.lock().await;
        {
            let mut state = self.state.lock().await;
            if let Some(running) = state.running.as_mut() {
                if !running.connection.is_closed() && running.process.is_alive() {
                    return Ok(running.page.clone());
                }
                log::warn!("[LLM 浏览器] 开始 任务=重启浏览器 原因=连接已断开");
            }
            // stale 在块末 drop：它身上的缩略图 watcher 跟着 abort，不必另行清理。
            if let Some(mut stale) = state.running.take() {
                stale.process.kill();
            }
        }

        self.emit_starting().await;
        match self.launch().await {
            Ok(page) => {
                let session_id = self.emit_running_started().await;
                // watcher 装进 Running：不依赖推流订阅，没开面板也有首图与导航图；
                // 之后随 running.take() 析构自动结束。
                let mut state = self.state.lock().await;
                if let Some(running) = state.running.as_mut() {
                    let page = running.page.clone();
                    running.thumbnail = Some(stream::spawn_thumbnail_watcher(
                        Arc::downgrade(self),
                        page,
                        session_id,
                    ));
                }
                Ok(page)
            }
            Err(err) => {
                self.emit_failed(err.to_string()).await;
                Err(err)
            }
        }
    }

    /// 取当前存活实例；**绝不拉起**。实例已死时只收尸并广播 `failed`。
    pub async fn try_get_running(&self) -> Option<Arc<PageSession>> {
        let stale = {
            let mut state = self.state.lock().await;
            let alive = state.running.as_mut().is_some_and(|running| {
                !running.connection.is_closed() && running.process.is_alive()
            });
            if alive {
                return state.running.as_ref().map(|running| running.page.clone());
            }
            state.running.take()
        };
        let mut stale = stale?;
        stale.process.kill();
        log::warn!(
            "[LLM 浏览器] 完成 任务=收尸 原因=浏览器进程已退出或连接已断开"
        );
        self.emit_failed("浏览器进程已退出或连接已断开".to_string())
            .await;
        None
    }

    async fn launch(&self) -> Result<Arc<PageSession>, BrowserError> {
        let failures = self.state.lock().await.consecutive_failures;
        if failures > 0 {
            let exponent = failures.min(5) - 1;
            let delay = Duration::from_millis(250u64 << exponent).min(Duration::from_secs(5));
            log::info!(
                "[LLM 浏览器] 开始 任务=退避重试 失败次数={failures} 等待毫秒={}",
                delay.as_millis()
            );
            tokio::time::sleep(delay).await;
        }

        let discovery = discover();
        if discovery.found.is_empty() {
            self.state.lock().await.consecutive_failures = failures.saturating_add(1);
            return Err(BrowserError::NoBrowserFound {
                searched: discovery.searched,
            });
        }

        let mut reasons = Vec::new();
        for executable in discovery.found {
            match self.launch_one(&executable).await {
                Ok(running) => {
                    let page = running.page.clone();
                    let mut state = self.state.lock().await;
                    state.consecutive_failures = 0;
                    state.running = Some(running);
                    return Ok(page);
                }
                Err(err) => {
                    log::warn!(
                        "[LLM 浏览器] 失败 任务=启动候选 路径={} 原因={err}",
                        executable.display()
                    );
                    reasons.push(err.to_string());
                }
            }
        }
        self.state.lock().await.consecutive_failures = failures.saturating_add(1);
        Err(BrowserError::AllCandidatesFailed { reasons })
    }

    async fn launch_one(&self, executable: &PathBuf) -> Result<Running, BrowserError> {
        let options = LaunchOptions {
            executable: executable.clone(),
            user_data_dir: self.profile_dir.clone(),
            extra_args: self.extra_args.clone(),
        };
        let mut process = EngineProcess::spawn(&options)?;
        let (reader, writer) = process.take_pipes();
        let connection = CdpConnection::connect(reader, writer);

        let version = match tokio::time::timeout(
            HANDSHAKE_TIMEOUT,
            connection.call("Browser.getVersion", json!({})),
        )
        .await
        {
            Ok(Ok(version)) => version,
            Ok(Err(err)) => {
                process.kill();
                return Err(err);
            }
            Err(_) => {
                process.kill();
                return Err(BrowserError::Timeout {
                    operation: "等待浏览器握手".to_string(),
                });
            }
        };
        let product = version
            .get("product")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("未知版本");
        let page = match PageSession::open(connection.clone(), "about:blank").await {
            Ok(page) => page,
            Err(err) => {
                process.kill();
                return Err(err);
            }
        };
        log::info!(
            "[LLM 浏览器] 完成 任务=启动浏览器 路径={} 版本={product} 进程={}",
            executable.display(),
            process.pid()
        );
        Ok(Running {
            process,
            connection,
            page: Arc::new(page),
            thumbnail: None,
        })
    }

    /// 先 `Browser.close`，等进程自行退出；超时才落到作业对象强杀。
    pub async fn shutdown(&self) {
        // 与拉起互斥：退出过程中不允许再有新的启动把进程塞回来。
        let _launch = self.launch_op.lock().await;
        // 进程要没了：订阅与空闲计时一起归零，下次工具调用重新绑定。
        self.subscribers.lock().await.clear();
        *self.last_activity.lock().await = Instant::now();
        // 先停推流与录制：否则截图任务会在关连接的同时继续发命令。
        // 退出时录制的帧直接丢弃不编码——进程都要没了，产物来不及交到用户手里。
        if let Some(state) = self.recording.lock().await.take() {
            state.stop.store(true, Ordering::Release);
        }
        self.stop_stream().await;
        let running = self.state.lock().await.running.take();
        let Some(running) = running else {
            self.emit_stopped().await;
            return;
        };
        let Running {
            mut process,
            connection,
            page,
            thumbnail,
        } = running;
        drop(page);
        // watcher 随 Running 析构：显式 drop 在关进程前 abort 它，免得它还在抓图。
        drop(thumbnail);

        let closed = tokio::time::timeout(
            CLOSE_TIMEOUT,
            connection.call("Browser.close", json!({})),
        )
        .await;
        match closed {
            Ok(Ok(_)) => log::info!("[LLM 浏览器] 完成 任务=Browser.close"),
            Ok(Err(err)) => log::warn!("[LLM 浏览器] 跳过 任务=Browser.close 原因={err}"),
            Err(_) => log::warn!("[LLM 浏览器] 跳过 任务=Browser.close 原因=等待超时"),
        }

        let pid = process.pid();
        let exited = tokio::task::spawn_blocking(move || {
            let exited = process.wait_for_exit(EXIT_TIMEOUT);
            if !exited {
                log::warn!("[LLM 浏览器] 开始 任务=强制结束浏览器 进程={pid}");
                process.kill();
            }
            exited
        })
        .await
        .unwrap_or(false);
        if exited {
            log::info!("[LLM 浏览器] 完成 任务=关闭浏览器 进程={pid}");
        } else {
            log::warn!("[LLM 浏览器] 完成 任务=强制关闭浏览器 进程={pid}");
        }
        self.emit_stopped().await;
    }
}

/// 收尾来源，只影响成功日志里的 `触发=` 字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GifFinishTrigger {
    Manual,
    Auto,
}

impl GifFinishTrigger {
    fn label(self) -> &'static str {
        match self {
            Self::Manual => "手动",
            Self::Auto => "到时自动",
        }
    }
}

/// 收尾一段录制：停抓帧 → 等抓帧任务退出 → 编码落盘。
/// 手动 stop 与到时自动收割共用这一份，编码路径只有这一处。
async fn finish_recording(
    mut state: RecordingState,
    trigger: GifFinishTrigger,
) -> Result<GifResult, BrowserError> {
    state.stop.store(true, Ordering::Release);
    state.join().await;
    let duration_ms = state.started_at.elapsed().as_millis() as u64;
    let (frames, dimensions, truncated, skipped_frames) = {
        let mut guard = state
            .buffer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            guard.take_frames(),
            guard.dimensions(),
            guard.truncated,
            guard.skipped_frames,
        )
    };
    let Some((width, height)) = dimensions else {
        return Err(BrowserError::Cdp {
            method: "browser_recording_stop".to_string(),
            message: "录制没有抓到任何帧（页面可能不可见或抓帧持续失败）".to_string(),
        });
    };
    if frames.is_empty() {
        return Err(BrowserError::Cdp {
            method: "browser_recording_stop".to_string(),
            message: "录制没有抓到任何帧（页面可能不可见或抓帧持续失败）".to_string(),
        });
    }
    let frame_count = frames.len();
    let output_path = state.output_dir.join(format!("browser-{}.gif", state.id));
    let default_delay_cs = record::delay_cs_for_fps(state.fps);
    let encode_path = output_path.clone();
    let bytes = tokio::task::spawn_blocking(move || {
        record::encode_gif(&frames, width, height, default_delay_cs, &encode_path)
    })
    .await
    .map_err(|err| BrowserError::Cdp {
        method: "GIF 编码".to_string(),
        message: format!("编码任务异常：{err}"),
    })?
    .map_err(|message| BrowserError::Cdp {
        method: "GIF 编码".to_string(),
        message,
    })?;
    log::info!(
        "[LLM 浏览器] 完成 任务=GIF 录制 路径={} 帧数={frame_count} 触发={} 字节={bytes} 截断={truncated} 丢弃={skipped_frames} 耗时毫秒={duration_ms}",
        output_path.display(),
        trigger.label()
    );
    Ok(GifResult {
        path: output_path.display().to_string(),
        bytes,
        frames: frame_count,
        duration_ms,
        truncated,
        fps: state.fps,
        width,
        height,
        skipped_frames,
    })
}

/// 自动收割入口：编码成功写入完成槽位；失败清槽位并留结构化日志，绝不让下一次 stop
/// 取到空产物。收尾后唤醒可能正在等这次收割的手动 stop。
async fn harvest_into_slot(
    state: RecordingState,
    completed: Arc<Mutex<Option<GifResult>>>,
    finishing: Arc<AtomicBool>,
    finished_notify: Arc<Notify>,
) {
    finishing.store(true, Ordering::Release);
    match finish_recording(state, GifFinishTrigger::Auto).await {
        Ok(gif) => {
            *completed.lock().await = Some(gif);
        }
        Err(err) => {
            completed.lock().await.take();
            log::error!(
                "[LLM 浏览器] 失败 任务=GIF 录制 触发={} 原因={err:?}",
                GifFinishTrigger::Auto.label()
            );
        }
    }
    finishing.store(false, Ordering::Release);
    finished_notify.notify_waiters();
    finished_notify.notify_one();
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;

    use super::*;

    fn snapshot_version(snapshot: &BrowserStateSnapshot) -> u64 {
        match snapshot {
            BrowserStateSnapshot::Stopped { version }
            | BrowserStateSnapshot::Starting { version }
            | BrowserStateSnapshot::Running { version, .. }
            | BrowserStateSnapshot::Failed { version, .. } => *version,
        }
    }

    fn recording_manager() -> (Arc<BrowserManager>, Arc<StdMutex<Vec<BrowserStateSnapshot>>>) {
        let manager = Arc::new(BrowserManager::new(PathBuf::from("unused-profile")));
        let captured = Arc::new(StdMutex::new(Vec::new()));
        let sink = captured.clone();
        manager.set_state_sink(Arc::new(move |snapshot| {
            sink.lock().expect("快照缓冲").push(snapshot);
        }));
        (manager, captured)
    }

    #[tokio::test]
    async fn auto_harvest_should_finish_recording_without_external_stop() {
        let manager = BrowserManager::new(PathBuf::from("unused-profile"));
        let output_dir = std::env::temp_dir().join(format!(
            "pai-browser-auto-harvest-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("系统时间应晚于 UNIX 纪元")
                .as_nanos()
        ));
        std::fs::create_dir_all(&output_dir).expect("测试输出目录应能创建");
        let state = RecordingState::finished_for_test(
            "rec-auto-test".to_string(),
            record::DEFAULT_FPS,
            output_dir.clone(),
            3,
        );
        {
            let mut slot = manager.recording.lock().await;
            *slot = Some(state);
        }
        // 时长为 0：收割任务只需要等余量就动手，等价于「录制已到上限」。
        manager.schedule_auto_harvest("rec-auto-test".to_string(), 0);

        // 不调用 stop_recording 触发收尾，只等自动收割自己把产物放进完成槽位。
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if manager.completed_recording.lock().await.is_some() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "到时自动收割未在 5 秒内完成"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        let gif = manager
            .stop_recording()
            .await
            .expect("自动收割后应能直接取到产物");
        assert_eq!(gif.frames, 3);
        assert!(
            gif.path.ends_with("browser-rec-auto-test.gif"),
            "产物应按录制 id 命名：{}",
            gif.path
        );
        let bytes = std::fs::read(&gif.path).expect("GIF 产物应能读回");
        assert_eq!(&bytes[0..6], b"GIF89a");

        let again = manager
            .stop_recording()
            .await
            .expect_err("产物只能取一次");
        assert!(
            again.to_string().contains("没有进行中的录制"),
            "第二次取应报没有录制：{again}"
        );
        let _ = std::fs::remove_dir_all(&output_dir);
    }

    #[test]
    fn viewport_error_should_carry_expected_and_actual_dimensions() {
        let err = BrowserError::Viewport {
            device: format!("{:?}", DeviceProfile::Tablet),
            expected: "768x1024".to_string(),
            actual: "390x844".to_string(),
        };
        let text = format!("{err}");
        assert!(text.contains("768x1024"), "必须点名期望尺寸：{text}");
        assert!(text.contains("390x844"), "必须点名实际尺寸：{text}");
        assert!(text.contains("Tablet"), "必须点名设备档：{text}");
    }

    #[tokio::test]
    async fn fresh_manager_should_report_stopped_without_launching() {
        let (manager, captured) = recording_manager();
        assert!(manager.try_get_running().await.is_none());
        assert!(!manager.is_running().await);
        match manager.snapshot().await {
            BrowserStateSnapshot::Stopped { version } => assert_eq!(version, 0),
            other => panic!("新实例应为 stopped，实际 {other:?}"),
        }
        assert!(captured.lock().expect("快照缓冲").is_empty(), "查询与取实例都不许广播");
    }

    #[tokio::test]
    async fn lifecycle_transitions_should_emit_strictly_increasing_versions() {
        let (manager, captured) = recording_manager();
        manager.emit_starting().await;
        manager.emit_running_started().await;
        manager.set_stream_active(true, true).await;
        manager.set_stream_active(false, false).await;
        manager.set_stream_active(false, false).await;
        manager.emit_failed("模拟失败".to_string()).await;

        let captured = captured.lock().expect("快照缓冲");
        assert_eq!(captured.len(), 5, "重复的 false 不应再广播");
        let versions: Vec<u64> = captured.iter().map(snapshot_version).collect();
        assert_eq!(versions, vec![1, 2, 3, 4, 5], "版本必须严格递增");
        assert!(matches!(captured[0], BrowserStateSnapshot::Starting { .. }));
        match &captured[1] {
            BrowserStateSnapshot::Running {
                session_id,
                epoch,
                stream_active,
                viewport,
                dpr,
                ..
            } => {
                assert!(!session_id.is_empty(), "拉起成功必须带 sessionId");
                assert_eq!(*epoch, 0);
                assert!(!stream_active);
                assert_eq!(viewport.device, DeviceProfile::Desktop);
                assert_eq!(*dpr, CURRENT_DPR);
            }
            other => panic!("第二步应为 running，实际 {other:?}"),
        }
        match &captured[2] {
            BrowserStateSnapshot::Running { epoch, stream_active, .. } => {
                assert_eq!(*epoch, 1, "spawn 一条推流必须升一代");
                assert!(stream_active);
            }
            other => panic!("第三步应为 running，实际 {other:?}"),
        }
        match &captured[4] {
            BrowserStateSnapshot::Failed { reason, .. } => assert_eq!(reason, "模拟失败"),
            other => panic!("末步应为 failed，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn queries_should_not_bump_version() {
        let (manager, captured) = recording_manager();
        manager.emit_running_started().await;
        manager.remember_location("https://example.com".to_string(), "Example".to_string()).await;
        let before_query = captured.lock().expect("快照缓冲").len();
        let first = manager.snapshot().await;
        let second = manager.snapshot().await;
        assert_eq!(snapshot_version(&first), snapshot_version(&second));
        match second {
            BrowserStateSnapshot::Running { url, title, .. } => {
                assert_eq!(url, "https://example.com");
                assert_eq!(title, "Example");
            }
            other => panic!("应保持 running，实际 {other:?}"),
        }
        assert_eq!(
            captured.lock().expect("快照缓冲").len(),
            before_query,
            "查询不得广播"
        );
    }

    #[tokio::test]
    async fn location_change_should_broadcast_but_unchanged_location_should_not() {
        // 磁贴读 browser.state，不读帧：地址变了状态快照必须跟上，否则磁贴永远停在旧地址。
        let (manager, captured) = recording_manager();
        manager.emit_running_started().await;
        manager
            .remember_navigated_url("https://old.example/".to_string())
            .await;
        let after_first = captured.lock().expect("快照缓冲").len();
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running { url, .. }) => {
                assert_eq!(url, "https://old.example/");
            }
            other => panic!("地址变化必须广播 running，实际 {other:?}"),
        }
        manager
            .remember_navigated_url("https://old.example/".to_string())
            .await;
        assert_eq!(
            captured.lock().expect("快照缓冲").len(),
            after_first,
            "地址没变不得重复广播"
        );
        manager.remember_navigated_url(String::new()).await;
        assert_eq!(
            captured.lock().expect("快照缓冲").len(),
            after_first,
            "空地址不得覆盖"
        );
    }

    #[tokio::test]
    async fn running_snapshot_should_carry_thumbnail_only_while_running() {
        let (manager, captured) = recording_manager();
        assert!(manager.try_get_running().await.is_none());
        manager
            .remember_thumbnail(
                "",
                "data:image/jpeg;base64,AA==".to_string(),
                "data:image/jpeg;base64,FA==".to_string(),
            )
            .await;
        assert!(
            captured.lock().expect("快照缓冲").is_empty(),
            "未运行时的缩略图必须丢弃"
        );

        let session_a = manager.emit_running_started().await;
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running {
                thumbnail,
                full_thumbnail,
                ..
            }) => {
                assert!(thumbnail.is_none(), "首张缩略图生成前必须为空");
                assert!(full_thumbnail.is_none(), "首张全幅缩略图生成前必须为空");
            }
            other => panic!("应为 running，实际 {other:?}"),
        }

        manager
            .remember_thumbnail(
                &session_a,
                "data:image/jpeg;base64,AA==".to_string(),
                "data:image/jpeg;base64,FA==".to_string(),
            )
            .await;
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running {
                thumbnail,
                full_thumbnail,
                ..
            }) => {
                assert_eq!(thumbnail.as_deref(), Some("data:image/jpeg;base64,AA=="));
                assert_eq!(full_thumbnail.as_deref(), Some("data:image/jpeg;base64,FA=="));
            }
            other => panic!("缩略图落账后必须广播 running，实际 {other:?}"),
        }

        let session_b = manager.emit_running_started().await;
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running {
                thumbnail,
                full_thumbnail,
                ..
            }) => {
                assert!(thumbnail.is_none(), "重新起流必须清掉旧会话的缩略图");
                assert!(full_thumbnail.is_none(), "重新起流必须清掉旧会话的全幅缩略图");
            }
            other => panic!("重新起流后应为 running，实际 {other:?}"),
        }

        manager
            .remember_thumbnail(
                &session_b,
                "data:image/jpeg;base64,BB==".to_string(),
                "data:image/jpeg;base64,FB==".to_string(),
            )
            .await;
        manager.emit_stopped().await;
        manager
            .remember_thumbnail(
                &session_b,
                "data:image/jpeg;base64,CC==".to_string(),
                "data:image/jpeg;base64,FC==".to_string(),
            )
            .await;
        let last = captured.lock().expect("快照缓冲").last().cloned();
        match last {
            Some(BrowserStateSnapshot::Stopped { .. }) => {}
            other => panic!("停止后必须保持 stopped，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn stale_session_thumbnail_should_not_overwrite_new_running_instance() {
        let (manager, captured) = recording_manager();
        manager.emit_running_started().await;
        let first_session = match manager.snapshot().await {
            BrowserStateSnapshot::Running { session_id, .. } => session_id,
            other => panic!("应处于 running，实际 {other:?}"),
        };

        // 推流停了图照样落账：watcher 绑 Running，不绑推流。
        manager.set_stream_active(true, true).await;
        manager.set_stream_active(false, false).await;
        manager
            .remember_thumbnail(
                &first_session,
                "data:image/jpeg;base64,AA==".to_string(),
                "data:image/jpeg;base64,FA==".to_string(),
            )
            .await;
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running {
                stream_active,
                thumbnail,
                ..
            }) => {
                assert!(!stream_active, "前置条件：推流已停");
                assert_eq!(thumbnail.as_deref(), Some("data:image/jpeg;base64,AA=="));
            }
            other => panic!("停流后缩略图必须落账，实际 {other:?}"),
        }

        // 新实例拉起：会话标识前进，旧会话的图晚到一步也不许覆盖。
        manager.emit_running_started().await;
        let second_session = match manager.snapshot().await {
            BrowserStateSnapshot::Running { session_id, .. } => session_id,
            other => panic!("应处于 running，实际 {other:?}"),
        };
        assert_ne!(first_session, second_session, "两次拉起必须换会话标识");
        let before_stale = captured.lock().expect("快照缓冲").len();
        manager
            .remember_thumbnail(
                &first_session,
                "data:image/jpeg;base64,BB==".to_string(),
                "data:image/jpeg;base64,FB==".to_string(),
            )
            .await;
        assert_eq!(
            captured.lock().expect("快照缓冲").len(),
            before_stale,
            "旧会话缩略图不得广播覆盖新实例"
        );
        match manager.snapshot().await {
            BrowserStateSnapshot::Running { thumbnail, .. } => {
                assert!(thumbnail.is_none(), "新实例图被旧图覆盖了");
            }
            other => panic!("应处于 running，实际 {other:?}"),
        }

        // 当前会话的图正常落账。
        manager
            .remember_thumbnail(
                &second_session,
                "data:image/jpeg;base64,CC==".to_string(),
                "data:image/jpeg;base64,FC==".to_string(),
            )
            .await;
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running { thumbnail, .. }) => {
                assert_eq!(thumbnail.as_deref(), Some("data:image/jpeg;base64,CC=="));
            }
            other => panic!("当前会话缩略图必须落账，实际 {other:?}"),
        };
    }

    #[tokio::test]
    async fn subscribe_should_fail_without_running_and_not_leave_a_subscriber() {
        let (manager, _captured) = recording_manager();
        let err = manager
            .subscribe("chat", |_frame| {})
            .await
            .expect_err("没有存活实例时订阅必须报 NotRunning");
        assert!(matches!(err, BrowserError::NotRunning), "实际：{err:?}");
        assert!(
            manager.subscribers.lock().await.is_empty(),
            "起流失败必须撤销订阅，否则退订计数永远清不掉"
        );
    }

    #[tokio::test]
    async fn stream_generation_should_match_snapshot_and_advance_on_restart() {
        let (manager, captured) = recording_manager();
        manager.emit_running_started().await;
        let session_id = match manager.snapshot().await {
            BrowserStateSnapshot::Running { session_id, .. } => session_id,
            other => panic!("应处于 running，实际 {other:?}"),
        };
        let first = manager.begin_stream_generation().await;
        assert_eq!(first.session_id, session_id, "帧世代必须带当前会话标识");
        assert_eq!(first.epoch, 1, "起流必须升一代");
        match captured.lock().expect("快照缓冲").last().cloned() {
            Some(BrowserStateSnapshot::Running { epoch, stream_active, .. }) => {
                assert_eq!(epoch, first.epoch, "帧世代与账本同源");
                assert!(stream_active);
            }
            other => panic!("起流后必须广播 running，实际 {other:?}"),
        }

        let restarted = manager
            .note_stream_restarted()
            .await
            .expect("running 下自愈重启必须返回新世代");
        assert_eq!(restarted.session_id, session_id);
        assert_eq!(restarted.epoch, 2, "Lagged 自愈重启也要前进世代");
    }
}
