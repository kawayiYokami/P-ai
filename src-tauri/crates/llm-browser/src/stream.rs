//! 截图推流：优先用 CDP screencast 订阅推帧，起不来就回退定时抓 JPEG。
//!
//! 三条口径写死在这里，前端与上层都按它换算，不各自抄一份：
//!
//! 1. **设备档决定 emulation 的逻辑 viewport**：[`DeviceProfile`] 决定 viewport 逻辑尺寸与 `mobile`。
//!    截图、点击落点、元素矩形全在这套坐标里；前端只按「面板宽度 / 帧宽」等比缩放显示，
//!    用户在前端点击回页面坐标时用同一个比例。
//! 2. **帧尺寸以 JPEG 头里的实际像素为准，不拿设备档去卡它**：滚动条、系统缩放会让
//!    screencast 帧比设备档窄（曾实测旧 Desktop 1280×800 在带滚动条页面出 1243×800）。
//!    帧自带真实宽高，前端与点击换算都按它算，所以只能丢弃读不出尺寸的帧；
//!    按设备档硬校验并丢帧会让整条流在连续 5 帧后停掉，表现为画面冻结、反复重连。
//! 3. **光标语义**：从没点过是 `None`（前端收到 `null`）；点过之后一直是 `visible: true`，
//!    不造 `false` 这个不会出现的状态。
//!
//! screencast 的收帧顺序固定为 **先 ack → 再校验和节流**：Chrome 推一帧后停等
//! `Page.screencastFrameAck`，ack 晚一步就停推，表现为画面卡死且不报错。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch};

use crate::error::BrowserError;
use crate::manager::BrowserManager;
use crate::page::{CursorPoint, PageSession};
use crate::transport::CdpEvent;

/// screencast 帧节流间隔：两帧间隔小于它只推一帧（约 15 fps），避免 IPC 与解码被压垮。
pub const SCREENCAST_THROTTLE: Duration = Duration::from_millis(66);
/// 旧定时抓帧回退路径的帧间隔；screencast 起不来时才用。
const FALLBACK_INTERVAL: Duration = Duration::from_secs(1);

/// GIF 录制链路（`capture_jpeg_bytes`）沿用 60；screencast 单独用 85。
const JPEG_QUALITY: u8 = 60;
pub(crate) const SCREENCAST_QUALITY: u8 = 85;
/// 静止首帧补拍的质量：screencast 只支持 jpeg，首帧补拍用 webp 85（有损即可）。
const SEED_QUALITY: u8 = 85;
/// 等待推流任务退出的上限：超过就终止任务并主动停 screencast，避免拖住切档。
pub(crate) const STREAM_JOIN_TIMEOUT: Duration = Duration::from_secs(2);
/// 单帧截图上限：页面正在导航时截图可能长时间不回，超时按失败计。
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(3);
/// 连续失败上限：超过就停流，不无限刷错。
const MAX_CONSECUTIVE_FAILURES: u32 = 5;
/// 只解码这么多 base64 字符来读 JPEG 头：SOF 段一定在文件前几 KB 内。
const JPEG_HEADER_DECODE_CHARS: usize = 8192;
/// 磁贴缩略图正方形边长：磁贴显示很小，400px 足够，居中裁剪后 base64 仍远低于 30KB。
const THUMBNAIL_SIDE: u32 = 400;
/// 磁贴缩略图 jpeg 质量（约 0.6）：正方形 400px 下典型 15–30KB。
const THUMBNAIL_QUALITY: u8 = 60;
/// 全幅缩略图（与方形磁贴图并存的那张）的最大宽度：不裁剪、保持宽高比，
/// 超宽时等比缩到这个宽度。Web/VS Code 面板不串流，静态画面就靠它。
const FULL_THUMBNAIL_MAX_WIDTH: u32 = 640;
/// 导航落定后的截图延迟：2.5 秒。
///
/// 太短（<2s）容易截到白屏/半截首屏，太长（>3s）用户切到首页时图还没好；
/// 延迟期间再次导航会重排截止时间，只截最后一次。
const THUMBNAIL_SETTLE_DELAY: Duration = Duration::from_millis(2500);
/// 缩略图体积上限（JPEG 原始字节，不含 base64 前缀），只给单测断言用。
#[cfg(test)]
const THUMBNAIL_MAX_BYTES: usize = 30 * 1024;

/// 尺寸校验的**总预算**：从第一拍抓帧到判定结束（含重发 emulation 与拍间等待）不超过它。
///
/// 换档校验与单帧截图共用这一条预算。先前按「拍数 × 单拍超时」算账（6 拍、单拍 20s），
/// 最坏 121s，会先撞工具的 120s 超时，用户看到的是工具超时而不是尺寸不符（三审 P2-B）。
const CAPTURE_VERIFY_BUDGET: Duration = Duration::from_secs(5);
/// 拍间等待：给布局留落定时间，同时由总预算约束总时长。
const DEVICE_VERIFY_INTERVAL: Duration = Duration::from_millis(200);
/// 尺寸不符时重发 emulation 的上限：页面被反复重排用户是看得见的，不能无限重发。
const MAX_DEVICE_REAPPLY: u32 = 2;
/// 换档后等布局落定的固定一拍（这一拍不推给前端，也不出回执）。
const DEVICE_SETTLE_DELAY: Duration = Duration::from_millis(150);

/// 设备档：手机 / 平板 / 电脑。尺寸与 `mobile` 一起决定页面进不进移动布局。
///
/// `mobile: true` 会改 `pointer: coarse` / `hover: none` 这类媒体查询，页面才会真的
/// 走移动布局；只改宽度那是把窗口缩小，不是设备模拟。dpr 统一 1，截图像素尺寸即可控。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceProfile {
    Phone,
    Tablet,
    Desktop,
}

impl DeviceProfile {
    /// 该档的 viewport 逻辑尺寸（`deviceScaleFactor = 1` 时等于截图像素尺寸）。
    pub fn viewport(self) -> (u32, u32) {
        match self {
            Self::Phone => (402, 874),
            Self::Tablet => (834, 1210),
            Self::Desktop => (1512, 982),
        }
    }

    /// 是否按移动设备模拟。手机与平板为真，电脑为假。
    fn mobile(self) -> bool {
        matches!(self, Self::Phone | Self::Tablet)
    }
}

/// 页面明暗偏好（`prefers-color-scheme`），与设备档一起构成「页面设置」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
    NoPreference,
}

impl ColorScheme {
    /// `prefers-color-scheme` 媒体特性的取值（与 serde 形状不同口径，勿混用）。
    /// `NoPreference` 对应清除模拟（空 features），没有可写的 value，故回 empty。
    fn media_value(self) -> Option<&'static str> {
        match self {
            Self::Light => Some("light"),
            Self::Dark => Some("dark"),
            Self::NoPreference => None,
        }
    }
}

/// 明暗偏好真正发给 CDP 的调用（方法名 + 参数）。CDP 没有
/// `Emulation.setPrefersColorScheme` 这个方法（前端实测报 wasn't found），
/// 只能走 `Emulation.setEmulatedMedia` 的 features 通道；清除模拟传空 features。
/// 独立成纯函数是为了能用单测锁住方法名与参数结构——这地方错了没有编译错。
pub(crate) fn color_scheme_cdp_call(scheme: ColorScheme) -> (&'static str, Value) {
    let params = match scheme.media_value() {
        Some(value) => json!({
            "features": [{ "name": "prefers-color-scheme", "value": value }]
        }),
        None => json!({ "features": [] }),
    };
    ("Emulation.setEmulatedMedia", params)
}

/// 推流 viewport；命令层原样回给前端。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamViewport {
    pub width: u32,
    pub height: u32,
    pub device: DeviceProfile,
    pub color_scheme: ColorScheme,
    /// 起流时读到的页面地址与标题：面板挂载即回填，不必等首帧。
    /// `browser_stream_set_device` 的回包不读地址，这两个字段为空串。
    pub url: String,
    pub title: String,
    /// 当前实例的会话标识；随帧下发的 `sessionId` 与此一致才可认领。
    pub session_id: String,
    /// 当前推流世代；换档重开与 `Lagged` 自愈都会前进。
    pub epoch: u64,
}

impl StreamViewport {
    pub(crate) fn of_with_scheme(device: DeviceProfile, color_scheme: ColorScheme) -> Self {
        let (width, height) = device.viewport();
        Self {
            width,
            height,
            device,
            color_scheme,
            url: String::new(),
            title: String::new(),
            session_id: String::new(),
            epoch: 0,
        }
    }

    pub(crate) fn with_generation(mut self, generation: &StreamGeneration) -> Self {
        self.session_id = generation.session_id.clone();
        self.epoch = generation.epoch;
        self
    }
}

/// 这一帧由哪条推流路径产生。随帧下发，面板据此显示「降级」提示，
/// 把「画面糊」的归因从猜测变成可见事实。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamMode {
    Screencast,
    Fallback,
}

/// 一条推流任务的世代标识：随每帧与起流回包下发，前端按 `(sessionId, epoch)` 认领。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamGeneration {
    pub session_id: String,
    pub epoch: u64,
}

/// 一帧截图。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotFrame {
    /// `data:image/jpeg;base64,...`（推流/回退）或 `data:image/webp;base64,...`
    /// （静止首帧补拍），前端可直接塞 `img.src`。
    pub data_url: String,
    /// 截图的真实像素宽：推流帧从 JPEG 头读出并核对；补拍首帧取设备档尺寸。
    pub width: u32,
    /// 截图的真实像素高，口径同 `width`。
    pub height: u32,
    /// 只对「真的推出去」的帧自增：被判为未变化或尺寸不符而丢掉的帧不占号。
    /// **跨推流任务全局单调**：切档重启任务也不归零，前端可直接按它丢弃旧帧。
    pub seq: u64,
    /// 产生这一帧的浏览器实例；与前端当前 `sessionId` 不一致即丢弃。
    pub session_id: String,
    /// 产生这一帧的推流世代；换档重开、`Lagged` 自愈都会前进。
    /// 前端只认领 `epoch >= current_epoch` 的帧，并在新世代到达时同步画布尺寸。
    pub epoch: u64,
    /// 这一帧对应的设备档，方便前端对账。
    pub device: DeviceProfile,
    /// 最近一次点击落点；从没点过是 `null`。
    pub cursor: Option<CursorPoint>,
    /// 推这一帧时的页面地址（最后已知值，空串表示还没读到）。
    pub url: String,
    /// 产生这一帧的推流路径。
    pub mode: StreamMode,
}

/// 推流帧回调；manager 持有它，换档重启推流时不用回调原主再给一次。
pub(crate) type FrameCallback = Arc<dyn Fn(ScreenshotFrame) + Send + Sync>;

static STREAM_SEQ: AtomicU64 = AtomicU64::new(1);

