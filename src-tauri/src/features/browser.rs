//! 内置浏览器（`llm-browser` crate）的 Tauri 命令薄壳：推流开关、导航、观察、交互、元素选取。
//!
//! 真正的浏览器逻辑全在 `llm-browser` 里；这里只做参数/错误映射与事件投递，
//! 不重新实现任何 CDP 调用。截图帧的受众在 `window-event-routing` 的
//! `EVENT_AUDIENCES` 里声明（`WindowAudience::Chat`），不走裸 emit。

use std::sync::Arc;

use uuid::Uuid;

use llm_browser::{
    BrowserError, BrowserManager, BrowserRegistry, BrowserStateSnapshot, ClickResult, ColorScheme,
    ConsoleEntry, DeviceProfile, CheckResult, DialogResult, DragResult, FillResult, GifResult,
    HoverElement, HoverResult, InspectResult, KeyResult, NavResult, NetworkEntry,
    NetworkResponseBody, PageSession, PickedElement, RecordingStarted, ScreenshotFrame,
    TypeSequentialResult, UploadResult, WaitResult, SnapshotNode, StreamViewport,
};

use crate::{
    conversation_downloads_dir_from_data_path, enqueue_reminder_message, now_iso,
    runtime_log_warn, AppState, ChatMessage, MessagePart, SYSTEM_PERSONA_ID,
};

/// 截图帧事件名。受众声明见 `window-event-routing`。
pub const LLM_BROWSER_SCREENSHOT_EVENT: &str = "llm-browser:screenshot";

/// 订阅建立后补回最新状态，不启动或续期浏览器。
pub(crate) async fn current_state_event(
    state: &AppState,
    conversation_id: &str,
) -> Option<llm_browser::BrowserStateEvent> {
    let key = crate::browser_instance_key_for_conversation(state, conversation_id)?;
    let manager = llm_browser::registry()?.get(&key)?;
    Some(llm_browser::BrowserStateEvent {
        conversation_id: conversation_id.to_owned(),
        snapshot: manager.snapshot().await,
    })
}

type StateChannel = tauri::ipc::Channel<llm_browser::BrowserStateEvent>;

#[derive(Clone)]
struct StateSubscription {
    conversation_id: String,
    instance_key: String,
    channel: StateChannel,
}

/// 桌面首页即使没有聊天文字流也要收图。窗口销毁和面板卸载都能释放订阅。
#[derive(Clone, Default)]
pub(crate) struct StateSubscriptions(
    Arc<std::sync::Mutex<std::collections::HashMap<(String, u32), StateSubscription>>>,
);

impl StateSubscriptions {
    pub(crate) fn remove_window(&self, label: &str) {
        if let Ok(mut views) = self.0.lock() {
            views.retain(|(window, _), _| window != label);
        }
    }

    fn subscribe(
        &self,
        label: &str,
        conversation_id: &str,
        instance_key: &str,
        channel: StateChannel,
    ) -> Result<(), BrowserCommandError> {
        let mut views = self.0.lock().map_err(|_| BrowserCommandError::Internal {
            reason: "浏览器状态订阅表不可用".into(),
        })?;
        views.insert(
            (label.into(), channel.id()),
            StateSubscription {
                conversation_id: conversation_id.into(),
                instance_key: instance_key.into(),
                channel,
            },
        );
        Ok(())
    }
}

#[tauri::command]
pub fn browser_unsubscribe_state(
    subscriptions: tauri::State<'_, StateSubscriptions>,
    window: tauri::Window,
    channel_id: u32,
) {
    if let Ok(mut views) = subscriptions.inner().0.lock() {
        views.remove(&(window.label().to_owned(), channel_id));
    }
}

/// 只持锁选出匹配的实例通道，图片序列化和发送在锁外执行。
///
/// 事件内部以会话页面键标识归属；队员共享队长页面时，通知在发给具体订阅者前
/// 改写成订阅者自己的会话 id，前端按当前打开的会话 id 过滤时才能收到。
/// Web / VS Code 侧栏不登记桌面通道，需按各自当前打开的会话解析实例键后定向投递。
pub(crate) fn notify_subscribers(
    state: &AppState,
    bindings: &StateSubscriptions,
    event: llm_browser::BrowserStateEvent,
) {
    let open_sidebar_ids = crate::ide_context_chat_client_conversations()
        .lock()
        .ok()
        .map(|conversations| {
            let mut ids = Vec::new();
            for conversation_id in conversations.values() {
                let id = conversation_id.trim();
                if !id.is_empty() && !ids.iter().any(|existing| existing == id) {
                    ids.push(id.to_string());
                }
            }
            ids
        })
        .unwrap_or_default();
    let sidebar_instances = open_sidebar_ids
        .into_iter()
        .filter_map(|conversation_id| {
            crate::browser_instance_key_for_conversation(state, &conversation_id)
                .map(|instance_key| (conversation_id, instance_key))
        })
        .collect::<Vec<_>>();
    notify_subscribers_with_sidebar_instances(bindings, event, sidebar_instances);
}

