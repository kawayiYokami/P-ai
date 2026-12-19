//! 会话级浏览器页面登记：全应用共用一份 profile 与一个 Chromium 进程，
//! 每个会话键在这个共享进程里拥有自己的页面（tab）。
//!
//! 键是主会话（队长）会话 id；队员会话在工具层解析成队长 id 后再来这里取页面，
//! 取不到键一律报错，不存在「无键默认页面」的回落。页面空闲回收后共享进程与
//! user-data-dir 保留，下次调用按同一 profile 现场拉起或重新开页，登录态不丢。

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::engine::SharedEngine;
use crate::error::BrowserError;
use crate::manager::BrowserManager;
use crate::page::PageSession;
use crate::state::BrowserStateSnapshot;

/// 共享 Chromium profile 的固定目录名；全应用唯一，储存清理永远保留。
pub const SHARED_PROFILE_DIR_NAME: &str = "shared";

/// 广播携带实例所属会话，快照字段保持在顶层，供面板与首页共同消费。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStateEvent {
    pub conversation_id: String,
    #[serde(flatten)]
    pub snapshot: BrowserStateSnapshot,
}

type RegistryStateSink = Arc<dyn Fn(BrowserStateEvent) + Send + Sync>;

fn bind_state_sink(manager: &BrowserManager, conversation_id: String, sink: RegistryStateSink) {
    manager.set_state_sink(Arc::new(move |snapshot| {
        sink(BrowserStateEvent {
            conversation_id: conversation_id.clone(),
            snapshot,
        });
    }));
}

/// 后台维护周期：回收空闲会话页面后由调用路径现场重新拉起。
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(30);

/// 会话页面被关闭的原因。页面关闭但共享 Chromium 进程与 profile 保留。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceClosedReason {
    /// 超过空闲时限且无人订阅。
    Idle,
    /// 拉起新页面时超出注入的会话页面数量上限，按最后活动时间回收最久未用的那个。
    ProcessLimit,
}

/// 关闭通知的载荷：键是会话页面键（主会话 id），主 crate 据此向该会话投递不激活的系统提醒。
#[derive(Debug, Clone)]
pub struct InstanceClosedNotice {
    pub session_key: String,
    pub reason: InstanceClosedReason,
}

/// 关闭通知回调；`llm-browser` 不认识调度与队列，由主 crate 注入投递逻辑。
pub type InstanceClosedHook = Arc<dyn Fn(InstanceClosedNotice) + Send + Sync>;

/// 拉起会话实例失败：会话键非法 / 登记表问题走 `Registry`，浏览器自身故障走 `Browser`。
#[derive(Debug)]
pub enum EnsureRunningError {
    Registry(BrowserRegistryError),
    Browser(BrowserError),
}

impl fmt::Display for EnsureRunningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registry(err) => err.fmt(f),
            Self::Browser(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for EnsureRunningError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserRegistryError {
    /// 会话键为空或不是单个安全的路径段。
    InvalidSessionKey { key: String },
}

impl fmt::Display for BrowserRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSessionKey { key } => {
                write!(f, "浏览器实例键不合法：{key:?}")
            }
        }
    }
}

impl std::error::Error for BrowserRegistryError {}

/// 进程级登记表：每个会话键对应共享 Chromium 进程里的一个页面；
/// 共享进程与 profile 只有一份。会话页面数量受注入的并发上限约束。
pub struct BrowserRegistry {
    /// 全应用唯一的 Chromium 进程与共享 profile。
    engine: Arc<SharedEngine>,
    managers: Mutex<HashMap<String, Arc<BrowserManager>>>,
    last_used: Mutex<HashMap<String, Instant>>,
    state_sink: OnceLock<RegistryStateSink>,
    /// 同时存在的会话页面数上限，由主 crate 用同一份并发口径注入；未注入时不回收。
    process_limit: OnceLock<usize>,
    on_instance_closed: OnceLock<InstanceClosedHook>,
    /// 进程级快照版本单调源：状态快照的版本号从这里取，实例重建不退回旧号。
    version_seq: Arc<AtomicU64>,
    /// 拉起、回收与删除互斥：避免刚回收的实例被并发调用复用，也避免上限判断被并发拉起打穿。
    launch_lock: tokio::sync::Mutex<()>,
}