/// 推流帧号：**跨任务全局单调**，不放进 `ScreencastState` 按任务计数。
///
/// 切档会重启推流任务；帧号若随任务归零，前端 `next.seq <= lastSeq` 会把新任务的前 N 帧
/// （N = 旧任务已推帧数）全部丢掉，5 秒 watchdiag 超时又回退换档、再重启，形成无限切档。
static FRAME_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_frame_seq() -> u64 {
    FRAME_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// 一条推流的控制块：停止通知、回调与任务句柄。
///
/// `done` 用于切档/停流时等旧任务真正退出：screencast 的 `stopScreencast` 与
/// 新任务的 `startScreencast` 落在同一个页面会话上，旧任务晚一步发 stop 会把新流停掉。
pub(crate) struct StreamHandle {
    pub(crate) id: u64,
    stop: watch::Sender<bool>,
    pub(crate) callback: FrameCallback,
    publish: FrameCallback,
    generation: StreamGeneration,
    pub(crate) latest: watch::Receiver<Option<ScreenshotFrame>>,
    pub(crate) page: Arc<PageSession>,
    pub(crate) done: tokio::task::JoinHandle<()>,
}

impl StreamHandle {
    pub(crate) fn capture_after_click(&self) {
        let page = self.page.clone();
        let stop = self.stop.subscribe();
        let latest = self.latest.clone();
        let publish = self.publish.clone();
        let generation = self.generation.clone();
        tokio::spawn(async move {
            // 先占帧号，避免慢截图覆盖抓取期间已经送达的更新画面。
            let seq = next_frame_seq();
            let (data_url, width, height) = match capture(&page).await {
                Ok(shot) => shot,
                Err(err) => {
                    log::warn!(
                        target: "p_ai",
                        "[LLM 浏览器] 跳过 任务=点击补帧 原因=抓帧失败 {err:?}"
                    );
                    return;
                }
            };
            if *stop.borrow() || stop.has_changed().is_err() {
                return;
            }
            let (url, mode) = match latest.borrow().as_ref() {
                Some(frame) if frame.seq > seq => return,
                Some(frame) => (frame.url.clone(), frame.mode),
                None => (String::new(), StreamMode::Screencast),
            };
            publish(ScreenshotFrame {
                data_url, width, height, seq, session_id: generation.session_id,
                epoch: generation.epoch, device: page.device_profile(), cursor: page.cursor(), url, mode,
            });
        });
    }

    pub(crate) fn request_stop(&self) {
        let _ = self.stop.send(true);
    }
}

/// 起一条推流任务：先试 screencast，起不来回退定时抓帧。
pub(crate) fn spawn(
    manager: &Arc<BrowserManager>,
    page: Arc<PageSession>,
    callback: FrameCallback,
    generation: StreamGeneration,
) -> StreamHandle {
    let id = STREAM_SEQ.fetch_add(1, Ordering::Relaxed);
    let (stop, stop_rx) = watch::channel(false);
    // 回放缓存跟随这条流销毁。换档复用原始回调，避免套叠缓存。
    let (sender, latest) = watch::channel(None::<ScreenshotFrame>);
    let output = callback.clone();
    let publish: FrameCallback = Arc::new(move |frame| {
        // 自然帧和点击补拍并发完成，回放缓存只接受更大的帧号。
        if sender.send_if_modified(|cached| {
            if cached.as_ref().is_some_and(|current| current.seq >= frame.seq) {
                return false;
            }
            *cached = Some(frame.clone());
            true
        }) {
            output(frame);
        }
    });
    let done = tokio::spawn(run(
        Arc::downgrade(manager),
        page.clone(),
        stop_rx,
        publish.clone(),
        id,
        generation.clone(),
    ));
    StreamHandle {
        id,
        publish,
        generation,
        stop,
        latest,
        callback,
        page,
        done,
    }
}

/// screencast 启动参数。`maxWidth/maxHeight` 只在启动时生效，所以换档必须重启订阅。
pub(crate) fn screencast_start_params(device: DeviceProfile) -> Value {
    let (width, height) = device.viewport();
    json!({
        "format": "jpeg",
        "quality": SCREENCAST_QUALITY,
        "maxWidth": width,
        "maxHeight": height,
        "everyNthFrame": 1,
    })
}

/// 广播滞后后的重启调用序列：先停旧推流，再按当前设备档重开。
///
/// 抽成纯函数是为了单测能锁住「重启确实重发 startScreencast」——这地方错了没有编译错。
pub(crate) fn screencast_restart_calls(device: DeviceProfile) -> [(&'static str, Value); 2] {
    [
        ("Page.stopScreencast", json!({})),
        ("Page.startScreencast", screencast_start_params(device)),
    ]
}

/// 先建立事件订阅，再启动 screencast。
///
/// Chrome 可能在 `Page.startScreencast` 返回后立刻推第一帧；订阅若晚一步，
/// 那帧既收不到也不会被 ack，Chrome 就此停推——首帧即永久冻屏。
/// 抽成可注入的小函数是为了单测能把调用顺序钉死。
async fn subscribe_before_start<Sub, Start, Fut>(
    subscribe: Sub,
    start: Start,
) -> (broadcast::Receiver<CdpEvent>, Result<Value, BrowserError>)
where
    Sub: FnOnce() -> broadcast::Receiver<CdpEvent>,
    Start: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Value, BrowserError>>,
{
    let events = subscribe();
    let started = start().await;
    (events, started)
}

async fn run(
    manager: Weak<BrowserManager>,
    page: Arc<PageSession>,
    stop: watch::Receiver<bool>,
    callback: FrameCallback,
    id: u64,
    generation: StreamGeneration,
) {
    let device = page.device_profile();
    let (events, started) = subscribe_before_start(
        || page.subscribe_events(),
        || page.call("Page.startScreencast", screencast_start_params(device)),
    )
    .await;
    // 磁贴缩略图 watcher 不在这里起：它随 manager 的 Running 生命周期起停（见 manager），
    // 停流不摘、关机才停；这里过去的 spawn/abort 会让没开过面板的实例永远没有图。
    if let Err(err) = started {
        // headless=new 下 screencast 可用性未实测：起不来就回退旧定时抓帧，路径保留不删。
        log::warn!(
            target: "p_ai",
            "[LLM 浏览器] 失败 任务=启动 screencast 回退=定时抓帧 设备={device:?} 原因={err}"
        );
        run_fallback(manager, page, stop, callback, id, generation).await;
        return;
    }
    run_screencast(manager.clone(), page.clone(), events, stop, callback, generation).await;
    // 退出时收口：先停订阅，再清槽。即使 stop 已失败也尽力而为。
    let _ = page.call("Page.stopScreencast", json!({})).await;
    if let Some(manager) = manager.upgrade() {
        manager.clear_stream(id).await;
    }
}

/// screencast 无帧时的轮询间隔：页面静止时只用来检查停止标志与浏览器是否还活着。
const SCREENCAST_IDLE_POLL: Duration = Duration::from_millis(250);

/// screencast 收帧循环：ack → 尺寸校验 → 节流 → 回调。
async fn run_screencast(
    manager: Weak<BrowserManager>,
    page: Arc<PageSession>,
    mut events: broadcast::Receiver<CdpEvent>,
    stop: watch::Receiver<bool>,
    callback: FrameCallback,
    generation: StreamGeneration,
) {
    let target_session = page.session_id().to_string();
    let seed_state = Arc::new(SeedState::default());
    let sink = LiveSink {
        page: &page,
        callback: &callback,
        seed_state: &seed_state,
    };
    let mut state = ScreencastState {
        generation,
        ..ScreencastState::default()
    };
    let mut consecutive_failures: u32 = 0;
    // 起流只记一次首帧实际尺寸：稳态每帧都打会把 5MB 轮转窗口打满。
    let mut logged_first_frame = false;
    let mut navigation_deadline: Option<Instant> = None;
    // 帧里带「最后已知地址」。导航事件（含页面内部点链接）随时会改写它；
    // 空等拍里的刷新只兜底同文档跳转（pushState）这类不触发 frameNavigated 的变化。
    let mut last_url = String::new();
    // 页面静止时 screencast 不会自己吐首帧：起流立刻并发补拍一帧。
    // 先补拍再读地址：读地址也是一次 CDP 往返，不能让首帧等它。补拍帧的地址留空，
    // 面板起流回包已带地址，后续真推流帧会补上。
    let mut seed_task = Some(spawn_seed(
        page.clone(),
        stop.clone(),
        page.device_profile(),
        String::new(),
        seed_state.clone(),
        callback.clone(),
        state.generation.clone(),
    ));
    refresh_page_url(&page, &mut last_url).await;
    loop {
        if *stop.borrow() {
            break;
        }
        // 即使持续收到其他 CDP 事件，也要按时送出最后一次重绘。
        let wait = if let Some(deadline) = state.pending_deadline() {
            let now = Instant::now();
            if now >= deadline {
                state.flush(&sink, now);
                consecutive_failures = 0;
                continue;
            }
            deadline - now
        } else {
            SCREENCAST_IDLE_POLL
        };
        let wait = navigation_deadline.map_or(wait, |at| wait.min(at.saturating_duration_since(Instant::now())));
        let verdict = if navigation_deadline.is_some_and(|at| Instant::now() >= at) {
            ReceiveVerdict::NavigationStalled
        } else {
            match tokio::time::timeout(wait, events.recv()).await {
                Err(_) if navigation_deadline.is_some() => continue,
                Err(_) if state.pending.is_some() => continue,
                Err(_) => {
                    // 管道关闭不会让 `recv` 返回 `Closed`；不在空等拍里验活，
                    // 浏览器崩了任务只会每 250ms 空转、推流槽永不自清。
                    if !browser_still_running(&manager).await {
                        log::info!(
                            target: "p_ai",
                            "[LLM 浏览器] 跳过 任务=screencast 推流 原因=浏览器已不在运行"
                        );
                        break;
                    }
                    let previous_url = last_url.clone();
                    refresh_page_url(&page, &mut last_url).await;
                    if last_url != previous_url {
                        // 同文档跳转（pushState）不产生 frameNavigated，这里兜底把新地址同步给状态快照。
                        if let Some(manager) = manager.upgrade() {
                            manager.remember_navigated_url(last_url.clone()).await;
                        }
                    }
                    continue;
                }
                Ok(received) => classify_receive(received),
            }
        };
        let event = match verdict {
            ReceiveVerdict::Event(event) => event,
            ReceiveVerdict::StopLag { .. } | ReceiveVerdict::NavigationStalled => {
                navigation_deadline = None;
                let reason = match verdict {
                    ReceiveVerdict::StopLag { skipped } => format!("广播滞后 丢弃={skipped}"),
                    _ => "主文档导航后未收到画面".to_string(),
                };
                // 丢掉的很可能正是待 ack 的 screencastFrame：Chrome 收不到 ack 已停推，
                // `continue` 救不回来，只能原地重启。重启继续用同一个 `events`，不重建订阅。
                let restart = LiveRestart {
                    page: &page,
                    device: page.device_profile(),
                };
                match recover_stream(&restart, &mut state, &mut consecutive_failures, &reason).await
                {
                    StreamControl::Continue => {
                        // 重启等于新一代起流：让观察者看到 epoch 前进，旧世代帧可被丢弃。
                        if let Some(manager) = manager.upgrade() {
                            if let Some(next) = manager.note_stream_restarted().await {
                                state.generation = next;
                            }
                        }
                        // 重启等于重新起流，新流首帧的尺寸要再记一次。
                        logged_first_frame = false;
                        // 重启后页面通常还是静止的：先作废旧补拍，再重新补拍一帧。
                        if let Some(task) = seed_task.take() {
                            task.abort();
                        }
                        seed_state.begin_generation();
                        seed_task = Some(spawn_seed(
                            page.clone(),
                            stop.clone(),
                            page.device_profile(),
                            last_url.clone(),
                            seed_state.clone(),
                            callback.clone(),
                            state.generation.clone(),
                        ));
                        continue;
                    }
                    StreamControl::Stop(reason) => {
                        log::warn!(
                            target: "p_ai",
                            "[LLM 浏览器] 失败 任务=screencast 推流 原因={reason}"
                        );
                        break;
                    }
                    // 自愈重启只可能回「继续 / 停」，导航结果不会从这里产生。
                    StreamControl::Navigated(_) => continue,
                }
            }
            ReceiveVerdict::StopClosed => {
                log::info!("[LLM 浏览器] 跳过 任务=screencast 推流 原因=CDP 连接已关闭");
                break;
            }
        };
        if event.session_id.as_deref() != Some(&target_session) {
            continue;
        }
        if navigated_url(&event, &target_session).is_some() {
            // 刷新也会提交新文档，地址相同不能跳过。旧文档的待发帧作废。
            state.pending = None;
            state.last_emit = None;
            navigation_deadline = Some(Instant::now() + Duration::from_millis(750));
        }
        if event.method == "Page.screencastFrame" {
            navigation_deadline = None;
            if !logged_first_frame {
                logged_first_frame = true;
                let data = event
                    .params
                    .get("data")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let actual = jpeg_dimensions_from_base64(data)
                    .map(|(width, height)| format!("{width}x{height}"))
                    .unwrap_or_else(|| "读不出".to_string());
                let device = page.device_profile();
                let (expected_width, expected_height) = device.viewport();
                log::info!(
                    target: "p_ai",
                    "[LLM 浏览器] 开始 任务=screencast 起流 设备={device:?} 期望尺寸={expected_width}x{expected_height} maxWidth={expected_width} maxHeight={expected_height} quality={SCREENCAST_QUALITY} dpr=1 首帧实际={actual} 首帧体积KB={:.1} target={target_session}",
                    data.len() as f64 * 3.0 / 4.0 / 1024.0,
                );
            }
        }
        match handle_stream_event(
            &mut state,
            &sink,
            event,
            &target_session,
            page.device_profile(),
            page.cursor(),
            &mut last_url,
            &mut consecutive_failures,
            Instant::now(),
        )
        .await
        {
            StreamControl::Continue => {}
            StreamControl::Navigated(url) => {
                if let Some(manager) = manager.upgrade() {
                    manager.remember_navigated_url(url).await;
                }
            }
            StreamControl::Stop(reason) => {
                log::warn!(
                    target: "p_ai",
                    "[LLM 浏览器] 跳过 任务=screencast 推流 原因={reason}"
                );
                break;
            }
        }
    }
    // 收流退出（停流或出错）后补拍结果一律作废，别在流销毁后再推一帧。
    if let Some(task) = seed_task.take() {
        task.abort();
    }
}

/// 一次 `recv` 结果的去向。
pub(crate) enum ReceiveVerdict {
    NavigationStalled,
    Event(CdpEvent),
    StopLag { skipped: u64 },
    StopClosed,
}

/// `Lagged` 不能跳过继续：缓冲被整条连接的事件共享，溢出的可能正是
/// `Page.screencastFrame`，那帧永不 ack，Chrome 随即停推。调用方必须原地重启
/// screencast（见 [`recover_lagged`]），而不是停流或接着等。
pub(crate) fn classify_receive(
    received: Result<CdpEvent, broadcast::error::RecvError>,
) -> ReceiveVerdict {
    match received {
        Ok(event) => ReceiveVerdict::Event(event),
        Err(broadcast::error::RecvError::Lagged(skipped)) => ReceiveVerdict::StopLag { skipped },
        Err(broadcast::error::RecvError::Closed) => ReceiveVerdict::StopClosed,
    }
}

/// screencast 空等拍里的验活；manager 已释放同样按死处理。
async fn browser_still_running(manager: &Weak<BrowserManager>) -> bool {
    match manager.upgrade() {
        Some(manager) => manager.is_running().await,
        None => false,
    }
}

/// 刷新「最后已知地址」；读失败沿用旧值——地址只用于展示，不该拖垮推流。
async fn refresh_page_url(page: &PageSession, last_url: &mut String) {
    match page.read_location().await {
        Ok(location) => *last_url = location.url,
        Err(err) => log::warn!("[LLM 浏览器] 跳过 任务=刷新页面地址 原因={err}"),
    }
}

/// 从 `Page.frameNavigated` 里取主框架的新地址。
///
/// 子框架导航带 `parentId`，不能拿来改地址栏；事件来自其他会话时同样忽略。
/// 同文档跳转（`pushState`）不触发本事件，由空等拍里的 [`refresh_page_url`] 兜底。
fn navigated_url(event: &CdpEvent, target_session: &str) -> Option<String> {
    if event.method != "Page.frameNavigated" {
        return None;
    }
    if event.session_id.as_deref() != Some(target_session) {
        return None;
    }
    let frame = event.params.get("frame")?;
    if frame.get("parentId").is_some() {
        return None;
    }
    frame
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

/// 一条非收帧事件的处理入口：导航事件改写 `last_url`，收帧事件走 [`process_event`]。
///
/// 之所以把导航判断放进这里而不是留在收帧循环里：旧实现只在「空等超时」时刷新地址，
/// 页面持续出帧时 `recv` 一直成功，地址永远停在起流时的值（#314）。这里是单测
/// 「持续出帧 + 导航事件」的唯一入口，删掉导航分支会让那条用例变红。
pub(crate) async fn handle_stream_event<S: ScreencastSink>(
    state: &mut ScreencastState,
    sink: &S,
    event: CdpEvent,
    target_session: &str,
    device: DeviceProfile,
    cursor: Option<CursorPoint>,
    last_url: &mut String,
    consecutive_failures: &mut u32,
    now: Instant,
) -> StreamControl {
    if let Some(url) = navigated_url(&event, target_session) {
        if *last_url == url {
            return StreamControl::Continue;
        }
        *last_url = url.clone();
        return StreamControl::Navigated(url);
    }
    if event.method != "Page.screencastFrame" {
        return StreamControl::Continue;
    }
    process_event(
        state,
        sink,
        event,
        target_session,
        device,
        cursor,
        last_url,
        consecutive_failures,
        now,
    )
    .await
}

/// 导航后的截图截止时间账本：每次导航重排，只有最后一次到点才截。
///
/// 时间由调用方传入，单测可以连续喂导航而不 sleep。
#[derive(Default)]
struct ThumbnailDeadline {
    at: Option<Instant>,
}

impl ThumbnailDeadline {
    fn on_navigation(&mut self, now: Instant) {
        self.at = Some(now + THUMBNAIL_SETTLE_DELAY);
    }

    fn pending(&self) -> Option<Instant> {
        self.at
    }

    /// 到点则取走截止时间并返回真；未到点返回假且保留，等待下一次事件或超时。
    fn take_if_due(&mut self, now: Instant) -> bool {
        let due = self.at.is_some_and(|at| now >= at);
        if due {
            self.at = None;
        }
        due
    }
}

/// 磁贴缩略图 watcher 句柄：挂在 Running 上，掉落即 abort 任务。
/// 不设停止信号、不用等它收尾——Running 被 take 走时句柄跟着掉，任务自然结束。
pub(crate) struct ThumbnailWatcher {
    done: tokio::task::JoinHandle<()>,
}

impl Drop for ThumbnailWatcher {
    fn drop(&mut self) {
        self.done.abort();
    }
}

/// 导航驱动的磁贴缩略图任务：只认 `Page.frameNavigated` 主框架事件。
///
/// 页面内点击/输入/滚动/拖拽不产生该事件，因此不会截图；SPA 改 url 也不触发。
/// 导航后延迟 [`THUMBNAIL_SETTLE_DELAY`] 再截图，期间再次导航会重排截止时间，
/// 只截最后一次，避免连点链接时生成一张过时图。
///
/// 注册时补排一次首图，覆盖页面已经完成导航的情况。
///
/// 发布时带拉起时的 `session_id`，manager 按当前会话对账：旧实例的图晚到一步
/// 也不会覆盖新实例已落账的图。
pub(crate) fn spawn_thumbnail_watcher(
    manager: Weak<BrowserManager>,
    page: Arc<PageSession>,
    session_id: String,
) -> ThumbnailWatcher {
    // 先订阅再返回页面，避免脚本的首次导航早于异步任务调度。
    let mut events = page.subscribe_events();
    let done = tokio::spawn(async move {
        let target_session = page.session_id().to_string();
        let mut deadline = ThumbnailDeadline::default();
        deadline.on_navigation(Instant::now());
        loop {
            // 到期先查再等：事件洪流时 `recv` 永远先就绪，超时分支永远轮不到，
            // 到期截图会被连续事件饿死；每轮先查一次到期，最迟下一条事件就落账。
            if deadline.take_if_due(Instant::now()) {
                if let Err(err) =
                    capture_and_publish_thumbnail(&manager, &page, &session_id).await
                {
                    log::warn!("[LLM 浏览器] 跳过 任务=磁贴缩略图 原因={err}");
                }
            }
            let pending = deadline.pending();
            let received = match pending {
                Some(at) => tokio::time::timeout(
                    at.saturating_duration_since(Instant::now()),
                    events.recv(),
                )
                .await
                .ok(),
                None => Some(events.recv().await),
            };
            match received {
                // 超时和持续收到事件两种情况都在循环顶部检查截止时间。
                None => continue,
                Some(Ok(event)) => {
                    if navigated_url(&event, &target_session).is_some() {
                        deadline.on_navigation(Instant::now());
                    }
                }
                // 缩略图不靠逐条事件保序，滞后直接继续等下一条。
                Some(Err(broadcast::error::RecvError::Lagged(_))) => {}
                Some(Err(broadcast::error::RecvError::Closed)) => break,
            }
        }
    });
    ThumbnailWatcher { done }
}

/// 抓一张整页截图，一次产出两张缩略图（400px 正方形磁贴图 + 未裁剪的全幅图）写入状态快照。
pub(crate) async fn capture_and_publish_thumbnail(
    manager: &Weak<BrowserManager>,
    page: &PageSession,
    session_id: &str,
) -> Result<(), BrowserError> {
    let frame_base64 = capture_thumbnail_jpeg(page).await?;
    let (thumbnail, full_thumbnail) = tokio::task::spawn_blocking(move || {
        Ok::<_, BrowserError>((
            thumbnail_from_jpeg(&frame_base64)?,
            full_thumbnail_from_jpeg(&frame_base64)?,
        ))
    })
    .await
    .map_err(|err| BrowserError::Cdp {
        method: "thumbnail".to_string(),
        message: format!("缩略图任务中止：{err}"),
    })??;
    if let Some(manager) = manager.upgrade() {
        manager
            .remember_thumbnail(session_id, thumbnail, full_thumbnail)
            .await;
    }
    Ok(())
}

/// 缩略图用的整页抓帧：走与推流/录制同一把截图锁与同一条超时口径。
async fn capture_thumbnail_jpeg(page: &PageSession) -> Result<String, BrowserError> {
    let _capture_guard = page.capture_lock().await;
    let shot = tokio::time::timeout(
        SCREENSHOT_TIMEOUT,
        page.call(
            "Page.captureScreenshot",
            json!({
                "format": "jpeg",
                "quality": THUMBNAIL_QUALITY,
                "fromSurface": true,
                "captureBeyondViewport": false,
            }),
        ),
    )
    .await
    .map_err(|_| BrowserError::Timeout {
        operation: "Page.captureScreenshot".to_string(),
    })??;
    shot.get("data")
        .and_then(Value::as_str)
        .filter(|data| !data.is_empty())
        .map(str::to_string)
        .ok_or_else(|| BrowserError::Cdp {
            method: "Page.captureScreenshot".to_string(),
            message: "缩略图截图返回缺少 data".to_string(),
        })
}

/// 把整页 jpeg 缩成正方形磁贴缩略图：以左上角为原点裁 `min(宽,高)` 的正方形，
/// 再缩放到 [`THUMBNAIL_SIDE`]，jpeg 质量 [`THUMBNAIL_QUALITY`]。
///
/// 纯 CPU（解码 → 裁剪 → 缩放 → 重编码），调用方负责放进 `spawn_blocking`。
pub(crate) fn thumbnail_from_jpeg(frame_base64: &str) -> Result<String, BrowserError> {
    let bytes = STANDARD
        .decode(frame_base64)
        .map_err(|err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("缩略图 base64 解码失败：{err}"),
        })?;
    let source = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(
        |err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("缩略图 JPEG 解码失败：{err}"),
        },
    )?;
    let (width, height) = (source.width(), source.height());
    if width == 0 || height == 0 {
        return Err(BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: "缩略图源图尺寸为 0".to_string(),
        });
    }
    // 页面原点在左上角：裁导航后首屏信息最集中的那块，不取居中区域。
    let side = width.min(height);
    let square = source.crop_imm(0, 0, side, side);
    let resized = square.resize_exact(
        THUMBNAIL_SIDE,
        THUMBNAIL_SIDE,
        image::imageops::FilterType::Triangle,
    );
    let mut out = Vec::new();
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMBNAIL_QUALITY);
    encoder
        .encode_image(&resized)
        .map_err(|err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("缩略图 JPEG 编码失败：{err}"),
        })?;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(out)))
}