fn notify_subscribers_with_sidebar_instances(
    bindings: &StateSubscriptions,
    event: llm_browser::BrowserStateEvent,
    sidebar_instances: Vec<(String, String)>,
) {
    let (targets, mut web_conversation_ids) = bindings.0.lock().map(|views| {
        let mut targets = Vec::new();
        let mut web_ids = Vec::new();
        for subscription in views
            .values()
            .filter(|subscription| subscription.instance_key == event.conversation_id)
        {
            let mut scoped = event.clone();
            scoped.conversation_id = subscription.conversation_id.clone();
            targets.push((subscription.channel.clone(), scoped));
            if !web_ids.contains(&subscription.conversation_id) {
                web_ids.push(subscription.conversation_id.clone());
            }
        }
        (targets, web_ids)
    }).unwrap_or_else(|_| (Vec::new(), Vec::new()));
    for (conversation_id, instance_key) in sidebar_instances {
        if instance_key == event.conversation_id && !web_conversation_ids.contains(&conversation_id) {
            web_conversation_ids.push(conversation_id);
        }
    }
    if !web_conversation_ids.contains(&event.conversation_id) {
        web_conversation_ids.push(event.conversation_id.clone());
    }
    for (target, scoped) in targets {
        if let Err(err) = target.send(scoped) {
            runtime_log_warn(format!("[内置浏览器] 失败 任务=推送会话状态 原因={err:?}"));
        }
    }
    for conversation_id in web_conversation_ids {
        let mut scoped = event.clone();
        scoped.conversation_id = conversation_id.clone();
        crate::ide_chat_emit_notification_to_sidebar_conversation(
            &conversation_id, "browser.state", &scoped,
        );
    }
}

/// 命令层错误：按调用方动作分类，判据由字段携带，上层不解析文案。
#[derive(Debug, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BrowserCommandError {
    /// 一个候选浏览器都没找到；`searched` 直接展示给用户。
    NoBrowserFound { searched: Vec<String> },
    /// 候选都启动失败；`reasons` 逐条保留现场。
    LaunchFailed { reasons: Vec<String> },
    /// 当前平台没有独立 Chromium 拉起路径。
    UnsupportedPlatform,
    /// 连接已关闭；可重试，重新 start 会拉起新进程。
    Closed,
    /// 没有存活实例；前端应停在空态等待模型侧启动，不要当错误弹窗。
    NotRunning,
    /// 命令缺少会话 id：无法确定实例，绝不回落到任何默认实例。
    InvalidConversationId,
    /// 打开的地址不是可导航的 http(s) 地址；`url` 原样回显便于定位。
    InvalidUrl { url: String },
    /// 单条命令等待超时。
    Timeout { operation: String },
    /// 浏览器返回协议错误。
    Cdp { method: String, message: String },
    /// 设备档没生效：尺寸与目标档不符。不是协议错误，也不是内部缺陷——换档重试或告知用户。
    ViewportNotApplied {
        device: String,
        expected: String,
        actual: String,
    },
    /// 导航未发出：判据基线取不到，页面保持原样。可重试，直接重试导航即可。
    NavigationNotStarted { reason: String },
    /// 进程内缺陷或未初始化；调用方不应重试。
    Internal { reason: String },
}

impl From<BrowserError> for BrowserCommandError {
    fn from(err: BrowserError) -> Self {
        match err {
            BrowserError::NoBrowserFound { searched } => Self::NoBrowserFound {
                searched: searched
                    .into_iter()
                    .map(|path| path.display().to_string())
                    .collect(),
            },
            BrowserError::AllCandidatesFailed { reasons } => Self::LaunchFailed { reasons },
            BrowserError::UnsupportedPlatform => Self::UnsupportedPlatform,
            BrowserError::Closed => Self::Closed,
            BrowserError::NotRunning => Self::NotRunning,
            BrowserError::Timeout { operation } => Self::Timeout { operation },
            BrowserError::Cdp { method, message } => Self::Cdp { method, message },
            BrowserError::Launch { path, reason } => Self::LaunchFailed {
                reasons: vec![format!("{}：{reason}", path.display())],
            },
            BrowserError::Pipe { reason } => Self::Internal {
                reason: format!("浏览器管道异常：{reason}"),
            },
            BrowserError::Profile { reason } => Self::Internal {
                reason: format!("浏览器配置目录准备失败：{reason}"),
            },
            BrowserError::Viewport {
                device,
                expected,
                actual,
            } => Self::ViewportNotApplied {
                device,
                expected,
                actual,
            },
            BrowserError::NavigationNotStarted { reason } => Self::NavigationNotStarted { reason },
        }
    }
}

fn browser_registry() -> Result<Arc<BrowserRegistry>, BrowserCommandError> {
    llm_browser::registry().ok_or(BrowserCommandError::Internal {
        reason: "内置浏览器登记表尚未初始化（启动阶段未登记 profile 根目录）".to_string(),
    })
}