impl BrowserRegistry {
    fn new(profile_root: PathBuf) -> Self {
        let shared_profile = profile_root.join(SHARED_PROFILE_DIR_NAME);
        Self {
            engine: Arc::new(SharedEngine::new(shared_profile)),
            managers: Mutex::new(HashMap::new()),
            last_used: Mutex::new(HashMap::new()),
            state_sink: OnceLock::new(),
            process_limit: OnceLock::new(),
            on_instance_closed: OnceLock::new(),
            version_seq: Arc::new(AtomicU64::new(0)),
            launch_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// 注入同时存在的会话页面数上限；重复调用忽略后来者。
    pub fn set_process_limit(&self, limit: usize) {
        let _ = self.process_limit.set(limit.max(1));
    }

    /// 注入会话页面关闭通知；重复调用忽略后来者。
    pub fn set_on_instance_closed(&self, hook: InstanceClosedHook) {
        let _ = self.on_instance_closed.set(hook);
    }

    /// 安装状态广播落点：已创建的会话页面逐个补装，之后新建的自动继承。
    pub fn set_state_sink(&self, sink: RegistryStateSink) {
        if self.state_sink.set(sink.clone()).is_err() {
            return;
        }
        for (key, manager) in self.entries() {
            bind_state_sink(&manager, key, sink.clone());
        }
    }

    /// 取该会话的页面管理器；没有就建一个（共享同一个 Chromium 进程与 profile）。
    fn manager_for(&self, session_key: &str) -> Result<Arc<BrowserManager>, BrowserRegistryError> {
        let session_key = session_key.trim();
        validate_session_key(session_key)?;
        if let Some(manager) = self
            .managers
            .lock()
            .ok()
            .and_then(|managers| managers.get(session_key).cloned())
        {
            self.touch(session_key);
            return Ok(manager);
        }
        let manager = Arc::new(BrowserManager::new_in_registry(
            self.engine.clone(),
            self.version_seq.clone(),
        ));
        if let Ok(mut managers) = self.managers.lock() {
            // 并发首次调用可能已经插入：以先到者为准，本次构造的实例直接丢弃。
            if let Some(existing) = managers.get(session_key).cloned() {
                self.touch(session_key);
                return Ok(existing);
            }
            if let Some(sink) = self.state_sink.get() {
                bind_state_sink(&manager, session_key.to_string(), sink.clone());
            }
            managers.insert(session_key.to_string(), manager.clone());
        }
        self.touch(session_key);
        log::info!(
            "[LLM 浏览器] 完成 任务=登记会话页面 会话={session_key} profile={}",
            self.engine.profile_dir().display()
        );
        Ok(manager)
    }

    /// 拉起该会话页面：已运行直接复用；否则先按页面数量上限回收最久未用的会话页面，
    /// 再在共享进程里开自己的页面。
    ///
    /// 共享进程只拉起一次，所有会话页面共用一个 profile；被回收的会话页面连同登记项一起移除，
    /// user-data-dir 留在盘上供下次拉起复用；键取不到一律报错，不回落任何默认页面。
    pub async fn ensure_running_session(
        &self,
        session_key: &str,
    ) -> Result<(Arc<BrowserManager>, Arc<PageSession>), EnsureRunningError> {
        let session_key = session_key.trim();
        let _launch = self.launch_lock.lock().await;
        let manager = self
            .manager_for(session_key)
            .map_err(EnsureRunningError::Registry)?;
        manager.touch_activity().await;
        if let Some(page) = manager.try_get_running().await {
            return Ok((manager, page));
        }
        self.enforce_process_limit(session_key).await;
        let page = manager
            .ensure_running()
            .await
            .map_err(EnsureRunningError::Browser)?;
        self.log_process_summary_async("拉起", Some(session_key))
            .await;
        Ok((manager, page))
    }

    /// 只读查表：不创建、不续命最近使用时间。命令层按会话取实例用。
    pub fn get(&self, session_key: &str) -> Option<Arc<BrowserManager>> {
        let session_key = session_key.trim();
        self.managers
            .lock()
            .ok()
            .and_then(|managers| managers.get(session_key).cloned())
    }

    /// 全部实例（心跳按窗口标签遍历、无会话参数的场景用）。
    pub fn managers(&self) -> Vec<Arc<BrowserManager>> {
        self.entries().into_iter().map(|(_key, manager)| manager).collect()
    }

    fn entries(&self) -> Vec<(String, Arc<BrowserManager>)> {
        self.managers
            .lock()
            .map(|managers| {
                managers
                    .iter()
                    .map(|(key, manager)| (key.clone(), manager.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 最近一次使用过的实例；前端命令签名未带会话键时的过渡入口。
    pub fn most_recent(&self) -> Option<Arc<BrowserManager>> {
        let (key, managers) = {
            let managers = self.managers.lock().ok()?;
            let last_used = self.last_used.lock().ok()?;
            let key = last_used
                .iter()
                .max_by_key(|(_key, at)| **at)
                .map(|(key, _)| key.clone())?;
            (key, managers)
        };
        self.touch(&key);
        managers.get(&key).cloned()
    }

    /// 退出钩子：持拉起锁快照并逐一组优雅关闭，最后关闭共享进程。
    pub async fn shutdown_all(&self) {
        let _launch = self.launch_lock.lock().await;
        let managers = self.managers();
        for manager in managers {
            manager.shutdown().await;
        }
        self.engine.shutdown().await;
    }

    /// 后台维护：清超时订阅者，并回收空闲或已自行退出的实例。
    ///
    /// 锁内只做「摘表 + 判定要关谁」；优雅关闭与通知放到锁外，避免一个实例的关闭
    /// 拖住其他实例的拉起与删除。
    pub async fn run_maintenance(self: Arc<Self>) {
        log::info!(
            "[LLM 浏览器] 开始 任务=后台维护 间隔秒数={}",
            MAINTENANCE_INTERVAL.as_secs()
        );
        let mut ticker = tokio::time::interval(MAINTENANCE_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let mut reclaim: Vec<(String, Arc<BrowserManager>, Option<Duration>)> = Vec::new();
            {
                let _launch = self.launch_lock.lock().await;
                for (key, manager) in self.entries() {
                    manager.expire_subscribers().await;
                    if !manager.is_running().await {
                        // 进程已自行退出：视作终态回收，不留登记项。
                        self.drop_instance(&key);
                        reclaim.push((key, manager, None));
                        continue;
                    }
                    if let Some(idle) = manager.idle_reclaim_elapsed().await {
                        self.drop_instance(&key);
                        reclaim.push((key, manager, Some(idle)));
                    }
                }
            }
            if reclaim.is_empty() {
                let _launch = self.launch_lock.lock().await;
                if self.entries().is_empty() {
                    self.engine.shutdown().await;
                }
                continue;
            }
            for (key, manager, idle) in reclaim {
                match idle {
                    Some(idle) => {
                        log::info!(
                            "[LLM 浏览器] 开始 任务=空闲回收浏览器页面 会话={key} 空闲秒数={}",
                            idle.as_secs()
                        );
                        manager.shutdown().await;
                        self.notify_instance_closed(&key, InstanceClosedReason::Idle);
                    }
                    None => {
                        // 显式关闭或启动失败留下的空壳：只摘表，不向会话投递“空闲回收”提醒。
                        log::info!(
                            "[LLM 浏览器] 开始 任务=回收已退出的浏览器页面 会话={key}"
                        );
                        manager.shutdown().await;
                    }
                }
            }
            self.log_process_summary_async("空闲回收", None).await;
            let _launch = self.launch_lock.lock().await;
            if self.entries().is_empty() {
                self.engine.shutdown().await;
            }
        }
    }

    /// 拉起前按注入的并发上限回收最久未用的会话页面（只关页面，不关共享进程）。
    ///
    /// 候选只算存活页面；有订阅者或在录制的页面跳过——宁可本轮暂时超出上限，
    /// 也不关掉用户正在看 / 正在录的页面。可回收的数量不足时就不回收。
    async fn enforce_process_limit(&self, keep_key: &str) {
        let Some(limit) = self.process_limit.get().copied() else {
            return;
        };
        let mut live = Vec::new();
        for (key, manager) in self.entries() {
            if key == keep_key || !manager.is_running().await {
                continue;
            }
            let last_activity = manager.last_activity_at().await;
            live.push((key, manager, last_activity));
        }
        // 本次要拉起的新页面占一个名额：超出部分按最后活动时间从旧到新回收。
        let excess = (live.len() + 1).saturating_sub(limit);
        if excess == 0 {
            return;
        }
        live.sort_by(|left, right| left.2.cmp(&right.2));
        let mut closed = 0usize;
        for (key, manager, _last) in live {
            if closed >= excess {
                break;
            }
            if manager.has_subscribers().await || manager.is_recording().await {
                log::info!(
                    "[LLM 浏览器] 跳过 任务=并发上限回收 原因=有订阅或在录制 会话={key}"
                );
                continue;
            }
            log::info!(
                "[LLM 浏览器] 开始 任务=关闭会话页面 原因=超出页面上限 会话={key}"
            );
            self.drop_instance(&key);
            manager.shutdown().await;
            self.notify_instance_closed(&key, InstanceClosedReason::ProcessLimit);
            closed += 1;
        }
        if closed > 0 {
            self.log_process_summary_async("并发上限回收", None).await;
        } else {
            log::info!(
                "[LLM 浏览器] 跳过 任务=并发上限回收 原因=无可回收实例 上限={limit}"
            );
        }
    }

    /// 从会话登记表移除一条并清掉最近使用时间；页面关闭由调用方负责。
    fn drop_instance(&self, session_key: &str) {
        drop(self.take_instance_manager(session_key));
    }

    fn take_instance_manager(&self, session_key: &str) -> Option<Arc<BrowserManager>> {
        let manager = self
            .managers
            .lock()
            .ok()
            .and_then(|mut managers| managers.remove(session_key));
        if let Ok(mut last_used) = self.last_used.lock() {
            last_used.remove(session_key);
        }
        manager
    }

    fn notify_instance_closed(&self, session_key: &str, reason: InstanceClosedReason) {
        if let Some(hook) = self.on_instance_closed.get() {
            hook(InstanceClosedNotice {
                session_key: session_key.to_string(),
                reason,
            });
        }
    }

    /// 拉起/回收后打印一次页面压力：共享进程至多一个，页面数按实际存活判据统计。
    pub async fn log_process_summary_async(&self, action: &str, session_key: Option<&str>) {
        let managers = self.managers();
        let mut running = 0usize;
        for manager in &managers {
            if manager.is_running().await {
                running += 1;
            }
        }
        let engine_alive = self.engine.is_alive().await;
        log::info!(
            "[LLM 浏览器] 完成 任务=浏览器页面 动作={action} 会话={} 共享进程存活={engine_alive} 活跃页面数={running} 登记会话数={}",
            session_key.unwrap_or("-"),
            managers.len()
        );
    }

    fn touch(&self, session_key: &str) {
        if let Ok(mut last_used) = self.last_used.lock() {
            last_used.insert(session_key.to_string(), Instant::now());
        }
    }
}

fn validate_session_key(session_key: &str) -> Result<(), BrowserRegistryError> {
    let session_key = session_key.trim();
    let invalid = session_key.is_empty()
        || session_key == "."
        || session_key == ".."
        || session_key.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || Path::new(session_key).components().count() != 1;
    if invalid {
        return Err(BrowserRegistryError::InvalidSessionKey {
            key: session_key.to_string(),
        });
    }
    Ok(())
}

static REGISTRY: OnceLock<Arc<BrowserRegistry>> = OnceLock::new();

/// 进程级初始化；只登记 profile 根目录，不创建任何 Chromium 进程。
pub fn init(profile_root: PathBuf) -> Arc<BrowserRegistry> {
    REGISTRY
        .get_or_init(|| Arc::new(BrowserRegistry::new(profile_root)))
        .clone()
}

/// 取登记表；启动阶段尚未初始化时返回 `None`，调用方必须报错，不得回落。
pub fn registry() -> Option<Arc<BrowserRegistry>> {
    REGISTRY.get().cloned()
}

/// 退出钩子：登记表未初始化时为空操作。
pub async fn shutdown_all() {
    if let Some(registry) = registry() {
        registry.shutdown_all().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_state_event_keeps_owner_and_location_at_top_level() {
        let event = BrowserStateEvent {
            conversation_id: "conv-a".into(),
            snapshot: BrowserStateSnapshot::Running {
                version: 2,
                session_id: "launch-1".into(),
                epoch: 0,
                url: "https://example.com/".into(),
                title: "Example".into(),
                viewport: crate::StateViewport::of(crate::DeviceProfile::Desktop, Default::default()),
                dpr: 1.0,
                stream_active: false,
                thumbnail: None,
                full_thumbnail: None,
            },
        };
        let raw = serde_json::to_value(event).expect("状态事件应可序列化");
        assert_eq!(raw["conversationId"], "conv-a");
        assert_eq!(raw["sessionId"], "launch-1");
        assert_eq!(raw["status"], "running");
        assert_eq!(raw["url"], "https://example.com/");
        assert_eq!(raw["streamActive"], false);
    }

    #[test]
    fn session_keys_must_be_single_safe_path_segments() {
        for key in ["", " ", ".", "..", "../evil", "a/b", "a\\b", "C:", "a*b"] {
            assert!(
                validate_session_key(key).is_err(),
                "{key:?} 必须被拒绝，不能拼进 user-data-dir"
            );
        }
        for key in ["conv-1", "0b7d8f6e-1c2a", "cap_01"] {
            assert!(validate_session_key(key).is_ok(), "{key:?} 是合法实例键");
        }
    }
}