/// 把整页 jpeg 缩成**全幅缩略图**：不裁剪、保持宽高比，宽度超过
/// [`FULL_THUMBNAIL_MAX_WIDTH`] 时等比缩到该宽度；jpeg 质量沿用 [`THUMBNAIL_QUALITY`]。
///
/// 与 [`thumbnail_from_jpeg`] 吃同一张截图：正方形那张给磁贴，这张给不串流的
/// Web/VS Code 面板当静态画面（完整的整页，不裁成方块）。
///
/// 纯 CPU（解码 → 缩放 → 重编码），调用方负责放进 `spawn_blocking`。
pub(crate) fn full_thumbnail_from_jpeg(frame_base64: &str) -> Result<String, BrowserError> {
    let bytes = STANDARD
        .decode(frame_base64)
        .map_err(|err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("全幅缩略图 base64 解码失败：{err}"),
        })?;
    let source = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(
        |err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("全幅缩略图 JPEG 解码失败：{err}"),
        },
    )?;
    let (width, height) = (source.width(), source.height());
    if width == 0 || height == 0 {
        return Err(BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: "全幅缩略图源图尺寸为 0".to_string(),
        });
    }
    let resized = if width > FULL_THUMBNAIL_MAX_WIDTH {
        // 等比算高度，最少 1px，避免极端长图被取整成 0 让编码器报尺寸非法。
        let scaled_height = ((u64::from(height) * u64::from(FULL_THUMBNAIL_MAX_WIDTH)
            / u64::from(width))
        .max(1)) as u32;
        source.resize_exact(
            FULL_THUMBNAIL_MAX_WIDTH,
            scaled_height,
            image::imageops::FilterType::Triangle,
        )
    } else {
        source
    };
    let mut out = Vec::new();
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMBNAIL_QUALITY);
    encoder
        .encode_image(&resized)
        .map_err(|err| BrowserError::Cdp {
            method: "thumbnail".to_string(),
            message: format!("全幅缩略图 JPEG 编码失败：{err}"),
        })?;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(out)))
}

/// 收帧循环对一条事件的去向。
pub(crate) enum StreamControl {
    Continue,
    /// 页面自身跳转：`last_url` 已更新，调用方把新地址同步给状态快照（磁贴读状态）。
    Navigated(String),
    Stop(String),
}

/// 处理一条 `Page.screencastFrame`（调用方已按方法名过滤）。
///
/// 抽成独立函数是为了单测能锁住「会话不匹配计入失败」「ack 失败即停」这些分支。
pub(crate) async fn process_event<S: ScreencastSink>(
    state: &mut ScreencastState,
    sink: &S,
    event: CdpEvent,
    target_session: &str,
    device: DeviceProfile,
    cursor: Option<CursorPoint>,
    url: &str,
    consecutive_failures: &mut u32,
    now: Instant,
) -> StreamControl {
    if event.session_id.as_deref() != Some(target_session) {
        // 单页面会话下走到这里基本只剩异常：不 ack、不推帧，但必须记账，不许无声跳过。
        *consecutive_failures += 1;
        log::warn!(
            target: "p_ai",
            "[LLM 浏览器] 跳过 任务=screencast 帧 原因=会话不匹配 期望={target_session} 实际={} 连续次数={}",
            event.session_id.as_deref().unwrap_or("<无>"),
            *consecutive_failures
        );
        return if *consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
            StreamControl::Stop("连续会话不匹配达上限".to_string())
        } else {
            StreamControl::Continue
        };
    }
    let Some(frame_session_id) = event.params.get("sessionId").and_then(Value::as_i64) else {
        // 没有 sessionId 就没法 ack，Chrome 会停推；明确停流并留日志。
        return StreamControl::Stop("收帧缺少 sessionId，无法 ack".to_string());
    };
    let data = event
        .params
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match handle_frame(
        state,
        sink,
        frame_session_id,
        data,
        device,
        cursor,
        url,
        now,
    )
    .await
    {
        Ok(ScreencastStep::Emitted) => {
            *consecutive_failures = 0;
            StreamControl::Continue
        }
        Ok(ScreencastStep::Throttled) => StreamControl::Continue,
        Ok(ScreencastStep::UnreadableSize) => {
            *consecutive_failures += 1;
            log::warn!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=screencast 帧 原因=JPEG 头读不出尺寸 设备={device:?} 连续次数={}",
                *consecutive_failures
            );
            if *consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                StreamControl::Stop("连续尺寸不可读帧达上限".to_string())
            } else {
                StreamControl::Continue
            }
        }
        Err(err) => {
            // ack 发不出去，Chrome 不会再推；收工不空转。
            StreamControl::Stop(format!("ack 失败：{err}"))
        }
    }
}