/// 会话 → 实例键：空会话 id 是调用错误；该会话不授浏览器工具时返回 `NotRunning`。
/// 只吃 `&AppState`：Web 侧的 JSON-RPC 没有 `tauri::State` 可借，两条入口共用这一份解析。
fn conversation_instance_key_of(
    state: &AppState,
    conversation_id: &str,
) -> Result<String, BrowserCommandError> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err(BrowserCommandError::InvalidConversationId);
    }
    crate::browser_instance_key_for_conversation(state, conversation_id)
        .ok_or(BrowserCommandError::NotRunning)
}

/// 命令层唯一的取实例入口：按会话解析队长实例键，只读查表，**绝不拉起**。
fn manager_for_conversation(
    state: &tauri::State<'_, AppState>,
    conversation_id: &str,
) -> Result<Arc<BrowserManager>, BrowserCommandError> {
    manager_of_conversation(state.inner(), conversation_id)
}

fn manager_of_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Result<Arc<BrowserManager>, BrowserCommandError> {
    let key = conversation_instance_key_of(state, conversation_id)?;
    browser_registry()?
        .get(&key)
        .ok_or(BrowserCommandError::NotRunning)
}

/// 前端侧只取存活实例：**绝不拉起**。为空时前端应停在空态，等模型侧启动。
async fn running_page(manager: &BrowserManager) -> Result<Arc<PageSession>, BrowserCommandError> {
    manager
        .try_get_running()
        .await
        .ok_or(BrowserCommandError::NotRunning)
}

/// 用户主动操作面板时取页面：顺带重置空闲回收计时。
async fn running_page_active(
    manager: &BrowserManager,
) -> Result<Arc<PageSession>, BrowserCommandError> {
    manager.touch_activity().await;
    running_page(manager).await
}

/// 面板按钮打开的地址只允许 http(s)：拒绝 javascript:/file: 这类非网页协议。
fn normalize_open_url(url: &str) -> Result<String, BrowserCommandError> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| BrowserCommandError::InvalidUrl {
        url: trimmed.to_string(),
    })?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(BrowserCommandError::InvalidUrl {
            url: trimmed.to_string(),
        });
    }
    Ok(trimmed.to_string())
}

/// 导航成功后记下地址，供状态快照回填（事件本身不因导航高频广播）。
async fn navigate_and_remember(
    manager: &BrowserManager,
    navigate: impl std::future::Future<Output = Result<NavResult, BrowserError>>,
) -> Result<NavResult, BrowserCommandError> {
    let nav = navigate.await?;
    manager
        .remember_location(nav.url.clone(), nav.title.clone())
        .await;
    Ok(nav)
}