/// 一帧 screencast 的处理结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreencastStep {
    Emitted,
    Throttled,
    /// JPEG 头读不出尺寸（`None` 原因为数据损坏或为空）。
    UnreadableSize,
}

#[derive(Default)]
pub(crate) struct ScreencastState {
    last_emit: Option<Instant>,
    pending: Option<ScreenshotFrame>,
    /// 本任务当前世代；`Lagged` 重启时由 manager 推进并就地更新。
    generation: StreamGeneration,
}

impl ScreencastState {
    fn pending_deadline(&self) -> Option<Instant> {
        self.pending.as_ref()?;
        self.last_emit.map(|last| last + SCREENCAST_THROTTLE)
    }

    fn flush(&mut self, sink: &impl ScreencastSink, now: Instant) {
        if let Some(frame) = self.pending.take() {
            self.last_emit = Some(now);
            sink.push_frame(frame);
        }
    }
}

/// ack 与推帧的注入面：单测用它断言「先 ack 再推帧」与节流仍 ack。
///
/// 方法名刻意不叫 emit：事件路由守卫按「点号 + emit」匹配裸 Tauri 事件投递，
/// 这里是纯内部回调，改名避免误报。
pub(crate) trait ScreencastSink {
    fn ack<'a>(&'a self, frame_session_id: i64) -> SinkFuture<'a>;
    fn push_frame(&self, frame: ScreenshotFrame);
}

type SinkFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), BrowserError>> + Send + 'a>>;

struct LiveSink<'a> {
    page: &'a PageSession,
    callback: &'a FrameCallback,
    seed_state: &'a SeedState,
}

impl ScreencastSink for LiveSink<'_> {
    fn ack<'a>(&'a self, frame_session_id: i64) -> SinkFuture<'a> {
        Box::pin(async move {
            self.page
                .call(
                    "Page.screencastFrameAck",
                    json!({ "sessionId": frame_session_id }),
                )
                .await
                .map(|_| ())
        })
    }

    fn push_frame(&self, frame: ScreenshotFrame) {
        // 真推流帧先占住「已有帧上屏」，让仍在飞的补拍结果自行放弃。
        self.seed_state.mark_live_frame();
        (self.callback)(frame);
    }
}

/// 广播滞后后的重启注入面。
///
/// 接口里**没有任何订阅入口**：重启只能重发 `startScreencast`，事件订阅是连接级的，
/// 由 `run()` 在首启时建立一次，之后一直复用。
pub(crate) trait ScreencastRestart {
    fn restart<'a>(&'a self) -> SinkFuture<'a>;
}

struct LiveRestart<'a> {
    page: &'a PageSession,
    device: DeviceProfile,
}

impl ScreencastRestart for LiveRestart<'_> {
    fn restart<'a>(&'a self) -> SinkFuture<'a> {
        Box::pin(async move {
            let [stop, start] = screencast_restart_calls(self.device);
            // stop 失败不致命：start 会重建推流状态；但必须留痕，否则真停不掉时无从排查。
            if let Err(err) = self.page.call(stop.0, stop.1).await {
                log::warn!(
                    target: "p_ai",
                    "[LLM 浏览器] 失败 任务=screencast 自愈 动作=stopScreencast 原因={err} 继续重发 start"
                );
            }
            self.page.call(start.0, start.1).await.map(|_| ())
        })
    }
}

/// 广播滞后后的自愈：重置节流窗口 → 原地重发 `startScreencast`，复用已有订阅。
///
/// `consecutive_failures` 不清零：连续滞后用它累计重启次数，成功推出帧后由
/// [`process_event`] 归零。超过 [`MAX_CONSECUTIVE_FAILURES`] 次仍滞后才放弃，
/// 防止页面疯狂刷新时无限重启。
pub(crate) async fn recover_stream<R: ScreencastRestart>(
    restart: &R,
    state: &mut ScreencastState,
    consecutive_failures: &mut u32,
    reason: &str,
) -> StreamControl {
    *consecutive_failures += 1;
    log::warn!(
        target: "p_ai",
        "[LLM 浏览器] 开始 任务=screencast 自愈 原因={reason} 连续次数={}",
        *consecutive_failures
    );
    if *consecutive_failures > MAX_CONSECUTIVE_FAILURES {
        return StreamControl::Stop(format!(
            "连续推流重启达上限 次数={}",
            *consecutive_failures
        ));
    }
    // 重启后的首帧是新画面，旧的节流窗口不该把它吃掉。
    *state = ScreencastState::default();
    match restart.restart().await {
        Ok(()) => StreamControl::Continue,
        Err(err) => StreamControl::Stop(format!("重启 screencast 失败：{err}")),
    }
}

/// 首帧补拍与推流帧的竞争状态。
///
/// `Page.startScreencast` 只在页面合成重绘时吐帧：页面静止时起流/重启后可能永远没有首帧，
/// 面板会一直黑着。起流与滞后重启都并发补拍一帧；但补拍完成前若已有真推流帧上屏，
/// 就放弃补拍结果，避免用更旧的画面盖掉新帧。
#[derive(Default)]
pub(crate) struct SeedState {
    frame_taken: AtomicBool,
}

impl SeedState {
    /// 补拍抢占：只有「还没有任何帧上屏」时补拍结果才能发出。
    fn claim(&self) -> bool {
        self.frame_taken
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    fn mark_live_frame(&self) {
        self.frame_taken.store(true, Ordering::SeqCst);
    }

    /// 滞后重启等于新一代起流：页面可能又静止，补拍要重新获得机会。
    fn begin_generation(&self) {
        self.frame_taken.store(false, Ordering::SeqCst);
    }
}

/// 首帧补拍的 CDP 注入面：单测用它锁住「没有事件也必定回调一帧」。
pub(crate) trait SeedCapture {
    fn capture_seed<'a>(&'a self) -> SeedFuture<'a>;
    fn seed_cursor(&self) -> Option<CursorPoint>;
}

type SeedFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, BrowserError>> + Send + 'a>>;

struct LiveSeed<'a> {
    page: &'a PageSession,
}

impl SeedCapture for LiveSeed<'_> {
    fn capture_seed<'a>(&'a self) -> SeedFuture<'a> {
        Box::pin(capture_seed_webp(self.page))
    }

    fn seed_cursor(&self) -> Option<CursorPoint> {
        self.page.cursor()
    }
}

/// 静止首帧抓图：与推流共用截图锁与超时，但用 webp 85（screencast 不支持 webp）。
///
/// 不能等 screencast 出帧再抓；这里只抢截图锁，推流路径不持这把锁，不会互相等待。
async fn capture_seed_webp(page: &PageSession) -> Result<String, BrowserError> {
    let _capture_guard = page.capture_lock().await;
    let shot = tokio::time::timeout(
        SCREENSHOT_TIMEOUT,
        page.call(
            "Page.captureScreenshot",
            json!({
                "format": "webp",
                "quality": SEED_QUALITY,
                "fromSurface": true,
                "captureBeyondViewport": false,
            }),
        ),
    )
    .await
    .map_err(|_| BrowserError::Timeout {
        operation: "Page.captureScreenshot".to_string(),
    })??;
    shot.get("data")
        .and_then(Value::as_str)
        .filter(|data| !data.is_empty())
        .map(str::to_string)
        .ok_or_else(|| BrowserError::Cdp {
            method: "Page.captureScreenshot".to_string(),
            message: "首帧补拍返回缺少 data".to_string(),
        })
}

/// 抓一帧静止首帧并走与推流帧完全相同的回调。
///
/// 返回 `Ok(true)` 表示真的回调了一帧；`Ok(false)` 表示补拍期间已有推流帧上屏，
/// 结果被放弃。抓取失败回 `Err`，由调用方记 warn 后走原路（下次重绘仍有帧）。
pub(crate) async fn emit_seed_frame<S: SeedCapture>(
    surface: &S,
    device: DeviceProfile,
    url: &str,
    state: &SeedState,
    stop: Option<&watch::Receiver<bool>>,
    emit: &FrameCallback,
    generation: &StreamGeneration,
) -> Result<bool, BrowserError> {
    let stopped = || stop.is_some_and(|stop| *stop.borrow());
    if stopped() {
        return Ok(false);
    }
    let data = surface.capture_seed().await?;
    // 抓图期间可能已停流/换档：结果不再上屏。
    if stopped() || !state.claim() {
        return Ok(false);
    }
    let (width, height) = device.viewport();
    emit(ScreenshotFrame {
        data_url: format!("data:image/webp;base64,{data}"),
        width,
        height,
        // 与推流帧共用全局帧号：补拍帧占号后，后续推流帧序号更大，前端单调判据不受影响。
        seq: next_frame_seq(),
        session_id: generation.session_id.clone(),
        epoch: generation.epoch,
        device,
        cursor: surface.seed_cursor(),
        url: url.to_string(),
        mode: StreamMode::Screencast,
    });
    Ok(true)
}

/// 并发补拍首帧：停流时自行退出，不在流销毁后还上屏。
fn spawn_seed(
    page: Arc<PageSession>,
    stop: watch::Receiver<bool>,
    device: DeviceProfile,
    url: String,
    state: Arc<SeedState>,
    callback: FrameCallback,
    generation: StreamGeneration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let surface = LiveSeed { page: &page };
        let result = emit_seed_frame(
            &surface,
            device,
            url.as_str(),
            &state,
            Some(&stop),
            &callback,
            &generation,
        )
        .await;
        match result {
            Ok(true) => log::info!(
                target: "p_ai",
                "[LLM 浏览器] 完成 任务=screencast 首帧补拍 设备={device:?} 尺寸={:?} 动作=不等重绘直接下发",
                device.viewport()
            ),
            Ok(false) => log::info!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=screencast 首帧补拍 原因=推流帧先行上屏"
            ),
            Err(err) => log::warn!(
                target: "p_ai",
                "[LLM 浏览器] 失败 任务=screencast 首帧补拍 设备={device:?} 原因={err} 继续等推流帧"
            ),
        }
    })
}

/// 处理一帧：顺序固定 **ack → 读真实尺寸 → 节流 → 回调**。
///
/// 暂缓发送的帧也必须 ack，否则 Chrome 停推。
/// 帧宽高取 JPEG 头里的实际值：滚动条/系统缩放会让它与设备档不同，仍必须照常上屏。
pub(crate) async fn handle_frame<S: ScreencastSink>(
    state: &mut ScreencastState,
    sink: &S,
    frame_session_id: i64,
    data: &str,
    device: DeviceProfile,
    cursor: Option<CursorPoint>,
    url: &str,
    now: Instant,
) -> Result<ScreencastStep, BrowserError> {
    sink.ack(frame_session_id).await?;
    let Some((width, height)) = jpeg_dimensions_from_base64(data) else {
        return Ok(ScreencastStep::UnreadableSize);
    };
    state.pending = Some(ScreenshotFrame {
        data_url: format!("data:image/jpeg;base64,{data}"),
        width,
        height,
        seq: next_frame_seq(),
        session_id: state.generation.session_id.clone(),
        epoch: state.generation.epoch,
        device,
        cursor,
        url: url.to_string(),
        mode: StreamMode::Screencast,
    });
    if state.pending_deadline().is_some_and(|deadline| now < deadline) {
        return Ok(ScreencastStep::Throttled);
    }
    state.flush(sink, now);
    Ok(ScreencastStep::Emitted)
}

/// 回退路径的帧：`mode` 固定为 `Fallback`，面板据此显示降级提示。
fn fallback_frame(
    data_url: String,
    width: u32,
    height: u32,
    device: DeviceProfile,
    cursor: Option<CursorPoint>,
    url: String,
    generation: &StreamGeneration,
) -> ScreenshotFrame {
    ScreenshotFrame {
        data_url,
        width,
        height,
        seq: next_frame_seq(),
        session_id: generation.session_id.clone(),
        epoch: generation.epoch,
        device,
        cursor,
        url,
        mode: StreamMode::Fallback,
    }
}

/// 旧定时抓帧路径：screencast 起不来时的回退，逻辑与改造前一致。
async fn run_fallback(
    manager: Weak<BrowserManager>,
    page: Arc<PageSession>,
    stop: watch::Receiver<bool>,
    callback: FrameCallback,
    id: u64,
    generation: StreamGeneration,
) {
    let mut previous: Option<(String, Option<CursorPoint>)> = None;
    let mut consecutive_failures: u32 = 0;
    let mut url = String::new();
    loop {
        if *stop.borrow() {
            break;
        }
        // 每 tick 先验活再截图：进程崩了、连接断了都不该继续空转。
        let Some(manager) = manager.upgrade() else {
            break;
        };
        if !manager.is_running().await {
            log::info!("[LLM 浏览器] 跳过 任务=截图推流 原因=浏览器已不在运行");
            break;
        }
        let device = manager.device().await;
        match capture(&page).await {
            Ok((data_url, width, height)) => {
                consecutive_failures = 0;
                let cursor = page.cursor();
                let changed = match previous.as_ref() {
                    Some((prev_data, prev_cursor)) => {
                        prev_data != &data_url || prev_cursor != &cursor
                    }
                    None => true,
                };
                // 变化判定在 crate 内：跨 IPC 传 30–80 KB base64 上来再判是白花序列化，
                // 而且判据不是「画面变了」而是「画面变了或光标动了」，光标本来就在这层。
                if changed {
                    // 回退路径每秒只推一帧，顺手刷新地址不会多出可感知的往返。
                    let previous_url = url.clone();
                    refresh_page_url(&page, &mut url).await;
                    if url != previous_url {
                        // 回退路径没有 frameNavigated 可听，地址只能靠这里同步给状态快照。
                        manager.remember_navigated_url(url.clone()).await;
                    }
                    callback(fallback_frame(
                        data_url.clone(),
                        width,
                        height,
                        device,
                        cursor,
                        url.clone(),
                        &generation,
                    ));
                    previous = Some((data_url, cursor));
                }
            }
            Err(err) => {
                consecutive_failures += 1;
                log::warn!(
                    "[LLM 浏览器] 失败 任务=截图 连续次数={} 原因={err}",
                    consecutive_failures
                );
                if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                    log::warn!("[LLM 浏览器] 跳过 任务=截图推流 原因=连续截图失败达上限");
                    break;
                }
            }
        }
        // 睡在循环末尾：截图超时也不会堆积下一帧，天然等价于 `MissedTickBehavior::Delay`。
        tokio::time::sleep(FALLBACK_INTERVAL).await;
    }
    if let Some(manager) = manager.upgrade() {
        manager.clear_stream(id).await;
    }
}

/// 抓一帧：返回 `(dataUrl, 像素宽, 像素高)`，宽高从 JPEG 头读。
pub(crate) async fn capture(page: &PageSession) -> Result<(String, u32, u32), BrowserError> {
    let (data, width, height) = capture_base64(page).await?;
    Ok((format!("data:image/jpeg;base64,{data}"), width, height))
}

/// 尺寸校验失败的两种性质：尺寸不符 vs 一次都没抓到图。
///
/// 混成一堆会导致「抓帧失败」被报成「设备档没生效，实际 0x0」——复审 P2-3 抓到的正是这条。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerifyFailureKind {
    /// 抓到过帧，但尺寸与设备档不符（回执报期望/实际）。
    Dimensions,
    /// 一次都没抓到帧：回真实抓帧错误，不编造设备档结论。
    Capture,
}

pub(crate) fn verify_failure_kind(last_dims: Option<(u32, u32)>) -> VerifyFailureKind {
    match last_dims {
        Some(_) => VerifyFailureKind::Dimensions,
        None => VerifyFailureKind::Capture,
    }
}

/// 尺寸校验的注入面：抓一帧、重发 emulation。抽成窄 trait 是为了能在单测里塞一个
/// 「永远返回尺寸不符」的假实现，断言失败后账本与 CDP 实际档位都回到原档（三审 P3-G）。
pub(crate) trait CaptureSurface {
    fn capture_now<'a>(&'a self) -> SurfaceFuture<'a, (String, u32, u32)>;
    fn apply_device_now<'a>(&'a self, device: DeviceProfile) -> SurfaceFuture<'a, ()>;
}

/// 档位账本：换档失败必须让账本回到失败前的档，否则 page 记目标档、manager 记旧档，
/// 推流与截图各按一套账算尺寸。
pub(crate) trait DeviceLedger {
    fn set_ledger_device(&self, device: DeviceProfile);
}

type SurfaceFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, BrowserError>> + Send + 'a>>;

impl CaptureSurface for PageSession {
    fn capture_now<'a>(&'a self) -> SurfaceFuture<'a, (String, u32, u32)> {
        Box::pin(capture(self))
    }

    fn apply_device_now<'a>(&'a self, device: DeviceProfile) -> SurfaceFuture<'a, ()> {
        Box::pin(apply_device(self, device))
    }
}

impl DeviceLedger for PageSession {
    fn set_ledger_device(&self, device: DeviceProfile) {
        self.set_device_profile(device);
    }
}

/// 抓一帧并要求尺寸等于设备档；不符就重发 emulation 再抓，**总时长受一条预算约束**。
///
/// 换档校验与单帧截图共用这一个函数与同一条预算：先前两条路径各有一套预算
/// （换档最多 6 拍、截图只重试 1 次），档位落定一旦超过截图那 200ms，
/// 换档命令成功而紧接着的截图报错。
///
/// 预算按墙钟算而不按「拍数 × 单拍超时」：单拍上限 20s、6 拍最坏 121s，
/// 会先撞工具的 120s 超时，用户拿到的就是一句超时（三审 P2-B）。
///
/// 抓帧失败与尺寸不符分开计账：抓帧一次都没成功时回的是那条真实抓帧错误，
/// 不会把「抓不到图」伪装成「设备档没生效，实际 0x0」。连接关闭这类致命错误立即上抛。
pub(crate) async fn capture_verified<S: CaptureSurface + ?Sized>(
    surface: &S,
    device: DeviceProfile,
) -> Result<(String, u32, u32), BrowserError> {
    capture_verified_within(surface, device, CAPTURE_VERIFY_BUDGET).await
}

/// 同 [`capture_verified`]，预算由调用方给（单测用短预算，不必真等 5 秒）。
pub(crate) async fn capture_verified_within<S: CaptureSurface + ?Sized>(
    surface: &S,
    device: DeviceProfile,
    budget: Duration,
) -> Result<(String, u32, u32), BrowserError> {
    let deadline = Instant::now() + budget;
    let (expected_width, expected_height) = device.viewport();
    let mut last_dims: Option<(u32, u32)> = None;
    let mut last_capture_error: Option<BrowserError> = None;
    let mut reapplies = 0u32;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, surface.capture_now()).await {
            Err(_) => break,
            Ok(Ok((data, width, height))) => {
                last_dims = Some((width, height));
                last_capture_error = None;
                if width == expected_width && height == expected_height {
                    return Ok((data, width, height));
                }
            }
            Ok(Err(err @ (BrowserError::Closed | BrowserError::Pipe { .. }))) => return Err(err),
            Ok(Err(err)) => last_capture_error = Some(err),
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        // 尺寸不符才重发 emulation，且重发次数有上限；抓帧本身失败时只等一拍再看。
        if last_dims.is_some() && reapplies < MAX_DEVICE_REAPPLY {
            reapplies += 1;
            log::warn!(
                "[LLM 浏览器] 跳过 任务=截图尺寸校验 设备={device:?} 期望={expected_width}x{expected_height} 第{reapplies}次 动作=重发 emulation 再抓"
            );
            match tokio::time::timeout(remaining, surface.apply_device_now(device)).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => return Err(err),
                Err(_) => break,
            }
        } else {
            tokio::time::sleep(DEVICE_VERIFY_INTERVAL.min(remaining)).await;
        }
    }
    // 判定走生产路径，不再只被 debug_assert 调用（三审 P3-F 的同条口径）。
    match verify_failure_kind(last_dims) {
        VerifyFailureKind::Dimensions => {
            let (width, height) = last_dims.unwrap_or((0, 0));
            Err(BrowserError::Viewport {
                device: format!("{device:?}"),
                expected: format!("{expected_width}x{expected_height}"),
                actual: format!("{width}x{height}"),
            })
        }
        VerifyFailureKind::Capture => Err(last_capture_error.unwrap_or(BrowserError::Cdp {
            method: "Page.captureScreenshot".to_string(),
            message: "尺寸校验期间没有取到任何一帧".to_string(),
        })),
    }
}

/// 换档并在失败时把**账本与 CDP 实际档位一起**回滚到 `previous`。
///
/// 只回账本不回 CDP，会让 CDP 停在目标档、账本记旧档，后续截图的期望尺寸与
/// 真实页面尺寸必然对不上（三审 P3-D）。回滚本身失败时账本跟着 CDP 停在目标档，
/// 不写成「已回到旧档」这种和实际不符的账。
pub(crate) async fn switch_device_verified<S>(
    surface: &S,
    device: DeviceProfile,
    previous: DeviceProfile,
) -> Result<(), BrowserError>
where
    S: CaptureSurface + DeviceLedger + ?Sized,
{
    surface.apply_device_now(device).await?;
    tokio::time::sleep(DEVICE_SETTLE_DELAY).await;
    match capture_verified(surface, device).await {
        Ok(_) => Ok(()),
        Err(err) => {
            match surface.apply_device_now(previous).await {
                Ok(()) => surface.set_ledger_device(previous),
                Err(rollback) => {
                    // CDP 仍停在目标档：账本跟着实际走，让上层与回执都不撒谎。
                    surface.set_ledger_device(device);
                    log::warn!(
                        "[LLM 浏览器] 失败 任务=换档回滚 CDP 档位 目标档={device:?} 回滚档位={previous:?} 原因={rollback}"
                    );
                }
            }
            log::warn!(
                "[LLM 浏览器] 失败 任务=换档校验 设备={device:?} 回滚档位={previous:?} 原因={err}"
            );
            Err(err)
        }
    }
}

/// 抓一帧的裸 JPEG 字节（GIF 录制用）。与推流共用同一把截图锁与同一条
/// 抓帧路径，录制只是按自己的节拍在锁里排队抓帧，不另起一条抓帧通道。
pub(crate) async fn capture_jpeg_bytes(
    page: &PageSession,
) -> Result<(Vec<u8>, u32, u32), BrowserError> {
    let (data, width, height) = capture_base64(page).await?;
    let bytes = STANDARD.decode(&data).map_err(|err| BrowserError::Cdp {
        method: "Page.captureScreenshot".to_string(),
        message: format!("截图 base64 解码失败：{err}"),
    })?;
    Ok((bytes, width, height))
}

async fn capture_base64(page: &PageSession) -> Result<(String, u32, u32), BrowserError> {
    // 截图互斥：推流、单帧截图、GIF 同抢一把锁，同一时刻只有一个 captureScreenshot。
    let _capture_guard = page.capture_lock().await;
    let shot = tokio::time::timeout(
        SCREENSHOT_TIMEOUT,
        page.call(
            "Page.captureScreenshot",
            json!({
                "format": "jpeg",
                "quality": JPEG_QUALITY,
                "captureBeyondViewport": false,
            }),
        ),
    )
    .await
    .map_err(|_| BrowserError::Timeout {
        operation: "Page.captureScreenshot".to_string(),
    })??;
    let data = shot
        .get("data")
        .and_then(Value::as_str)
        .filter(|data| !data.is_empty())
        .ok_or_else(|| BrowserError::Cdp {
            method: "Page.captureScreenshot".to_string(),
            message: "返回缺少 data".to_string(),
        })?;
    let (width, height) = jpeg_dimensions_from_base64(data).ok_or_else(|| BrowserError::Cdp {
        method: "Page.captureScreenshot".to_string(),
        message: "JPEG 头里读不出尺寸".to_string(),
    })?;
    Ok((data.to_string(), width, height))
}

/// 把页面定成设备档：尺寸 + `mobile` + `deviceScaleFactor: 1`，不切 UA。
pub(crate) async fn apply_device(
    page: &PageSession,
    device: DeviceProfile,
) -> Result<(), BrowserError> {
    let (width, height) = device.viewport();
    page.call(
        "Emulation.setDeviceMetricsOverride",
        json!({
            "width": width,
            "height": height,
            "deviceScaleFactor": 1,
            "mobile": device.mobile(),
        }),
    )
    .await?;
    page.set_device_profile(device);
    Ok(())
}

/// 把页面定成明暗偏好档（`prefers-color-scheme`），与设备尺寸是两个独立的 emulation 面。
pub(crate) async fn apply_color_scheme(
    page: &PageSession,
    scheme: ColorScheme,
) -> Result<(), BrowserError> {
    let (method, params) = color_scheme_cdp_call(scheme);
    page.call(method, params).await?;
    Ok(())
}

/// 只解码前若干字符，从 JPEG 的 SOF 段读宽高。
fn jpeg_dimensions_from_base64(data: &str) -> Option<(u32, u32)> {
    let take = data.len().min(JPEG_HEADER_DECODE_CHARS) & !3; // 对齐到 4 字符边界
    let bytes = STANDARD.decode(&data[..take]).ok()?;
    jpeg_dimensions(&bytes)
}