/// 起截图推流：**订阅语义**，设备档由后端权威状态决定，前端不再自持。
///
/// 同一窗口重复调用只是续订；窗口关闭/面板卸载/心跳超时任一发生即退订，
/// 最后一个订阅者离开时推流立即停止，但浏览器进程与页面状态原样保留。
/// 只取已存在的实例，没有就返回 `notRunning`（前端留在空态，禁止靠这里开机）。
#[tauri::command]
pub async fn browser_stream_start(
    app: tauri::AppHandle,
    window: tauri::Window,
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<StreamViewport, BrowserCommandError> {
    subscribe_stream(state.inner(), &conversation_id, window.label(), move |frame| {
        window_event_routing::emit_to_audience(&app, LLM_BROWSER_SCREENSHOT_EVENT, frame);
    })
    .await
}

/// 订阅推流的唯一实现：订阅者身份由调用方给——桌面窗口是自己的窗口标签，
/// Web 客户端是它那条侧边栏虚拟标签；帧的去向同样交给调用方。
pub(crate) async fn subscribe_stream(
    state: &AppState,
    conversation_id: &str,
    subscriber_id: &str,
    on_frame: impl Fn(ScreenshotFrame) + Send + Sync + 'static,
) -> Result<StreamViewport, BrowserCommandError> {
    let manager = manager_of_conversation(state, conversation_id)?;
    Ok(manager.subscribe(subscriber_id, on_frame).await?)
}

/// 换设备档（手机 / 平板 / 电脑）。同档直接返回当前值，什么都不做。
#[tauri::command]
pub async fn browser_stream_set_device(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    device: DeviceProfile,
) -> Result<StreamViewport, BrowserCommandError> {
    stream_set_device(state.inner(), &conversation_id, device).await
}

/// 换档的共用实现：Web 侧没有 `tauri::State`，只能走这个入口。
pub(crate) async fn stream_set_device(
    state: &AppState,
    conversation_id: &str,
    device: DeviceProfile,
) -> Result<StreamViewport, BrowserCommandError> {
    let manager = manager_of_conversation(state, conversation_id)?;
    manager.touch_activity().await;
    Ok(manager.set_device(device).await?)
}

/// 退订截图推流。不是订阅者时是空操作；最后一个订阅者离开才真正停流。
/// 实例已被回收时同样按空操作处理：订阅随实例一起消失。
#[tauri::command]
pub async fn browser_stream_stop(
    window: tauri::Window,
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<(), BrowserCommandError> {
    stop_stream(state.inner(), &conversation_id, window.label()).await
}

/// 退订的共用实现；`subscriber_id` 与 [`subscribe_stream`] 传入的必须是同一身份。
pub(crate) async fn stop_stream(
    state: &AppState,
    conversation_id: &str,
    subscriber_id: &str,
) -> Result<(), BrowserCommandError> {
    let key = conversation_instance_key_of(state, conversation_id)?;
    if let Some(manager) = browser_registry()?.get(&key) {
        manager.unsubscribe(subscriber_id).await;
    }
    Ok(())
}

/// 推流心跳类型：`alive` 只续订阅；`activity` 同时重置空闲回收计时。
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserHeartbeatKind {
    Alive,
    Activity,
}

/// 心跳结果：`active=false` 表示该窗口已不在订阅集合，前端应重新订阅。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHeartbeatResult {
    pub active: bool,
}

/// 推流心跳：前端约每 30 秒续一次；用户点击/标注走 `activity`。
#[tauri::command]
pub async fn browser_stream_heartbeat(
    window: tauri::Window,
    kind: BrowserHeartbeatKind,
) -> Result<BrowserHeartbeatResult, BrowserCommandError> {
    Ok(heartbeat_stream(window.label(), kind).await)
}

/// 心跳的共用实现：`subscriber_id` 必须与订阅时用的一致。
pub(crate) async fn heartbeat_stream(
    subscriber_id: &str,
    kind: BrowserHeartbeatKind,
) -> BrowserHeartbeatResult {
    let Some(registry) = llm_browser::registry() else {
        return BrowserHeartbeatResult { active: false };
    };
    let mut subscribed: Option<Arc<BrowserManager>> = None;
    for manager in registry.managers() {
        // 必须续到所有登记了该订阅者的实例：可能有过期条目还没被维护清理。
        if manager.touch_subscriber(subscriber_id).await && subscribed.is_none() {
            subscribed = Some(manager);
        }
    }
    if matches!(kind, BrowserHeartbeatKind::Activity) {
        if let Some(manager) = subscribed.as_ref() {
            manager.touch_activity().await;
        }
    }
    BrowserHeartbeatResult {
        active: subscribed.is_some(),
    }
}

/// Web / VS Code 侧栏没有推流订阅，活动心跳必须落到当前打开会话自己的页面上，
/// 不能按“最近使用实例”跨会话兜底。
pub(crate) async fn heartbeat_stream_for_conversation(
    state: &AppState,
    conversation_id: &str,
    kind: BrowserHeartbeatKind,
) -> BrowserHeartbeatResult {
    if !matches!(kind, BrowserHeartbeatKind::Activity) {
        return BrowserHeartbeatResult { active: false };
    }
    let Some(key) = crate::browser_instance_key_for_conversation(state, conversation_id) else {
        return BrowserHeartbeatResult { active: false };
    };
    let Some(registry) = llm_browser::registry() else {
        return BrowserHeartbeatResult { active: false };
    };
    let Some(manager) = registry.get(&key) else {
        return BrowserHeartbeatResult { active: false };
    };
    manager.touch_activity().await;
    BrowserHeartbeatResult { active: false }
}

/// 实例被回收（空闲／超出页面数量上限）时，向它所属的会话投递一条系统提醒：
/// 只留痕、不激活会话、不打断正在跑的轮次。
pub fn deliver_instance_closed_notice(
    state: &AppState,
    notice: &llm_browser::InstanceClosedNotice,
) {
    let reason = match notice.reason {
        llm_browser::InstanceClosedReason::Idle => "空闲回收",
        llm_browser::InstanceClosedReason::ProcessLimit => "超出页面上限",
    };
    let message = ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now_iso(),
        speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
        parts: vec![MessagePart::Text {
            text: format!(
                "内置浏览器页面已关闭（原因：{reason}）。已打开的页面与标签已释放；登录态仍保存在共享浏览器目录里，再调用任一 browser_* 工具会自动重新打开。"
            ),
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(serde_json::json!({"messageKind": "browser_instance_notice"})),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    };
    if let Err(err) = enqueue_reminder_message(state, &notice.session_key, message) {
        runtime_log_warn(format!(
            "[LLM 浏览器] 跳过 任务=关闭通知投递 会话={} 原因={err}",
            notice.session_key
        ));
    }
}

/// 只读查询生命周期快照：**绝不拉起**，也不升级版本。
///
/// 前端固定流程：先监听 `browser.state`，再调一次本命令，之后只跟事件；
/// 任何快照或事件 `version <= 本地版本` 一律丢弃。
#[tauri::command]
pub async fn browser_get_state(
    state: tauri::State<'_, AppState>,
    subscriptions: tauri::State<'_, StateSubscriptions>,
    window: tauri::Window,
    on_state: StateChannel,
    conversation_id: String,
) -> Result<BrowserStateSnapshot, BrowserCommandError> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err(BrowserCommandError::InvalidConversationId);
    }
    let Some(key) =
        crate::browser_instance_key_for_conversation(state.inner(), conversation_id)
    else {
        // 该会话不授浏览器工具：前端显示空态，而不是收到一条错误。
        return Ok(BrowserStateSnapshot::Stopped { version: 0 });
    };
    // 先注册再取快照，实例尚未启动时也不能漏掉第一次导航。
    subscriptions.subscribe(window.label(), conversation_id, &key, on_state)?;
    let Some(manager) = browser_registry()?.get(&key) else {
        // 这个会话还没有实例：前端应显示空态，而不是收到一条错误。
        return Ok(BrowserStateSnapshot::Stopped { version: 0 });
    };
    Ok(manager.snapshot().await)
}

/// Web 面板只操作调用方已订阅的会话。静态预览在交互后需要新图。
pub(crate) async fn panel_request(
    app: &tauri::AppHandle,
    id: &str,
    method: &str,
    params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let state = tauri::Manager::state::<AppState>(app);
    let coordinate = |name: &str| params[name].as_f64().filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or_else(|| format!("坐标 {name} 无效"));
    let result = match method {
        "browser_pick_element" => browser_pick_element(state, id.into(), coordinate("x")?, coordinate("y")?).await.map(|v| serde_json::json!(v)),
        "browser_hover_element" => browser_hover_element(state, id.into(), coordinate("x")?, coordinate("y")?).await.map(|v| serde_json::json!(v)),
        "browser_click_point" => browser_click_point(state, id.into(), coordinate("x")?, coordinate("y")?).await.map(|()| serde_json::Value::Null),
        "browser_open_url" => {
            let url = params.get("url").and_then(|v| v.as_str()).unwrap_or("");
            browser_open_url(state, id.into(), url.into()).await.map(|v| serde_json::json!(v))
        }
        "browser_navigate_back" => browser_navigate_back(state, id.into()).await.map(|v| serde_json::json!(v)),
        "browser_navigate_forward" => browser_navigate_forward(state, id.into()).await.map(|v| serde_json::json!(v)),
        "browser_reload" => browser_reload(state, id.into()).await.map(|v| serde_json::json!(v)),
        _ => return Err("未知浏览器操作".into()),
    }.map_err(|err| serde_json::json!(err).to_string())?;
    if !matches!(method, "browser_pick_element" | "browser_hover_element") {
        if let Ok(manager) = manager_of_conversation(tauri::Manager::state::<AppState>(app).inner(), id) {
            if let Some(page) = manager.try_get_running().await {
                manager.spawn_thumbnail_refresh(&page).await;
            }
        }
    }
    Ok(result)
}

/// 用户点击面板按钮打开当前会话服务：页面未运行时才由这次明确点击拉起，
/// 面板打开或状态订阅本身仍然绝不拉起浏览器。
#[tauri::command]
pub async fn browser_open_url(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    url: String,
) -> Result<NavResult, BrowserCommandError> {
    let target = normalize_open_url(&url)?;
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err(BrowserCommandError::InvalidConversationId);
    }
    let key = crate::browser_instance_key_for_conversation(state.inner(), conversation_id)
        .ok_or(BrowserCommandError::NotRunning)?;
    let registry = browser_registry()?;
    let (manager, page) = registry
        .ensure_running_session(&key)
        .await
        .map_err(|err| match err {
            llm_browser::EnsureRunningError::Browser(err) => BrowserCommandError::from(err),
            llm_browser::EnsureRunningError::Registry(err) => BrowserCommandError::Internal {
                reason: format!("浏览器实例键不可用：{err}"),
            },
        })?;
    manager.touch_activity().await;
    navigate_and_remember(&manager, page.navigate_to(&target)).await
}

/// 后退一页；没有上一页时返回结构化错误。
#[tauri::command]
pub async fn browser_navigate_back(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<NavResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    navigate_and_remember(&manager, page.navigate_back()).await
}

/// 前进一页；没有下一页时返回结构化错误。
#[tauri::command]
pub async fn browser_navigate_forward(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<NavResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    navigate_and_remember(&manager, page.navigate_forward()).await
}

/// 重新加载当前页面，返回当前 URL 与标题。
#[tauri::command]
pub async fn browser_reload(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<NavResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    navigate_and_remember(&manager, page.reload()).await
}

/// 按帧坐标取元素；点在空白处返回 `null`。入参/返回矩形都是帧坐标，布局换算在 crate 内做。
#[tauri::command]
pub async fn browser_pick_element(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    x: f64,
    y: f64,
) -> Result<Option<PickedElement>, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.pick_element(x, y).await?)
}

/// 按帧坐标取悬停预览（高亮矩形 + 元素名标签）；点在空白处返回 `null`。
///
/// 面板捕获模式约 80ms 一次的轻量路径：与 `browser_pick_element` 同一套
/// backendNodeId 命中链，但不取 outerHTML，也不读 snapshot / a11y。
/// 入参与返回矩形都是帧坐标，布局换算在 crate 内做。
#[tauri::command]
pub async fn browser_hover_element(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    x: f64,
    y: f64,
) -> Result<Option<HoverElement>, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.hover_element(x, y).await?)
}