/// 扫 JPEG 段找 SOF（`FFC0..FFCF`，排除 DHT/JPG/DAC），读出高与宽。
fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut index = 2;
    while index + 9 < bytes.len() {
        if bytes[index] != 0xFF {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        // 无长度字段的标记：SOI / EOI / TEM / RSTn。
        if matches!(marker, 0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7) {
            index += 2;
            continue;
        }
        let length = u16::from_be_bytes([bytes[index + 2], bytes[index + 3]]) as usize;
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
            let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]) as u32;
            return Some((width, height));
        }
        index += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// 尺寸校验的假实现：抓帧结果按队列出，重发 emulation 记账。
    ///
    /// 三审 P3-G：真机上 headless 根本构造不出「尺寸不符」，所以要断言
    /// 「失败后账本与 CDP 实际档位都回到原档」只能在可注入面上做。
    struct FakeSurface {
        ledger: Mutex<DeviceProfile>,
        captures: Mutex<VecDeque<FakeCapture>>,
        /// 每次 `apply_device_now` 收到的档位，按顺序记，用于断言回滚真的下发了。
        applies: Mutex<Vec<DeviceProfile>>,
        /// 若等于某个档位，则把这一档的下发返回失败（模拟回滚下发失败）。
        fail_apply_for: Option<DeviceProfile>,
        /// 抓一帧要花的墙钟时间：模拟「页面正在导航，截图迟迟不回」。
        hang_capture: Option<Duration>,
    }

    enum FakeCapture {
        Frame { width: u32, height: u32 },
        /// 抓帧失败，回一条 CDP 错误。
        Error,
    }

    impl FakeSurface {
        fn new(ledger: DeviceProfile, captures: Vec<FakeCapture>) -> Self {
            Self {
                ledger: Mutex::new(ledger),
                captures: Mutex::new(captures.into()),
                applies: Mutex::new(Vec::new()),
                fail_apply_for: None,
                hang_capture: None,
            }
        }

        fn with_hanging_capture(mut self, duration: Duration) -> Self {
            self.hang_capture = Some(duration);
            self
        }

        fn with_failed_rollback(mut self, device: DeviceProfile) -> Self {
            self.fail_apply_for = Some(device);
            self
        }

        fn applies(&self) -> Vec<DeviceProfile> {
            self.applies.lock().unwrap().clone()
        }
    }

    impl CaptureSurface for FakeSurface {
        fn capture_now<'a>(&'a self) -> SurfaceFuture<'a, (String, u32, u32)> {
            // 卡住的拍优先：模拟「页面正在导航、截图迟迟不回」。
            if let Some(hang) = self.hang_capture {
                return Box::pin(async move {
                    tokio::time::sleep(hang).await;
                    // 睡得再久也回一个尺寸不符的帧：旧实现会继续按拍数往下走。
                    Ok((String::from("late-frame"), 100, 100))
                });
            }
            let next = {
                let mut queue = self.captures.lock().unwrap();
                // 队列剩一个时停在它上面：尺寸一直不符的场就是「每次都这样」。
                if queue.len() > 1 {
                    queue.pop_front().unwrap()
                } else {
                    match queue.front() {
                        Some(FakeCapture::Frame { width, height }) => FakeCapture::Frame {
                            width: *width,
                            height: *height,
                        },
                        _ => FakeCapture::Error,
                    }
                }
            };
            Box::pin(async move {
                match next {
                    FakeCapture::Frame { width, height } => {
                        Ok((String::from("frame-data"), width, height))
                    }
                    FakeCapture::Error => Err(BrowserError::Cdp {
                        method: "Page.captureScreenshot".to_string(),
                        message: "抓帧失败：连接正常但不回帧".to_string(),
                    }),
                }
            })
        }

        fn apply_device_now<'a>(&'a self, device: DeviceProfile) -> SurfaceFuture<'a, ()> {
            let failed = self.fail_apply_for == Some(device);
            self.applies.lock().unwrap().push(device);
            Box::pin(async move {
                if failed {
                    Err(BrowserError::Cdp {
                        method: "Emulation.setDeviceMetricsOverride".to_string(),
                        message: "回滚下发失败".to_string(),
                    })
                } else {
                    Ok(())
                }
            })
        }
    }

    impl DeviceLedger for FakeSurface {
        fn set_ledger_device(&self, device: DeviceProfile) {
            *self.ledger.lock().unwrap() = device;
        }
    }

    impl FakeSurface {
        fn ledger_device(&self) -> DeviceProfile {
            *self.ledger.lock().unwrap()
        }
    }

    #[tokio::test]
    async fn switch_device_should_rollback_ledger_and_cdp_when_size_never_matches() {
        // 三审 P3-D：回滚必须同时把 CDP 实际档位改回旧档，不能只改账本。
        let surface = FakeSurface::new(
            DeviceProfile::Phone,
            vec![FakeCapture::Frame {
                width: 402,
                height: 874,
            }],
        );
        let err = switch_device_verified(&surface, DeviceProfile::Tablet, DeviceProfile::Phone)
            .await
            .expect_err("尺寸始终不符必须失败，不许当成功");
        assert!(
            matches!(err, BrowserError::Viewport { .. }),
            "回的应当是尺寸不符，实际：{err}"
        );
        assert_eq!(
            surface.ledger_device(),
            DeviceProfile::Phone,
            "账本要回到失败前的档"
        );
        let applies = surface.applies();
        assert_eq!(
            applies.first(),
            Some(&DeviceProfile::Tablet),
            "先下发的是目标档"
        );
        assert_eq!(
            applies.last(),
            Some(&DeviceProfile::Phone),
            "最后必须真的把 CDP 改回旧档，而不是只动账本"
        );
        // 重发 emulation 有上限：1 次首发 + 最多 MAX_DEVICE_REAPPLY 次重发 + 1 次回滚。
        assert_eq!(
            applies.len() as u32,
            1 + MAX_DEVICE_REAPPLY + 1,
            "重发次数必须有上限，实际下发序列：{applies:?}"
        );
    }

    #[tokio::test]
    async fn switch_device_should_keep_ledger_on_actual_device_when_rollback_fails() {
        // 回滚下发失败时 CDP 仍停在目标档：账本必须跟着实际，不写成「已回到旧档」。
        let surface = FakeSurface::new(
            DeviceProfile::Phone,
            vec![FakeCapture::Frame {
                width: 402,
                height: 874,
            }],
        )
        .with_failed_rollback(DeviceProfile::Phone);
        let _ = switch_device_verified(&surface, DeviceProfile::Tablet, DeviceProfile::Phone)
            .await
            .expect_err("尺寸始终不符必须失败");
        assert_eq!(
            surface.ledger_device(),
            DeviceProfile::Tablet,
            "回滚没成功就不能把账本写成旧档"
        );
    }

    #[tokio::test]
    async fn switch_device_should_report_real_capture_error_and_still_rollback() {
        // 抓帧一次都没成功：回真实抓帧错误，不报「设备档没生效，实际 0x0」，账本照样回滚。
        let surface = FakeSurface::new(DeviceProfile::Phone, vec![FakeCapture::Error]);
        let err = switch_device_verified(&surface, DeviceProfile::Tablet, DeviceProfile::Phone)
            .await
            .expect_err("抓帧一直失败必须失败");
        match err {
            BrowserError::Cdp { method, message } => {
                assert_eq!(method, "Page.captureScreenshot");
                assert!(
                    message.contains("不回帧"),
                    "要回的是那条真实抓帧错误，实际：{message}"
                );
            }
            other => panic!("不许把抓帧失败报成尺寸结论，实际：{other}"),
        }
        assert_eq!(surface.ledger_device(), DeviceProfile::Phone);
        assert_eq!(surface.applies().last(), Some(&DeviceProfile::Phone));
    }

    #[tokio::test]
    async fn switch_device_should_succeed_when_size_matches_after_transient_mismatch() {
        let surface = FakeSurface::new(
            DeviceProfile::Phone,
            vec![
                FakeCapture::Frame {
                    width: 402,
                    height: 874,
                },
                FakeCapture::Frame {
                    width: 834,
                    height: 1210,
                },
            ],
        );
        switch_device_verified(&surface, DeviceProfile::Tablet, DeviceProfile::Phone)
            .await
            .expect("第二拍尺寸对上就该成功");
        assert_eq!(
            surface.applies(),
            vec![DeviceProfile::Tablet, DeviceProfile::Tablet],
            "一次重发后对上即止，不许回滚、不许继续重发"
        );
        assert_eq!(
            surface.ledger_device(),
            DeviceProfile::Phone,
            "成功路径不写账本，写账本由 manager 在成功后做"
        );
    }

    #[tokio::test]
    async fn capture_verified_should_finish_within_budget_instead_of_piling_attempts() {
        // 三审 P2-B：单拍卡住时旧实现按「6 拍 × 单拍超时」累加，最坏 121s，
        // 会先撞工具的 120s 超时。这里单拍设成 3s：旧实现要跑 18s，这条必然红。
        let surface = FakeSurface::new(DeviceProfile::Phone, vec![FakeCapture::Error])
            .with_hanging_capture(Duration::from_secs(3));
        let budget = Duration::from_millis(300);
        let started = Instant::now();
        let err = capture_verified_within(&surface, DeviceProfile::Tablet, budget)
            .await
            .expect_err("单拍卡住又抓不到合尺寸的帧必须失败");
        let elapsed = started.elapsed();
        assert!(
            elapsed < budget + Duration::from_secs(1),
            "总时长必须受墙钟预算约束，实际耗时 {elapsed:?}"
        );
        assert!(
            matches!(err, BrowserError::Cdp { .. }),
            "卡住的拍没抓到任何一帧，应回真实抓帧错误，实际：{err}"
        );
    }

    #[test]
    fn verify_failure_should_not_report_zero_dimensions_when_no_frame_was_captured() {
        // 复审 P2-3：抓帧一次都没成功时不许报「设备档没生效，实际 0x0」。
        assert_eq!(verify_failure_kind(None), VerifyFailureKind::Capture);
        assert_eq!(
            verify_failure_kind(Some((402, 874))),
            VerifyFailureKind::Dimensions
        );
    }

    #[test]
    fn color_scheme_cdp_call_should_use_set_emulated_media() {
        // CDP 没有 Emulation.setPrefersColorScheme（前端实测 wasn't found），
        // 只能走 setEmulatedMedia 的 features 通道；方法名与结构都在这条锁里。
        let (method, params) = color_scheme_cdp_call(ColorScheme::Dark);
        assert_eq!(method, "Emulation.setEmulatedMedia");
        assert_eq!(
            params,
            json!({ "features": [{ "name": "prefers-color-scheme", "value": "dark" }] })
        );

        let (method, params) = color_scheme_cdp_call(ColorScheme::Light);
        assert_eq!(method, "Emulation.setEmulatedMedia");
        assert_eq!(
            params,
            json!({ "features": [{ "name": "prefers-color-scheme", "value": "light" }] })
        );

        let (method, params) = color_scheme_cdp_call(ColorScheme::NoPreference);
        assert_eq!(method, "Emulation.setEmulatedMedia");
        assert_eq!(
            params,
            json!({ "features": [] }),
            "清除模拟必须传空 features，不是 no-preference 之类的假值"
        );
    }

    /// 最小合法 JPEG 头（SOI + SOF0），足够 `jpeg_dimensions` 读出宽高。
    fn jpeg_base64(width: u16, height: u16) -> String {
        let bytes = [
            0xFF, 0xD8, // SOI
            0xFF, 0xC0, // SOF0
            0x00, 0x11, // 段长
            0x08, // 精度
            (height >> 8) as u8,
            height as u8,
            (width >> 8) as u8,
            width as u8,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        STANDARD.encode(bytes)
    }

    #[derive(Default)]
    struct RecordingSink {
        ops: Mutex<Vec<String>>,
        frames: Mutex<Vec<ScreenshotFrame>>,
    }

    impl ScreencastSink for RecordingSink {
        fn ack<'a>(&'a self, frame_session_id: i64) -> SinkFuture<'a> {
            self.ops
                .lock()
                .unwrap()
                .push(format!("ack:{frame_session_id}"));
            Box::pin(async { Ok(()) })
        }

        fn push_frame(&self, frame: ScreenshotFrame) {
            self.ops
                .lock()
                .unwrap()
                .push(format!("frame:{}", frame.seq));
            self.frames.lock().unwrap().push(frame);
        }
    }

    /// 滞后重启的假实现：只记次数，不碰任何订阅。
    #[derive(Default)]
    struct FakeRestart {
        restarts: Mutex<u32>,
    }

    impl FakeRestart {
        fn restart_count(&self) -> u32 {
            *self.restarts.lock().unwrap()
        }
    }

    impl ScreencastRestart for FakeRestart {
        fn restart<'a>(&'a self) -> SinkFuture<'a> {
            *self.restarts.lock().unwrap() += 1;
            Box::pin(async { Ok(()) })
        }
    }

    #[test]
    fn screencast_start_params_should_pin_format_quality_and_viewport() {
        let params = screencast_start_params(DeviceProfile::Phone);
        assert_eq!(params.get("format"), Some(&json!("jpeg")));
        assert_eq!(params.get("quality"), Some(&json!(85)));
        assert_eq!(params.get("maxWidth"), Some(&json!(402)));
        assert_eq!(params.get("maxHeight"), Some(&json!(874)));
        assert_eq!(params.get("everyNthFrame"), Some(&json!(1)));
    }

    /// 首帧补拍的假实现：`data` 为 None 时模拟抓图失败。
    struct FakeSeed {
        data: Option<String>,
        cursor: Option<CursorPoint>,
    }

    impl SeedCapture for FakeSeed {
        fn capture_seed<'a>(&'a self) -> SeedFuture<'a> {
            let data = self.data.clone();
            Box::pin(async move { data.ok_or(BrowserError::Closed) })
        }

        fn seed_cursor(&self) -> Option<CursorPoint> {
            self.cursor
        }
    }

    fn recording_callback() -> (FrameCallback, Arc<Mutex<Vec<ScreenshotFrame>>>) {
        let frames: Arc<Mutex<Vec<ScreenshotFrame>>> = Arc::default();
        let sink = frames.clone();
        let callback: FrameCallback = Arc::new(move |frame| sink.lock().unwrap().push(frame));
        (callback, frames)
    }

    fn test_generation() -> StreamGeneration {
        StreamGeneration {
            session_id: "sess-test".to_string(),
            epoch: 3,
        }
    }

    #[tokio::test]
    async fn seed_frame_should_emit_without_any_screencast_event() {
        let surface = FakeSeed {
            data: Some("AAAA".to_string()),
            cursor: Some(CursorPoint {
                x: 12.0,
                y: 34.0,
                visible: true,
            }),
        };
        let state = SeedState::default();
        let (callback, frames) = recording_callback();
        let emitted = emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            None,
            &callback,
            &test_generation(),
        )
        .await
        .expect("补拍成功不应报错");
        assert!(emitted, "没有 screencast 事件时补拍必须下发一帧");
        let frames = frames.lock().unwrap();
        assert_eq!(frames.len(), 1);
        assert!(frames[0].data_url.starts_with("data:image/webp;base64,"));
        assert_eq!(frames[0].width, 402);
        assert_eq!(frames[0].height, 874);
        assert!(frames[0].seq > 0, "补拍帧必须占用全局帧号");
        assert_eq!(frames[0].mode, StreamMode::Screencast);
        assert_eq!(frames[0].url, "https://example.test/");
        assert_eq!(frames[0].cursor, surface.cursor);
        // 补拍帧也要带世代，否则前端无法按 (sessionId, epoch) 认领。
        assert_eq!(frames[0].session_id, "sess-test");
        assert_eq!(frames[0].epoch, 3);
    }

    #[tokio::test]
    async fn seed_frame_should_yield_to_live_frame_already_emitted() {
        let surface = FakeSeed {
            data: Some("AAAA".to_string()),
            cursor: None,
        };
        let state = SeedState::default();
        state.mark_live_frame();
        let (callback, frames) = recording_callback();
        let emitted = emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            None,
            &callback,
            &test_generation(),
        )
        .await
        .expect("让位不是错误");
        assert!(!emitted, "真推流帧已上屏时补拍结果必须放弃");
        assert!(frames.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn seed_frame_should_fail_without_emitting_when_capture_fails() {
        let surface = FakeSeed {
            data: None,
            cursor: None,
        };
        let state = SeedState::default();
        let (callback, frames) = recording_callback();
        assert!(emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            None,
            &callback,
            &test_generation(),
        )
        .await
        .is_err());
        assert!(frames.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn seed_frame_should_skip_when_stream_already_stopped() {
        let surface = FakeSeed {
            data: Some("AAAA".to_string()),
            cursor: None,
        };
        let state = SeedState::default();
        let (callback, frames) = recording_callback();
        let (_stop_tx, stop_rx) = watch::channel(true);
        let emitted = emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            Some(&stop_rx),
            &callback,
            &test_generation(),
        )
        .await
        .expect("停流不是错误");
        assert!(!emitted, "已停流的补拍结果不许上屏");
        assert!(frames.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn seed_frame_seq_should_continue_global_sequence_across_generations() {
        let surface = FakeSeed {
            data: Some("AAAA".to_string()),
            cursor: None,
        };
        let state = SeedState::default();
        let (callback, frames) = recording_callback();
        emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            None,
            &callback,
            &test_generation(),
        )
        .await
        .unwrap();
        // 推流帧上屏后滞后重启：新一代补拍必须重新获得机会，且帧号更大。
        state.mark_live_frame();
        state.begin_generation();
        emit_seed_frame(
            &surface,
            DeviceProfile::Phone,
            "https://example.test/",
            &state,
            None,
            &callback,
            &test_generation(),
        )
        .await
        .unwrap();
        let frames = frames.lock().unwrap();
        assert_eq!(frames.len(), 2);
        assert!(
            frames[1].seq > frames[0].seq,
            "补拍帧号必须与推流帧共用同一单调序列"
        );
    }

    #[tokio::test]
    async fn screencast_ack_before_push() {
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let step = handle_frame(
            &mut state,
            &sink,
            7,
            &jpeg_base64(402, 874),
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            Instant::now(),
        )
        .await
        .expect("正常帧不应失败");
        assert_eq!(step, ScreencastStep::Emitted);
        {
            // ack 必须在推帧之前，且用的是帧事件里的 sessionId。
            // 帧号是全局计数器，不锁绝对值，只锁两步的顺序。
            let ops = sink.ops.lock().unwrap();
            assert_eq!(ops.len(), 2, "正常帧只应有 ack 与推帧两步，实际：{ops:?}");
            assert_eq!(ops[0], "ack:7", "收帧顺序必须是先 ack 再推帧");
            assert!(ops[1].starts_with("frame:"), "第二步必须是推帧，实际：{ops:?}");
        }
        let frames = sink.frames.lock().unwrap();
        assert_eq!(frames[0].width, 402);
        assert_eq!(frames[0].height, 874);
        assert!(frames[0].data_url.starts_with("data:image/jpeg;base64,"));
        assert!(frames[0].seq > 0, "推出去的帧必须有帧号");
        assert_eq!(frames[0].mode, StreamMode::Screencast, "screencast 帧必须标记来源");
        assert_eq!(frames[0].url, "https://example.test/", "帧里要带当前地址");
    }

    #[tokio::test]
    async fn screencast_throttle() {
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let t0 = Instant::now();
        let frame = jpeg_base64(402, 874);
        handle_frame(
            &mut state,
            &sink,
            1,
            &frame,
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            t0,
        )
        .await
        .unwrap();
        // 10ms 后的帧距上一推帧不足 66ms：暂存，仍要 ack。
        let step = handle_frame(
            &mut state,
            &sink,
            1,
            &frame,
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            t0 + Duration::from_millis(10),
        )
        .await
        .unwrap();
        assert_eq!(step, ScreencastStep::Throttled);
        {
            let ops = sink.ops.lock().unwrap();
            assert_eq!(ops.len(), 3, "两帧都要 ack，只有第一帧推帧，实际：{ops:?}");
            assert_eq!(ops[0], "ack:1");
            assert!(ops[1].starts_with("frame:"));
            assert_eq!(ops[2], "ack:1", "暂缓发送的帧也必须 ack");
        }
        assert_eq!(sink.frames.lock().unwrap().len(), 1);
        let latest = jpeg_base64(400, 874);
        handle_frame(&mut state, &sink, 2, &latest, DeviceProfile::Phone, None, "",
            t0 + Duration::from_millis(30)).await.expect("尾帧");
        let deadline = state.pending_deadline().expect("静止后仍应唤醒");
        assert_eq!(deadline, t0 + SCREENCAST_THROTTLE);
        state.flush(&sink, deadline);
        assert!(state.pending_deadline().is_none());
        assert_eq!(sink.frames.lock().expect("帧")[1].width, 400);
        let t0 = deadline;
        // 满 66ms 后的帧恢复推送。
        let step = handle_frame(
            &mut state,
            &sink,
            1,
            &frame,
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            t0 + SCREENCAST_THROTTLE,
        )
        .await
        .unwrap();
        assert_eq!(step, ScreencastStep::Emitted);
        assert_eq!(sink.frames.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn screencast_seq_should_continue_across_task_restarts() {
        // 切档会重启推流任务；帧号若随任务归零，前端 `next.seq <= lastSeq` 会把新任务
        // 的前 N 帧全丢掉，5 秒 watchdiag 超时再回退换档，形成无限切档循环。
        let frame = jpeg_base64(402, 874);
        let t0 = Instant::now();

        let first_sink = RecordingSink::default();
        let mut first = ScreencastState::default();
        for offset in [Duration::ZERO, SCREENCAST_THROTTLE] {
            handle_frame(
                &mut first,
                &first_sink,
                1,
                &frame,
                DeviceProfile::Phone,
                None,
                "https://example.test/",
                t0 + offset,
            )
            .await
            .unwrap();
        }
        let last_of_first = first_sink.frames.lock().unwrap().last().unwrap().seq;

        // 模拟换档后的新任务：状态全新（节流窗口也重置），但帧号必须接着走。
        let second_sink = RecordingSink::default();
        let mut second = ScreencastState::default();
        handle_frame(
            &mut second,
            &second_sink,
            1,
            &frame,
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            t0,
        )
        .await
        .unwrap();
        let first_of_second = second_sink.frames.lock().unwrap()[0].seq;
        assert!(
            first_of_second > last_of_first,
            "重启任务后的第一帧 seq 必须大于旧任务末帧：旧={last_of_first} 新={first_of_second}"
        );
    }

    fn screencast_frame_event(session_id: Option<&str>, frame_session_id: i64) -> CdpEvent {
        CdpEvent {
            method: "Page.screencastFrame".to_string(),
            params: json!({
                "sessionId": frame_session_id,
                "data": jpeg_base64(402, 874),
            }),
            session_id: session_id.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn screencast_should_subscribe_before_start() {
        // Chrome 可能在 startScreencast 返回后立刻推首帧：订阅晚一步，
        // 那帧既收不到也不会被 ack，Chrome 就此停推——首帧即永久冻屏。
        let ops = Mutex::new(Vec::new());
        let (_events, started) = subscribe_before_start(
            || {
                ops.lock().unwrap().push("subscribe");
                let (sender, receiver) = broadcast::channel::<CdpEvent>(1);
                drop(sender);
                receiver
            },
            || async {
                ops.lock().unwrap().push("start");
                Ok(Value::Null)
            },
        )
        .await;
        assert!(started.is_ok());
        assert_eq!(
            ops.into_inner().unwrap(),
            ["subscribe", "start"],
            "必须先建立事件订阅再启动 screencast"
        );
    }

    #[test]
    fn classify_receive_should_map_lag_to_recoverable_verdict() {
        // 滞后是「可自愈」而不是「该退出」：调用方据此走原地重启。
        assert!(matches!(
            classify_receive(Err(broadcast::error::RecvError::Lagged(3))),
            ReceiveVerdict::StopLag { skipped: 3 }
        ));
        assert!(matches!(
            classify_receive(Err(broadcast::error::RecvError::Closed)),
            ReceiveVerdict::StopClosed
        ));
        assert!(matches!(
            classify_receive(Ok(screencast_frame_event(Some("session"), 1))),
            ReceiveVerdict::Event(_)
        ));
    }

    #[tokio::test]
    async fn screencast_lag_should_restart_instead_of_exiting() {
        // 广播滞后丢掉的很可能正是待 ack 的 screencastFrame：Chrome 已停推，
        // 必须原地重发 startScreencast，而不是退出等一个并不存在的「下次 start」。
        let restart = FakeRestart::default();
        let mut state = ScreencastState::default();
        state.last_emit = Some(Instant::now());
        let mut failures = 0u32;

        let control = recover_stream(&restart, &mut state, &mut failures, "广播滞后").await;
        assert!(
            matches!(control, StreamControl::Continue),
            "Lagged 后必须继续收帧，不许退出"
        );
        assert_eq!(restart.restart_count(), 1, "Lagged 后必须重启 screencast");
        assert!(state.last_emit.is_none(), "重启必须重置节流窗口");
        assert_eq!(failures, 1, "重启不清零连续失败计数");

        let [stop, start] = screencast_restart_calls(DeviceProfile::Phone);
        assert_eq!(stop.0, "Page.stopScreencast", "重启必须先停旧推流");
        assert_eq!(
            start.0, "Page.startScreencast",
            "重启必须重发 startScreencast"
        );
        assert_eq!(
            start.1,
            screencast_start_params(DeviceProfile::Phone),
            "start 参数必须与首启一致"
        );
    }

    #[tokio::test]
    async fn screencast_should_stop_after_lag_restart_budget() {
        // 页面疯狂刷新时不能无限重启：连续失败计数不清零，超过 5 次才放弃。
        let restart = FakeRestart::default();
        let mut state = ScreencastState::default();
        let mut failures = 0u32;
        for expected in 1..=MAX_CONSECUTIVE_FAILURES {
            let control = recover_stream(&restart, &mut state, &mut failures, "广播滞后").await;
            assert!(
                matches!(control, StreamControl::Continue),
                "第 {expected} 次滞后仍应重启"
            );
            assert_eq!(failures, expected);
        }
        let control = recover_stream(&restart, &mut state, &mut failures, "广播滞后").await;
        assert!(
            matches!(control, StreamControl::Stop(_)),
            "连续滞后超过 5 次必须退出"
        );
        assert_eq!(
            restart.restart_count(),
            MAX_CONSECUTIVE_FAILURES,
            "判定放弃的那一次不再重启"
        );
    }

    #[tokio::test]
    async fn screencast_lag_restart_should_reuse_the_same_subscription() {
        // 重启只重发 startScreencast；订阅是连接级的，重启前后必须还是同一个接收器。
        let (sender, mut events) = broadcast::channel::<CdpEvent>(2);
        let restart = FakeRestart::default();
        let mut state = ScreencastState::default();
        let mut failures = 0u32;

        // 容量 2 灌 3 条：接收器落后 1 条，下一次 recv 必得 Lagged。
        for frame_id in 1..=3 {
            sender
                .send(screencast_frame_event(Some("session"), frame_id))
                .unwrap();
        }
        assert!(matches!(
            classify_receive(events.recv().await),
            ReceiveVerdict::StopLag { .. }
        ));

        let control = recover_stream(&restart, &mut state, &mut failures, "广播滞后").await;
        assert!(matches!(control, StreamControl::Continue));
        assert_eq!(restart.restart_count(), 1);

        // 重启不经过任何订阅动作，重启前已缓冲的帧仍能从原接收器收到。
        assert!(
            matches!(
                classify_receive(events.recv().await),
                ReceiveVerdict::Event(_)
            ),
            "重启必须复用原订阅，重建订阅会丢掉已缓冲的帧"
        );
    }

    #[tokio::test]
    async fn screencast_session_mismatch_should_count_towards_failing() {
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let mut failures = 0u32;
        let event = screencast_frame_event(Some("other-session"), 1);
        for expected in 1..MAX_CONSECUTIVE_FAILURES {
            let control = process_event(
                &mut state,
                &sink,
                event.clone(),
                "expected-session",
                DeviceProfile::Phone,
                None,
                "https://example.test/",
                &mut failures,
                Instant::now(),
            )
            .await;
            assert!(matches!(control, StreamControl::Continue));
            assert_eq!(failures, expected, "会话不匹配必须计入连续失败");
        }
        let control = process_event(
            &mut state,
            &sink,
            event,
            "expected-session",
            DeviceProfile::Phone,
            None,
            "https://example.test/",
            &mut failures,
            Instant::now(),
        )
        .await;
        assert!(
            matches!(control, StreamControl::Stop(_)),
            "连续会话不匹配达上限必须停流"
        );
        assert!(
            sink.frames.lock().unwrap().is_empty(),
            "不匹配的帧不许推给前端"
        );
    }

    #[tokio::test]
    async fn screencast_should_treat_missing_or_stopped_browser_as_dead() {
        // screencast 不每 tick 调 page()：空等拍必须自己验活，否则浏览器崩了只会空转。
        let manager = Arc::new(BrowserManager::new(std::path::PathBuf::from("unused-profile")));
        let weak = Arc::downgrade(&manager);
        assert!(
            !browser_still_running(&weak).await,
            "没有运行中的浏览器时必须判死"
        );
        drop(manager);
        assert!(
            !browser_still_running(&weak).await,
            "manager 已释放时必须判死"
        );
    }

    #[tokio::test]
    async fn screencast_should_emit_actual_size_when_chrome_shrinks_for_scrollbar() {
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let t0 = Instant::now();
        // 真机实测：Desktop 1512x982 在带滚动条的页面 screencast 帧会窄约 37px（1475x982）。
        // 不能按设备档丢帧，否则连续 5 帧后停流；帧自带真实宽高，照常上屏。
        let step = handle_frame(
            &mut state,
            &sink,
            1,
            &jpeg_base64(1475, 982),
            DeviceProfile::Desktop,
            None,
            "https://example.test/",
            t0,
        )
        .await
        .unwrap();
        assert_eq!(step, ScreencastStep::Emitted);
        let frames = sink.frames.lock().unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].width, frames[0].height), (1475, 982));
    }

    #[tokio::test]
    async fn screencast_should_reject_only_unreadable_frame() {
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let step = handle_frame(
            &mut state,
            &sink,
            1,
            "not-a-jpeg",
            DeviceProfile::Desktop,
            None,
            "https://example.test/",
            Instant::now(),
        )
        .await
        .unwrap();
        assert_eq!(step, ScreencastStep::UnreadableSize);
        assert!(sink.frames.lock().unwrap().is_empty());
    }

    #[test]
    fn fallback_frame_should_mark_fallback_mode() {
        // 面板靠这个字段区分「编码糊」和「根本没走 screencast」，不能标错。
        let frame = fallback_frame(
            String::from("data:image/jpeg;base64,AA=="),
            402,
            874,
            DeviceProfile::Phone,
            None,
            String::from("https://example.test/"),
            &test_generation(),
        );
        assert_eq!(frame.mode, StreamMode::Fallback, "回退帧必须标记来源");
        assert_eq!(frame.url, "https://example.test/", "回退帧也要带地址");
        assert!(frame.seq > 0, "回退帧同样占用全局帧号");
        assert_eq!(frame.session_id, "sess-test");
        assert_eq!(frame.epoch, 3);
    }

    #[test]
    fn thumbnail_deadline_should_settle_and_only_fire_for_last_navigation() {
        let mut deadline = ThumbnailDeadline::default();
        let t0 = Instant::now();
        assert!(deadline.pending().is_none());
        assert!(
            !deadline.take_if_due(t0 + Duration::from_secs(10)),
            "没有导航事件不得截图"
        );

        deadline.on_navigation(t0);
        assert_eq!(deadline.pending(), Some(t0 + THUMBNAIL_SETTLE_DELAY));
        assert!(
            !deadline.take_if_due(t0 + THUMBNAIL_SETTLE_DELAY - Duration::from_millis(1)),
            "延迟未到不得截图"
        );

        // 延迟期间又导航：重新计时，旧截止时间作废，只截最后一次。
        let t1 = t0 + Duration::from_secs(1);
        deadline.on_navigation(t1);
        assert!(
            !deadline.take_if_due(t0 + THUMBNAIL_SETTLE_DELAY),
            "旧截止时间必须作废，否则会截到前一个页面的旧图"
        );
        assert_eq!(deadline.pending(), Some(t1 + THUMBNAIL_SETTLE_DELAY));
        assert!(
            deadline.take_if_due(t1 + THUMBNAIL_SETTLE_DELAY),
            "最后一次导航落定后必须截图"
        );
        assert!(
            !deadline.take_if_due(t1 + THUMBNAIL_SETTLE_DELAY + Duration::from_secs(5)),
            "同一截止时间只能生成一张"
        );
        assert!(deadline.pending().is_none());
    }

    #[test]
    fn thumbnail_from_jpeg_should_crop_top_left_square_and_fit_byte_cap() {
        use image::{ImageBuffer, Rgb};

        // 左半 600px 红、右半蓝：居中裁会混进蓝色，只有左上角裁才能全红。
        let mut source = ImageBuffer::from_pixel(1200, 600, Rgb([30u8, 30, 220]));
        for x in 0..600 {
            for y in 0..600 {
                source.put_pixel(x, y, Rgb([220, 30, 30]));
            }
        }
        let mut raw = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 90)
            .encode_image(&source)
            .expect("测试源图应能编码");
        // CDP 的 data 字段是裸 base64，不带 data URI 前缀。
        let input = STANDARD.encode(&raw);

        let thumbnail = thumbnail_from_jpeg(&input).expect("缩略图应生成");
        let encoded = thumbnail
            .strip_prefix("data:image/jpeg;base64,")
            .expect("必须下发 data URI 前缀");
        assert!(
            encoded.len() <= THUMBNAIL_MAX_BYTES,
            "缩略图 base64 长度 {} 超过上限 {}",
            encoded.len(),
            THUMBNAIL_MAX_BYTES
        );
        let bytes = STANDARD.decode(encoded).expect("缩略图应可解码");
        let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)
            .expect("缩略图必须是 JPEG");
        assert_eq!(
            (decoded.width(), decoded.height()),
            (THUMBNAIL_SIDE, THUMBNAIL_SIDE),
            "正方形边长必须缩到 {}px",
            THUMBNAIL_SIDE
        );
        let rgb = decoded.to_rgb8();
        for (x, y) in [
            (0, 0),
            (THUMBNAIL_SIDE - 1, 0),
            (0, THUMBNAIL_SIDE - 1),
            (THUMBNAIL_SIDE - 1, THUMBNAIL_SIDE - 1),
            (THUMBNAIL_SIDE / 2, THUMBNAIL_SIDE / 2),
        ] {
            let pixel = rgb.get_pixel(x, y);
            assert!(
                pixel[0] > 150 && pixel[2] < 100,
                "({x}, {y}) 应落在左上角红色区，实际 {pixel:?}；出现蓝色说明裁到了中间"
            );
        }
    }

    #[test]
    fn full_thumbnail_from_jpeg_should_keep_whole_page_and_aspect_ratio() {
        use image::{ImageBuffer, Rgb};

        // 左半红、右半蓝：全幅图不许裁，右边必须还在；1200 宽要等比缩到上限宽。
        let mut source = ImageBuffer::from_pixel(1200, 600, Rgb([30u8, 30, 220]));
        for x in 0..600 {
            for y in 0..600 {
                source.put_pixel(x, y, Rgb([220, 30, 30]));
            }
        }
        let mut raw = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 90)
            .encode_image(&source)
            .expect("测试源图应能编码");
        let input = STANDARD.encode(&raw);

        let full = full_thumbnail_from_jpeg(&input).expect("全幅缩略图应生成");
        let encoded = full
            .strip_prefix("data:image/jpeg;base64,")
            .expect("必须下发 data URI 前缀");
        let bytes = STANDARD.decode(encoded).expect("全幅缩略图应可解码");
        let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)
            .expect("全幅缩略图必须是 JPEG");
        assert_eq!(
            (decoded.width(), decoded.height()),
            (FULL_THUMBNAIL_MAX_WIDTH, FULL_THUMBNAIL_MAX_WIDTH / 2),
            "超宽源图必须等比缩到 {} 宽",
            FULL_THUMBNAIL_MAX_WIDTH
        );
        let rgb = decoded.to_rgb8();
        let left = rgb.get_pixel(4, decoded.height() / 2);
        let right = rgb.get_pixel(decoded.width() - 5, decoded.height() / 2);
        assert!(
            left[0] > 150 && left[2] < 100,
            "左缘应仍是红色，实际 {left:?}"
        );
        assert!(
            right[2] > 150 && right[0] < 100,
            "右缘应仍是蓝色（未裁剪），实际 {right:?}"
        );

        // 不超宽的源图不放大、不裁剪：原尺寸保留，只是重编码一次。
        let narrow = ImageBuffer::from_pixel(402, 874, Rgb([220u8, 30, 30]));
        let mut narrow_raw = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut narrow_raw, 90)
            .encode_image(&narrow)
            .expect("窄图应能编码");
        let narrow_input = STANDARD.encode(&narrow_raw);
        let narrow_full = full_thumbnail_from_jpeg(&narrow_input).expect("窄图全幅缩略图应生成");
        let narrow_bytes = STANDARD
            .decode(narrow_full.strip_prefix("data:image/jpeg;base64,").expect("必须带 data URI 前缀"))
            .expect("窄图全幅缩略图应可解码");
        let narrow_decoded =
            image::load_from_memory_with_format(&narrow_bytes, image::ImageFormat::Jpeg)
                .expect("窄图全幅缩略图必须是 JPEG");
        assert_eq!(
            (narrow_decoded.width(), narrow_decoded.height()),
            (402, 874),
            "不超宽的源图不许放大或压扁"
        );
    }

    fn navigation_event(session_id: Option<&str>, url: &str, subframe: bool) -> CdpEvent {
        let mut frame = json!({ "id": "F1", "url": url, "loaderId": "L1" });
        if subframe {
            frame["parentId"] = json!("PARENT");
        }
        CdpEvent {
            method: "Page.frameNavigated".to_string(),
            params: json!({ "frame": frame }),
            session_id: session_id.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn navigation_should_update_frame_url_while_frames_keep_flowing() {
        // 持续出帧时收不到空等拍：只能靠 frameNavigated 更新地址，且更新后不得回退。
        let sink = RecordingSink::default();
        let mut state = ScreencastState::default();
        let mut failures = 0u32;
        let mut last_url = "https://old.test/".to_string();
        let mut now = Instant::now();

        let control = handle_stream_event(
            &mut state,
            &sink,
            screencast_frame_event(Some("expected-session"), 1),
            "expected-session",
            DeviceProfile::Phone,
            None,
            &mut last_url,
            &mut failures,
            now,
        )
        .await;
        assert!(matches!(control, StreamControl::Continue));
        assert_eq!(sink.frames.lock().unwrap()[0].url, "https://old.test/");

        now += SCREENCAST_THROTTLE;
        let control = handle_stream_event(
            &mut state,
            &sink,
            screencast_frame_event(Some("expected-session"), 2),
            "expected-session",
            DeviceProfile::Phone,
            None,
            &mut last_url,
            &mut failures,
            now,
        )
        .await;
        assert!(matches!(control, StreamControl::Continue));
        assert_eq!(
            sink.frames.lock().unwrap().len(),
            2,
            "持续出帧必须持续推给前端（不进入空等超时）"
        );

        now += SCREENCAST_THROTTLE;
        let control = handle_stream_event(
            &mut state,
            &sink,
            navigation_event(Some("expected-session"), "https://new.test/", false),
            "expected-session",
            DeviceProfile::Phone,
            None,
            &mut last_url,
            &mut failures,
            now,
        )
        .await;
        match control {
            StreamControl::Navigated(url) => assert_eq!(url, "https://new.test/"),
            _ => panic!("主框架导航必须回传新地址"),
        }
        assert_eq!(last_url, "https://new.test/", "导航事件必须就地更新最后已知地址");

        // 子框架导航（带 parentId）不换地址，也不影响后续帧。
        let control = handle_stream_event(
            &mut state,
            &sink,
            navigation_event(Some("expected-session"), "https://frame.test/", true),
            "expected-session",
            DeviceProfile::Phone,
            None,
            &mut last_url,
            &mut failures,
            now,
        )
        .await;
        assert!(matches!(control, StreamControl::Continue));
        assert_eq!(last_url, "https://new.test/", "子框架导航不得改地址");

        for frame_session_id in [3, 4] {
            now += SCREENCAST_THROTTLE;
            let control = handle_stream_event(
                &mut state,
                &sink,
                screencast_frame_event(Some("expected-session"), frame_session_id),
                "expected-session",
                DeviceProfile::Phone,
                None,
                &mut last_url,
                &mut failures,
                now,
            )
            .await;
            assert!(matches!(control, StreamControl::Continue));
        }
        let frames = sink.frames.lock().unwrap();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[2].url, "https://new.test/");
        assert_eq!(frames[3].url, "https://new.test/");
        assert!(
            frames.iter().skip(2).all(|frame| frame.url == "https://new.test/"),
            "导航后推出去的帧地址必须跟着变且不得回退"
        );
        assert_eq!(failures, 0, "导航事件不得计入连续失败");
    }
}