/// 按帧坐标点一下页面（面板「触摸点击」模式用）。不是模型工具面的一部分：
/// 它只服务面板自己的交互，不入 `browser-tools` 的工具定义。
/// 入参与 `browser_pick_element` 同口径（帧像素），差别是这里走真实鼠标事件，页面会正常响应。
#[tauri::command]
pub async fn browser_click_point(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    x: f64,
    y: f64,
) -> Result<(), BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    manager.click_panel(&page, x, y).await?;
    Ok(())
}

/// 页面档位 + 明暗合一入口：`device` 定尺寸，`colorScheme`（"light"/"dark"）定明暗。
/// 与 `browser_stream_set_device` 的分工：那条只管推流换档、偏好保持不变；
/// 这条是前端「改明暗」走的路，回包仍是同一份 viewport（含 colorScheme）。
#[tauri::command]
pub async fn browser_set_device(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    device: DeviceProfile,
    color_scheme: Option<ColorScheme>,
) -> Result<StreamViewport, BrowserCommandError> {
    stream_device_with_scheme(state.inner(), &conversation_id, device, color_scheme).await
}

/// 换档并同时下发明暗偏好；Web 侧没有 `tauri::State`，只能走这个入口。
pub(crate) async fn stream_device_with_scheme(
    state: &AppState,
    conversation_id: &str,
    device: DeviceProfile,
    color_scheme: Option<ColorScheme>,
) -> Result<StreamViewport, BrowserCommandError> {
    let manager = manager_of_conversation(state, conversation_id)?;
    manager.touch_activity().await;
    Ok(manager.set_device_with_scheme(device, color_scheme).await?)
}

/// 合并版点击：selector 与 uid 二选一（未选的传 null），`doubleClick` 缺省 false。
/// 返回帧坐标落点、目标自述与遮挡情况；落点会随下一帧截图回显成光标。
#[tauri::command]
pub async fn browser_click(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
    double_click: Option<bool>,
) -> Result<ClickResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page
        .click_target(selector.as_deref(), uid.as_deref(), double_click.unwrap_or(false))
        .await?)
}

/// 填写（selector/uid 二选一）：input/textarea 走键盘路径，select 走设值+事件。
/// 回包的 `value` 是填完回读到的实际值。
#[tauri::command]
pub async fn browser_fill(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
    value: String,
) -> Result<FillResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.fill_target(selector.as_deref(), uid.as_deref(), &value).await?)
}

/// 按一次键：`key` 支持单键（`Enter`、`a`）与组合（`Control+a`、`Shift+Tab`）；
/// selector/uid 二选一给定目标时先聚焦目标，两边都不给时发给当前焦点。
#[tauri::command]
pub async fn browser_press_key(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    key: String,
    selector: Option<String>,
    uid: Option<String>,
) -> Result<KeyResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.press_key(&key, selector.as_deref(), uid.as_deref()).await?)
}

/// 逐字符输入（每字符触发 keydown/input 事件序列，与真实打字一致），与 `browser_fill`
/// 的整段赋值分工；`delayMs` 是字符间隔（缺省 0，上限 1000）。
#[tauri::command]
pub async fn browser_press_sequentially(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    text: String,
    selector: Option<String>,
    uid: Option<String>,
    delay_ms: Option<u64>,
) -> Result<TypeSequentialResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page
        .press_sequentially(&text, selector.as_deref(), uid.as_deref(), delay_ms)
        .await?)
}

/// 等待：`condition` 四选一（`text_present`/`text_absent`/`url_contains`/`timeout` 纯等待），
/// `timeoutMs` 缺省 10000、上限 30000；超时回 Timeout 结构化错误并写明条件与目标。
#[tauri::command]
pub async fn browser_wait_for(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    condition: String,
    text: Option<String>,
    url_contains: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<WaitResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page
        .wait_for(&condition, text.as_deref(), url_contains.as_deref(), timeout_ms)
        .await?)
}

/// 悬停到目标中心（selector/uid 二选一），触发 mouseover 与 hover 样式。
#[tauri::command]
pub async fn browser_hover(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
) -> Result<HoverResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.hover_target(selector.as_deref(), uid.as_deref()).await?)
}

/// 勾选（幂等）：已勾选时不重复点击，回 `already: true` 与实际状态。
#[tauri::command]
pub async fn browser_check(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
) -> Result<CheckResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.check_target(selector.as_deref(), uid.as_deref(), true).await?)
}

/// 取消勾选（幂等）；单选钮调用回结构化错误（单选无法取消，请选同组其他钮）。
#[tauri::command]
pub async fn browser_uncheck(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
) -> Result<CheckResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.check_target(selector.as_deref(), uid.as_deref(), false).await?)
}

/// 拖拽：起点按下 → `steps` 次移动（缺省 10，1–50）→ 终点释放。
/// 起点与终点各自 selector/uid 二选一。
#[tauri::command]
pub async fn browser_drag(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    from_selector: Option<String>,
    from_uid: Option<String>,
    to_selector: Option<String>,
    to_uid: Option<String>,
    steps: Option<u32>,
) -> Result<DragResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page
        .drag_targets(
            from_selector.as_deref(),
            from_uid.as_deref(),
            to_selector.as_deref(),
            to_uid.as_deref(),
            steps,
        )
        .await?)
}

/// a11y 结构快照：只回压缩后的节点数组（uid/role/name/value + checked/hover 状态）。
/// 给模型读的缩进文本由工具层从同一份节点生成，不在这里多回一份。
#[tauri::command]
pub async fn browser_snapshot(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<Vec<SnapshotNode>, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.snapshot().await?.nodes)
}

/// 检视元素（selector 与 uid 二选一，未给的传 null）。坐标已归一到帧坐标。
#[tauri::command]
pub async fn browser_inspect(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
) -> Result<InspectResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.inspect(selector.as_deref(), uid.as_deref()).await?)
}

/// 单帧截图（与推流共用抓帧口径）。`device` 是页面当前设备档，前端按它对账尺寸。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserScreenshot {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub device: DeviceProfile,
}

#[tauri::command]
pub async fn browser_screenshot(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<BrowserScreenshot, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    let shot = page.screenshot().await?;
    Ok(BrowserScreenshot {
        data_url: shot.data_url,
        width: shot.width,
        height: shot.height,
        device: page.device_profile(),
    })
}

/// 控制台缓冲（环形 500 条）。`level` 空串或 `"all"` 表示全部，`"error"`/`"warn"` 过滤；
/// `lines` 取最后 N 条（缺省 200）。
#[tauri::command]
pub async fn browser_console_logs(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    level: Option<String>,
    lines: Option<usize>,
) -> Result<Vec<ConsoleEntry>, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.console_logs(level.as_deref(), lines))
}

/// 网络缓冲。`filter` 空串或 `"all"` 表示全部，`"failed"` 只留 4xx/5xx 与网络失败。
#[tauri::command]
pub async fn browser_network(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    filter: Option<String>,
) -> Result<Vec<NetworkEntry>, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.network_entries(filter.as_deref()))
}

/// 按 requestId 取响应体（上限截断并标注，超限给 `truncated`）。
#[tauri::command]
pub async fn browser_network_response(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    request_id: String,
) -> Result<NetworkResponseBody, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.network_response_body(&request_id).await?)
}

/// 页面内求值并回原始返回值。只用于调试与读取状态；对 DOM 的改动刷新即失，
/// 不许拿它实现功能或代替正式交互命令。
#[tauri::command]
pub async fn browser_eval(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    expression: String,
) -> Result<serde_json::Value, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page(&manager).await?;
    Ok(page.eval(&expression).await?)
}

/// 处理当前挂起的 JS 对话框（alert/confirm/prompt）。没有挂起弹框时回结构化错误；
/// 弹框挂起超过 10 秒未处理会被自动 dismiss 并记 warn，不会一直霸着页面。
#[tauri::command]
pub async fn browser_handle_dialog(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    accept: bool,
    prompt_text: Option<String>,
) -> Result<DialogResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.handle_dialog(accept, prompt_text.as_deref()).await?)
}

/// 上传文件（绝对路径、必须存在且是文件；selector/uid 二选一指定目标 file input）。
#[tauri::command]
pub async fn browser_file_upload(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    selector: Option<String>,
    uid: Option<String>,
    paths: Vec<String>,
) -> Result<UploadResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    let page = running_page_active(&manager).await?;
    Ok(page.file_upload(selector.as_deref(), uid.as_deref(), &paths).await?)
}

/// 开始 GIF 录制（后端默认参数：10fps、最长 15 秒，帧率与上限不在前端另立一份）。
/// 回执给 `id` / `maxDurationMs` / `fps`；到点由后端自动收割落盘，面板倒计时按
/// `maxDurationMs` 显示即可。
///
/// 落盘目录与模型侧（`browser_gif_start`）同一条：会话附件目录下的 `browser-recordings/`，
/// 会话删除或压缩时跟着清掉。禁止落 `app_data_dir()`——那是 Tauri 宿主目录，不属于 PAI 数据根。
#[tauri::command]
pub async fn browser_recording_start(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<RecordingStarted, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    manager.touch_activity().await;
    let output_dir = conversation_downloads_dir_from_data_path(&state.data_path, &conversation_id)
        .map(|dir| dir.join("browser-recordings"))
        .map_err(|err| BrowserCommandError::Internal {
            reason: format!("会话附件目录不可用：{err}"),
        })?;
    Ok(manager.start_recording(output_dir).await?)
}

/// 停止录制并编码落盘（会话附件目录下 `browser-recordings/`，文件名带时间戳不覆盖）。
/// 回包字段对前端录制状态机：path/bytes/frames/durationMs/truncated。
/// 若录制已到时长上限、后端自动收割完成，本命令直接取走那份产物（只能取一次）。
#[tauri::command]
pub async fn browser_recording_stop(
    state: tauri::State<'_, AppState>,
    conversation_id: String,
) -> Result<GifResult, BrowserCommandError> {
    let manager = manager_for_conversation(&state, &conversation_id)?;
    manager.touch_activity().await;
    Ok(manager.stop_recording().await?)
}

#[cfg(test)]
mod subscription_tests {
    use super::*;
    use tauri::ipc::Channel;

    #[test]
    fn open_url_accepts_only_http_and_https() {
        assert_eq!(
            normalize_open_url("  http://127.0.0.1:5173/app  ").expect("http 地址应放行"),
            "http://127.0.0.1:5173/app"
        );
        assert_eq!(
            normalize_open_url("https://example.com").expect("https 地址应放行"),
            "https://example.com"
        );
        for bad in ["", "   ", "javascript:alert(1)", "file:///C:/a.html", "/relative", "http://"] {
            assert!(
                matches!(normalize_open_url(bad), Err(BrowserCommandError::InvalidUrl { .. })),
                "非 http(s) 地址应被拒绝：{bad}"
            );
        }
    }

    #[test]
    fn browser_state_only_reaches_bound_views_and_clients() {
        let bindings = StateSubscriptions::default();
        let clients = crate::ide_context_chat_clients();
        let subscriptions = crate::ide_context_chat_client_conversations();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut remote = Vec::new();
        for (label, id) in [("tile-1", "tile-a"), ("tile-2", "tile-a"), ("tile-3", "tile-b")] {
            let sent = tx.clone();
            let channel = Channel::new(move |_| {
                sent.send(label).expect("记录接收端");
                Ok(())
            });
            bindings.subscribe(label, id, id, channel).expect("登记状态通道");
            let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
            clients.lock().expect("客户端表").insert(label.into(), sender);
            subscriptions.lock().expect("订阅表").insert(label.into(), id.into());
            remote.push((label, receiver));
        }
        let event = llm_browser::BrowserStateEvent {
            conversation_id: "tile-a".into(),
            snapshot: BrowserStateSnapshot::Stopped { version: 7 },
        };
        notify_subscribers_with_sidebar_instances(&bindings, event.clone(), Vec::new());
        for (label, _) in &remote {
            bindings.remove_window(label);
            subscriptions.lock().expect("订阅表").remove(*label);
        }
        notify_subscribers_with_sidebar_instances(&bindings, event, Vec::new());
        let mut received: Vec<_> = rx.try_iter().collect();
        received.sort_unstable();
        assert_eq!(received, ["tile-1", "tile-2"]);
        for (label, mut receiver) in remote {
            clients.lock().expect("客户端表").remove(label);
            if label != "tile-3" {
                let message = receiver.try_recv().expect("同会话应收到状态");
                assert_eq!(message["method"], "browser.state");
                assert_eq!(message["params"]["conversationId"], "tile-a");
            }
            assert!(receiver.try_recv().is_err(), "其他会话或退订后不得收到状态");
        }

        // 队友订阅的是队长的浏览器页面：状态事件仍要按订阅者自己的会话 id 投递。
        let (shared_tx, shared_rx) = std::sync::mpsc::channel();
        let mut shared_remote = Vec::new();
        for (label, id) in [("shared-1", "conv-leader"), ("shared-2", "conv-member")] {
            let sent = shared_tx.clone();
            let channel = Channel::new(move |_| {
                sent.send(label).expect("记录接收端");
                Ok(())
            });
            bindings
                .subscribe(label, id, "conv-leader", channel)
                .expect("登记共享页面状态通道");
            let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
            clients.lock().expect("客户端表").insert(label.into(), sender);
            subscriptions.lock().expect("订阅表").insert(label.into(), id.into());
            shared_remote.push((label, id, receiver));
        }
        let shared_event = llm_browser::BrowserStateEvent {
            conversation_id: "conv-leader".into(),
            snapshot: BrowserStateSnapshot::Stopped { version: 8 },
        };
        // Web 侧栏不登记桌面状态通道，只按当前打开会话解析出的实例键接收状态。
        let (web_sender, mut web_receiver) = tokio::sync::mpsc::unbounded_channel();
        clients.lock().expect("客户端表").insert("web-member".into(), web_sender);
        subscriptions
            .lock()
            .expect("订阅表")
            .insert("web-member".into(), "conv-member".into());
        notify_subscribers_with_sidebar_instances(
            &bindings,
            shared_event,
            vec![("conv-member".into(), "conv-leader".into())],
        );
        let mut received: Vec<_> = shared_rx.try_iter().collect();
        received.sort_unstable();
        assert_eq!(received, ["shared-1", "shared-2"]);
        bindings.remove_window("shared-1");
        bindings.remove_window("shared-2");
        for (label, id, mut receiver) in shared_remote {
            let message = receiver.try_recv().expect("队长页面状态应推到队长与队员会话");
            assert_eq!(message["method"], "browser.state");
            assert_eq!(message["params"]["conversationId"], id);
            clients.lock().expect("客户端表").remove(label);
            subscriptions.lock().expect("订阅表").remove(label);
        }
        let web_message = web_receiver
            .try_recv()
            .expect("Web 队员会话应收到队长页面状态");
        assert_eq!(web_message["method"], "browser.state");
        assert_eq!(web_message["params"]["conversationId"], "conv-member");
        assert!(web_receiver.try_recv().is_err(), "只应发送一次");
        clients.lock().expect("客户端表").remove("web-member");
        subscriptions.lock().expect("订阅表").remove("web-member");
    }
}
