//! 观察面：a11y 结构快照、元素检视、单帧截图、控制台与网络缓冲、求值。
//!
//! - snapshot 的树压缩在这里收口：模型读压过的节点列表/缩进文本，不读整棵原树。
//! - 控制台与网络靠 `PageSession::open` 时挂上的后台事件任务灌缓冲，这层只读缓冲，
//!   两个入口同源，不各订阅一遍事件。
//! - eval 只用于调试与读取页面状态；它返回的是求值时的一瞬值，页面不会因为它
//!   长出新功能——在页面 DOM 上做改动刷新即失，不许拿它实现功能，那是页面的事。
//!   (这句口径原样供工具注册层写进 eval 的工具描述。)

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;

use crate::error::BrowserError;
use crate::page::{truncate_chars, uid_for_backend, PageSession};
use crate::transport::{CdpConnection, CdpEvent};

/// 控制台环形缓冲上限（条）。超了挤掉最旧的，排查时最老的本来也看不见。
pub const CONSOLE_RING_CAP: usize = 500;
/// 网络条目缓冲上限（条），与控制台同量级。
pub const NETWORK_RING_CAP: usize = 500;
/// snapshot 返回节点上限（个）。超了截断并明说，不整棵树倒给模型。
pub const SNAPSHOT_NODE_CAP: usize = 1000;
/// 单条网络响应体的字符上限（按字符截，非字节）。
pub const RESPONSE_BODY_MAX_CHARS: usize = 20_000;
/// JS 弹框挂起多久自动 dismiss：没人处理就一直霸着无头页，后面的命令全卡死。
pub const DIALOG_AUTO_DISMISS_TIMEOUT: Duration = Duration::from_secs(10);
/// inspect 默认返回的样式键；只要这组，其余计算样式不回传。
pub const INSPECT_DEFAULT_STYLES: [&str; 8] = [
    "color",
    "background-color",
    "font-size",
    "padding",
    "margin",
    "width",
    "height",
    "display",
];
/// 可寻址/可交互的 AX 角色；命中其一就一定进快照。
const INTERACTIVE_ROLES: [&str; 24] = [
    "button",
    "link",
    "textbox",
    "searchbox",
    "checkbox",
    "radio",
    "switch",
    "combobox",
    "listbox",
    "option",
    "slider",
    "spinbutton",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "treeitem",
    "image",
    "application",
    "toolbar",
    "menu",
    "menubar",
    "gridcell",
    "row",
];

/// 一条控制台条目。`ts` 是 CDP 原始时间戳（number），前端负责格式化。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleEntry {
    pub level: String,
    pub text: String,
    pub ts: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// 一条网络请求。字段口径对前端网络抽屉：`type` 是资源类型（CDP 的 `type` 字段）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkEntry {
    pub request_id: String,
    pub method: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_text: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub entry_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// 网络层失败（请求没拿到 HTTP 响应，如断网、被取消）。
    pub network_failed: bool,
    /// HTTP 层失败（拿到了响应但状态码 ≥ 400）。
    pub http_failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_text: Option<String>,
}

impl NetworkEntry {
    fn blank(request_id: &str) -> Self {
        Self {
            request_id: request_id.to_string(),
            method: String::new(),
            url: String::new(),
            status: None,
            status_text: None,
            entry_type: None,
            mime_type: None,
            network_failed: false,
            http_failed: false,
            error_text: None,
        }
    }
}

/// 是否算失败：网络层失败与 HTTP 4xx/5xx 取或，两个字段互不顶替。
pub fn network_failed(entry: &NetworkEntry) -> bool {
    entry.network_failed || entry.http_failed
}

/// snapshot 里的一个节点。`uid` 是后续寻址句柄；`ax-` 前头的没有后端节点号、
/// 只能展示不能点，点它会得到明确的解析错误。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotNode {
    pub uid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// `checked` 属性：true/false；三态（mixed）时是 None 且文本行里带 `checked=mixed`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hover: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub focused: bool,
    pub depth: u32,
}

/// snapshot 的完整回包；给模型用的文本在 `text`，节点数组给前端面板渲染。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFull {
    pub url: String,
    pub title: String,
    pub nodes: Vec<SnapshotNode>,
    pub text: String,
    pub truncated: bool,
}

/// inspect 的回包：两套坐标并存，消费者按需取。
///
/// - `rect`：CSS 像素（与页面内 `getBoundingClientRect()` 同口径，模型读它算布局）；
/// - `frameRect`：截图帧像素（与 `browser_screenshot` 的图同坐标系，前端画框用它）。
///
/// 两套之间只差 [`crate::page::ViewportScale`]，换算集中在 `split_viewport_and_frame_rect`，
/// 调用方不许自己乘系数。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub text: String,
    pub outer_html: String,
    pub truncated: bool,
    /// CSS 像素（视口坐标，与 `getBoundingClientRect()` 一致）。
    pub rect: crate::page::ElementRect,
    /// 截图帧像素（前端叠加层与合成图用它画框）。
    pub frame_rect: crate::page::ElementRect,
    /// [`INSPECT_DEFAULT_STYLES`] 里实际取到的键（对象，键不存在就不写）。
    pub styles: Value,
    /// 节点属性对（对象形状）。
    pub attributes: Value,
}

/// 单帧截图回包（不带设备档，设备档由 manager 口头层补）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotData {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

/// 一条网络响应体回包，超限截断并标 `truncated`。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkResponseBody {
    pub request_id: String,
    pub body: String,
    pub truncated: bool,
    pub base64_encoded: bool,
}

/// 已挂起、等处理的 JS 对话框。
#[derive(Debug, Clone)]
pub struct PendingDialog {
    pub id: u64,
    pub dialog_type: String,
    pub message: String,
    pub url: String,
    pub default_prompt: Option<String>,
}

/// 对外看的对话框信息（不带内部认领号）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogInfo {
    pub dialog_type: String,
    pub message: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_prompt: Option<String>,
}

impl From<&PendingDialog> for DialogInfo {
    fn from(pending: &PendingDialog) -> Self {
        Self {
            dialog_type: pending.dialog_type.clone(),
            message: pending.message.clone(),
            url: pending.url.clone(),
            default_prompt: pending.default_prompt.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// 后台事件任务：控制台 / 网络 / 对话框 同源订阅
// ---------------------------------------------------------------------------

/// 在会话打开时挂一次事件订阅，活到连接关闭为止。
pub(crate) fn spawn_event_loop(
    connection: Arc<CdpConnection>,
    session_id: String,
    console_entries: Arc<Mutex<VecDeque<ConsoleEntry>>>,
    network_entries: Arc<Mutex<VecDeque<NetworkEntry>>>,
    pending_dialog: Arc<Mutex<Option<PendingDialog>>>,
    dialog_seq: Arc<AtomicU64>,
) {
    tokio::spawn(async move {
        let mut events = connection.subscribe();
        loop {
            match events.recv().await {
                Ok(event) => {
                    if event.session_id.as_deref() != Some(session_id.as_str()) {
                        continue;
                    }
                    handle_observed_event(
                        &connection,
                        &session_id,
                        &event,
                        &console_entries,
                        &network_entries,
                        &pending_dialog,
                        &dialog_seq,
                    );
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn handle_observed_event(
    connection: &Arc<CdpConnection>,
    session_id: &str,
    event: &CdpEvent,
    console_entries: &Arc<Mutex<VecDeque<ConsoleEntry>>>,
    network_entries: &Arc<Mutex<VecDeque<NetworkEntry>>>,
    pending_dialog: &Arc<Mutex<Option<PendingDialog>>>,
    dialog_seq: &Arc<AtomicU64>,
) {
    match event.method.as_str() {
        "Runtime.consoleAPICalled" | "Log.entryAdded" | "Runtime.exceptionThrown" => {
            if let Some(entry) = parse_console_event(&event.method, &event.params) {
                push_console(console_entries, entry);
            }
        }
        "Network.requestWillBeSent" | "Network.responseReceived" | "Network.loadingFailed" => {
            if let Ok(mut guard) = network_entries.lock() {
                apply_network_event(&mut guard, &event.method, &event.params);
            }
        }
        "Page.javascriptDialogOpening" => {
            handle_dialog_opening(
                connection,
                session_id,
                &event.params,
                pending_dialog,
                dialog_seq,
            );
        }
        _ => {}
    }
}

fn push_console(
    ring: &Arc<Mutex<VecDeque<ConsoleEntry>>>,
    entry: ConsoleEntry,
) {
    if let Ok(mut guard) = ring.lock() {
        guard.push_back(entry);
        while guard.len() > CONSOLE_RING_CAP {
            guard.pop_front();
        }
    }
}

/// 对话框挂起并起超时自动 dismiss。新对话框盖掉旧的认领号，旧的超时任务
/// 到点发现认领号已变就不再误杀。
fn handle_dialog_opening(
    connection: &Arc<CdpConnection>,
    session_id: &str,
    params: &Value,
    pending_dialog: &Arc<Mutex<Option<PendingDialog>>>,
    dialog_seq: &Arc<AtomicU64>,
) {
    let id = dialog_seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let pending = PendingDialog {
        id,
        dialog_type: params
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        message: params
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        url: params
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        default_prompt: params
            .get("defaultPrompt")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    if let Ok(mut guard) = pending_dialog.lock() {
        *guard = Some(pending);
    }
    let connection = connection.clone();
    let session_id = session_id.to_string();
    let pending_dialog = pending_dialog.clone();
    tokio::spawn(async move {
        tokio::time::sleep(DIALOG_AUTO_DISMISS_TIMEOUT).await;
        let still_pending = pending_dialog
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|item| item.id == id));
        if still_pending != Some(true) {
            return;
        }
        let info = pending_dialog
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(DialogInfo::from));
        let result = connection
            .call_session(
                &session_id,
                "Page.handleJavaScriptDialog",
                json!({ "accept": false }),
            )
            .await;
        if let Ok(mut guard) = pending_dialog.lock() {
            if guard.as_ref().is_some_and(|item| item.id == id) {
                *guard = None;
            }
        }
        match (info, result) {
            (Some(info), Ok(_)) => log::warn!(
                "[LLM 浏览器] 跳过 任务=对话框自动关闭 原因=超时未处理自动 dismiss 类型={} 文案={} url={}",
                info.dialog_type,
                info.message,
                info.url
            ),
            (Some(info), Err(err)) => log::warn!(
                "[LLM 浏览器] 失败 任务=对话框自动关闭 类型={} 文案={} url={} 原因={err}",
                info.dialog_type,
                info.message,
                info.url
            ),
            _ => {}
        }
    });
}

// ---------------------------------------------------------------------------
// 纯函数：控制台 / 网络事件解析与过滤（真机无关的部分在这里锁死）
// ---------------------------------------------------------------------------

fn normalize_console_level(raw: &str) -> String {
    match raw {
        "warning" | "warn" => "warn".to_string(),
        "error" => "error".to_string(),
        "verbose" => "debug".to_string(),
        "log" | "info" | "debug" => raw.to_string(),
        other => other.to_string(),
    }
}

fn console_arg_text(arg: &Value) -> String {
    let arg_type = arg.get("type").and_then(Value::as_str).unwrap_or_default();
    match arg_type {
        "string" => arg
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        "number" | "boolean" => arg
            .get("value")
            .map(|value| value.to_string())
            .unwrap_or_default(),
        "undefined" => "undefined".to_string(),
        _ => arg
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| arg.get("value").map(|value| value.to_string()))
            .unwrap_or_else(|| "object".to_string()),
    }
}

/// 一条 CDP 事件 → 控制台条目；不认识的方法回 `None`。
pub fn parse_console_event(method: &str, params: &Value) -> Option<ConsoleEntry> {
    match method {
        "Runtime.consoleAPICalled" => {
            let level = normalize_console_level(
                params.get("type").and_then(Value::as_str).unwrap_or("log"),
            );
            let text = params
                .get("args")
                .and_then(Value::as_array)
                .map(|args| {
                    args.iter()
                        .map(console_arg_text)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            Some(ConsoleEntry {
                level,
                text,
                ts: params.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0),
                source: params
                    .get("context")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
        }
        "Log.entryAdded" => {
            let entry = params.get("entry")?;
            Some(ConsoleEntry {
                level: normalize_console_level(
                    entry.get("level").and_then(Value::as_str).unwrap_or("info"),
                ),
                text: entry
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                ts: entry.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0),
                source: entry
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
        }
        "Runtime.exceptionThrown" => {
            let details = params.get("exceptionDetails")?;
            let description = details
                .get("exception")
                .and_then(|item| item.get("description"))
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty());
            let text = description
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or_default()
                .to_string();
            Some(ConsoleEntry {
                level: "error".to_string(),
                text,
                ts: params.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0),
                source: None,
            })
        }
        _ => None,
    }
}

/// 按级别过滤再取最后 `limit` 条。`level` 空/`all` 表示不过滤；
/// `warn` 只匹配警告级（不含 error），要全量用 `all`。
pub fn filter_console(
    entries: &[ConsoleEntry],
    level: Option<&str>,
    limit: Option<usize>,
) -> Vec<ConsoleEntry> {
    let wanted = level.unwrap_or("").trim();
    let normalized = normalize_console_level(wanted);
    let keep_all = wanted.is_empty() || wanted == "all";
    let filtered: Vec<&ConsoleEntry> = entries
        .iter()
        .filter(|entry| keep_all || entry.level == normalized)
        .collect();
    let take = limit.unwrap_or(200).min(CONSOLE_RING_CAP);
    let skip = filtered.len().saturating_sub(take);
    filtered.into_iter().skip(skip).cloned().collect()
}

/// 把一条 Network 事件并进缓冲（按 requestId upsert）。
pub fn apply_network_event(
    entries: &mut VecDeque<NetworkEntry>,
    method: &str,
    params: &Value,
) {
    let Some(request_id) = params.get("requestId").and_then(Value::as_str) else {
        return;
    };
    let position = entries
        .iter()
        .rposition(|entry| entry.request_id == request_id);
    let entry = match position {
        Some(index) => &mut entries[index],
        None => {
            entries.push_back(NetworkEntry::blank(request_id));
            while entries.len() > NETWORK_RING_CAP {
                entries.pop_front();
            }
            entries.back_mut().expect("刚推进去的条目必然在")
        }
    };
    match method {
        "Network.requestWillBeSent" => {
            if let Some(request) = params.get("request") {
                if let Some(value) = request.get("method").and_then(Value::as_str) {
                    entry.method = value.to_string();
                }
                if let Some(value) = request.get("url").and_then(Value::as_str) {
                    entry.url = value.to_string();
                }
                if let Some(value) = request.get("type").and_then(Value::as_str) {
                    entry.entry_type = Some(value.to_string());
                }
            }
        }
        "Network.responseReceived" => {
            if let Some(response) = params.get("response") {
                entry.status = response.get("status").and_then(Value::as_u64).map(|s| s as u32);
                entry.http_failed = entry.status.is_some_and(|status| status >= 400);
                entry.status_text = response
                    .get("statusText")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string);
                entry.mime_type = response
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(value) = response.get("type").and_then(Value::as_str) {
                    entry.entry_type = Some(value.to_string());
                }
                if entry.url.is_empty() {
                    if let Some(value) = response.get("url").and_then(Value::as_str) {
                        entry.url = value.to_string();
                    }
                }
            }
        }
        "Network.loadingFailed" => {
            entry.network_failed = true;
            entry.error_text = params
                .get("errorText")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        _ => {}
    }
}

/// `filter` 空/`all` 全部；`failed` 只留 4xx/5xx 与网络失败的。
pub fn filter_network(entries: &[NetworkEntry], filter: Option<&str>) -> Vec<NetworkEntry> {
    match filter.unwrap_or("").trim() {
        "" | "all" => entries.to_vec(),
        "failed" => entries.iter().filter(|entry| network_failed(entry)).cloned().collect(),
        other => entries
            .iter()
            .filter(|entry| {
                entry
                    .entry_type
                    .as_deref()
                    .is_some_and(|kind| kind == other)
            })
            .cloned()
            .collect(),
    }
}

/// inspect 默认样式集：只挑 [`INSPECT_DEFAULT_STYLES`] 里的键。
/// 回包键名新旧两版引擎不一样（真机实测 Edge 是 `computedStyle`，
/// 老文档写 `computedStyleProperties`），两个都认，不靠猜版本。
pub fn pick_inspect_styles(computed: &Value) -> Value {
    let mut object = Map::new();
    let properties = computed
        .get("computedStyle")
        .or_else(|| computed.get("computedStyleProperties"))
        .and_then(Value::as_array);
    if let Some(properties) = properties {
        for property in properties {
            let Some(name) = property.get("name").and_then(Value::as_str) else {
                continue;
            };
            if INSPECT_DEFAULT_STYLES.contains(&name) {
                if let Some(value) = property.get("value").and_then(Value::as_str) {
                    object.insert(name.to_string(), json!(value));
                }
            }
        }
    }
    Value::Object(object)
}

// ---------------------------------------------------------------------------
// 纯函数：AX 树压缩
// ---------------------------------------------------------------------------

fn ax_text(node: &Value, field: &str) -> Option<String> {
    let raw = node.get(field)?.get("value")?;
    let text = match raw {
        Value::String(text) => text.clone(),
        Value::Null => return None,
        _ => raw.to_string(),
    };
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then_some(collapsed)
}

fn ax_property(node: &Value, name: &str) -> Option<String> {
    let properties = node.get("properties")?.as_array()?;
    for property in properties {
        if property.get("name").and_then(Value::as_str) == Some(name) {
            return match property.get("value").and_then(|value| value.get("value")) {
                Some(Value::Bool(flag)) => Some(flag.to_string()),
                Some(Value::String(text)) => Some(text.clone()),
                Some(other) => Some(other.to_string()),
                None => Some(String::new()),
            };
        }
    }
    None
}

/// 把 `Accessibility.getFullAXTree` 的返回压成节点列表。
/// 入选规则：非 ignored 且（可交互角色 / 有名字 / 有值 / 带 checked 属性）。
/// structural 的 generic 容器（有后端号但没名字没值）不进列表，免得淹没模型。
/// `cap` 满了停收并回 `truncated = true`；树形深度走 DFS 原序。
pub fn compress_ax_tree(tree: &Value, cap: usize) -> (Vec<SnapshotNode>, bool) {
    let Some(nodes) = tree.get("nodes").and_then(Value::as_array) else {
        return (Vec::new(), false);
    };
    let mut has_parent: HashSet<String> = HashSet::new();
    for node in nodes {
        if let Some(children) = node.get("childIds").and_then(Value::as_array) {
            for child in children {
                if let Some(id) = child.as_str() {
                    has_parent.insert(id.to_string());
                }
            }
        }
    }
    let roots: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            let id = node.get("nodeId").and_then(Value::as_str).unwrap_or("");
            !has_parent.contains(id)
        })
        .map(|(index, _)| index)
        .collect();
    compress_ax_roots(nodes, roots, cap)
}

/// 只压以指定后端节点为根的那棵子树；目标自身的 AX 节点被 ignored 时仍会向下找。
pub fn compress_ax_subtree(
    tree: &Value,
    backend_node_id: i64,
    cap: usize,
) -> (Vec<SnapshotNode>, bool) {
    let Some(nodes) = tree.get("nodes").and_then(Value::as_array) else {
        return (Vec::new(), false);
    };
    let Some(root) = nodes.iter().position(|node| {
        node.get("backendDOMNodeId").and_then(Value::as_i64) == Some(backend_node_id)
    }) else {
        return (Vec::new(), false);
    };
    compress_ax_roots(nodes, vec![root], cap)
}

fn compress_ax_roots(
    nodes: &[Value],
    roots: Vec<usize>,
    cap: usize,
) -> (Vec<SnapshotNode>, bool) {
    let mut index_by_id: HashMap<String, usize> = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        if let Some(id) = node.get("nodeId").and_then(Value::as_str) {
            index_by_id.insert(id.to_string(), index);
        }
    }

    let mut out: Vec<SnapshotNode> = Vec::new();
    let mut truncated = false;
    let mut visited: HashSet<usize> = HashSet::new();
    let mut stack: Vec<(usize, u32)> = roots.into_iter().rev().map(|i| (i, 0)).collect();
    while let Some((index, depth)) = stack.pop() {
        if !visited.insert(index) {
            continue;
        }
        let node = &nodes[index];
        // 子节点先压栈（逆序保证弹出时原序），入选判断随后。
        if let Some(children) = node.get("childIds").and_then(Value::as_array) {
            let child_indices: Vec<usize> = children
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|id| index_by_id.get(id).copied())
                .collect();
            for child in child_indices.into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }

        if node.get("ignored").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let role = ax_text(node, "role");
        let name = ax_text(node, "name");
        let value = ax_text(node, "value");
        let checked_raw = ax_property(node, "checked");
        let interactive = role
            .as_deref()
            .is_some_and(|role| INTERACTIVE_ROLES.contains(&role));
        let included = interactive
            || name.is_some()
            || value.is_some()
            || checked_raw.is_some();
        if !included {
            continue;
        }
        if out.len() >= cap {
            truncated = true;
            continue;
        }
        let backend_id = node
            .get("backendDOMNodeId")
            .and_then(Value::as_i64)
            .unwrap_or(-1);
        let uid = if backend_id > 0 {
            uid_for_backend(backend_id)
        } else {
            format!(
                "ax-{}",
                node.get("nodeId").and_then(Value::as_str).unwrap_or("?")
            )
        };
        let checked = match checked_raw.as_deref() {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        };
        out.push(SnapshotNode {
            uid,
            role,
            name,
            value,
            checked,
            hover: ax_property(node, "hovered").is_some_and(|v| v == "true"),
            focused: ax_property(node, "focused").is_some_and(|v| v == "true"),
            depth,
        });
    }
    (out, truncated)
}

/// 节点列表 → 给模型读的紧凑缩进文本。名字/值折白截断，状态以 `[checked=true]` 形式带上。
pub fn snapshot_text(nodes: &[SnapshotNode]) -> String {
    nodes
        .iter()
        .map(|node| {
            let indent = "  ".repeat((node.depth.min(12)) as usize);
            let role = node.role.as_deref().unwrap_or("-");
            let mut line = format!("{indent}- {} {}", node.uid, role);
            if let Some(name) = &node.name {
                let (name, _) = truncate_chars(name, 120);
                line.push_str(&format!(" \"{name}\""));
            }
            if let Some(value) = &node.value {
                let (value, _) = truncate_chars(value, 120);
                line.push_str(&format!(" = {value}"));
            }
            if node.checked == Some(true) {
                line.push_str(" [checked=true]");
            } else if node.checked == Some(false) {
                line.push_str(" [checked=false]");
            }
            if node.hover {
                line.push_str(" [hover]");
            }
            if node.focused {
                line.push_str(" [focused]");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------------------
// PageSession 观察方法
// ---------------------------------------------------------------------------

impl PageSession {
    /// a11y 全树快照（压缩后）。`Accessibility.enable` 已在 open 时开好。
    pub async fn snapshot(&self) -> Result<SnapshotFull, BrowserError> {
        let tree = self.call("Accessibility.getFullAXTree", json!({})).await?;
        let (nodes, truncated) = compress_ax_tree(&tree, SNAPSHOT_NODE_CAP);
        let text = snapshot_text(&nodes);
        let location = self.current_location().await?;
        Ok(SnapshotFull {
            url: location.url,
            title: location.title,
            nodes,
            text,
            truncated,
        })
    }

    /// 只返回指定元素子树的 a11y 快照；不给目标时调用方走全量 [`Self::snapshot`]。
    pub async fn snapshot_subtree(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<SnapshotFull, BrowserError> {
        let node_id = self.resolve_node_id(selector, uid).await?;
        let node = self.describe_node(node_id).await?;
        let backend_node_id = node
            .get("backendNodeId")
            .and_then(Value::as_i64)
            .unwrap_or(-1);
        let tree = self.call("Accessibility.getFullAXTree", json!({})).await?;
        let (nodes, truncated) = compress_ax_subtree(&tree, backend_node_id, SNAPSHOT_NODE_CAP);
        let text = snapshot_text(&nodes);
        let location = self.current_location().await?;
        Ok(SnapshotFull {
            url: location.url,
            title: location.title,
            nodes,
            text,
            truncated,
        })
    }

    /// 检视一个元素：标签、属性、文本、外层 HTML、帧坐标盒子和默认样式集。
    pub async fn inspect(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<InspectResult, BrowserError> {
        let node_id = self.resolve_node_id(selector, uid).await?;
        let node = self.describe_node(node_id).await?;
        let tag = node
            .get("nodeName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase();
        let mut attributes = Map::new();
        if let Some(pairs) = node.get("attributes").and_then(Value::as_array) {
            let mut iter = pairs.iter();
            while let (Some(name), Some(value)) = (
                iter.next().and_then(Value::as_str),
                iter.next().and_then(Value::as_str),
            ) {
                attributes.insert(name.to_string(), json!(value));
            }
        }
        let backend_id = node
            .get("backendDOMNodeId")
            .and_then(Value::as_i64)
            .filter(|id| *id > 0);
        let box_model = self
            .call("DOM.getBoxModel", json!({ "nodeId": node_id }))
            .await
            .map_err(|err| BrowserError::Cdp {
                method: "DOM.getBoxModel".to_string(),
                message: format!("目标没有可见盒模型（可能 display:none 或已不在文档中）：{err}"),
            })?;
        let content = box_model
            .get("model")
            .and_then(|model| model.get("content"))
            .and_then(Value::as_array)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.getBoxModel".to_string(),
                message: "返回缺少 content 四边形".to_string(),
            })?;
        let geometry = self.viewport_geometry().await?;
        let (rect, frame_rect) =
            crate::page::split_viewport_and_frame_rect(crate::page::quad_rect(content), geometry.scale);
        let computed = self
            .call("CSS.getComputedStyleForNode", json!({ "nodeId": node_id }))
            .await?;
        let outer = self
            .call("DOM.getOuterHTML", json!({ "nodeId": node_id }))
            .await?;
        let (outer_html, truncated) = truncate_chars(
            outer.get("outerHTML").and_then(Value::as_str).unwrap_or_default(),
            4000,
        );
        let text_value = self
            .call_function_on(
                node_id,
                "function(){ return (this.innerText || this.textContent || '').trim(); }",
                Vec::new(),
            )
            .await
            .unwrap_or(Value::Null);
        let text = text_value.as_str().unwrap_or_default().to_string();
        let (text, _) = truncate_chars(&text, 2000);
        Ok(InspectResult {
            tag,
            uid: backend_id.map(uid_for_backend),
            role: attributes
                .get("role")
                .and_then(Value::as_str)
                .map(str::to_string),
            label: attributes
                .get("aria-label")
                .and_then(Value::as_str)
                .map(str::to_string),
            text,
            outer_html,
            truncated,
            rect,
            frame_rect,
            styles: pick_inspect_styles(&computed),
            attributes: Value::Object(attributes),
        })
    }

    /// 单帧截图（与推流共用抓帧口径、与换档共用同一套尺寸校验预算）。
    ///
    /// 走 [`crate::stream::capture_verified`]：尺寸不符就重发 emulation 再抓，用尽仍不符则
    /// 结构化失败——回执的 width/height 永远等于 JPEG 头里的真实帧，绝不带一个和画面不符的档位回去。
    pub async fn screenshot(&self) -> Result<ScreenshotData, BrowserError> {
        let (data_url, width, height) =
            crate::stream::capture_verified(self, self.device_profile()).await?;
        Ok(ScreenshotData {
            data_url,
            width,
            height,
        })
    }

    /// 控制台缓冲快照（已按参数过滤）。`level` 空串/`all` 表示全部。
    pub fn console_logs(
        &self,
        level: Option<&str>,
        limit: Option<usize>,
    ) -> Vec<ConsoleEntry> {
        let entries: Vec<ConsoleEntry> = self
            .console_entries
            .lock()
            .map(|guard| guard.iter().cloned().collect())
            .unwrap_or_default();
        filter_console(&entries, level, limit)
    }

    /// 网络缓冲快照。`filter` 空串/`all` 表示全部，`failed` 只留失败的。
    pub fn network_entries(&self, filter: Option<&str>) -> Vec<NetworkEntry> {
        let entries: Vec<NetworkEntry> = self
            .network_entries
            .lock()
            .map(|guard| guard.iter().cloned().collect())
            .unwrap_or_default();
        filter_network(&entries, filter)
    }

    /// 按 requestId 取响应体（大小上限截断并标注）。
    pub async fn network_response_body(
        &self,
        request_id: &str,
    ) -> Result<NetworkResponseBody, BrowserError> {
        let result = self
            .call(
                "Network.getResponseBody",
                json!({ "requestId": request_id }),
            )
            .await?;
        let body = result
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (body, truncated) = truncate_chars(body, RESPONSE_BODY_MAX_CHARS);
        Ok(NetworkResponseBody {
            request_id: request_id.to_string(),
            body,
            truncated,
            base64_encoded: result
                .get("base64Encoded")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }

    /// 求值并回值（不可序列化/未定义回 `null`）。
    ///
    /// 只用于调试与读取状态：它读到的是求值时的一瞬值，且对页面 DOM 的改动
    /// 刷新即失。不许拿它实现功能或代替正式交互命令。
    pub async fn eval(&self, expression: &str) -> Result<Value, BrowserError> {
        let result = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true,
                }),
            )
            .await?;
        if let Some(details) = result.get("exceptionDetails") {
            let text = details
                .get("exception")
                .and_then(|item| item.get("description"))
                .and_then(Value::as_str)
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or("求值异常");
            return Err(BrowserError::Cdp {
                method: "Runtime.evaluate".to_string(),
                message: text.to_string(),
            });
        }
        Ok(result
            .get("result")
            .and_then(|item| item.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// 当前挂起的对话框（没有在等时是 `None`）。
    pub fn pending_dialog(&self) -> Option<DialogInfo> {
        self.pending_dialog
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(DialogInfo::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_should_share_the_verified_capture_path_with_stream_and_switch() {
        // 三审 P3-E：先前这条断言只自证常量（换成拍数会变红，换成「截图自己再写一套重试」
        // 却照样绿）。改成咬调用点：截图必须走 stream::capture_verified，
        // 退回自建重试 / 只抓一帧不过尺寸这一步就红。
        let source = include_str!("observe.rs");
        // needle 用 concat! 拼出来，避免把本测试自己的字面量也数进去。
        let needle = concat!("crate::stream::capture_", "verified(self, self.device_profile())");
        assert_eq!(
            source.matches(needle).count(),
            1,
            "截图必须走与换档同一套尺寸校验（stream::capture_verified），不许自建抓帧重试"
        );
    }

    fn ax_fixture() -> Value {
        json!({
            "nodes": [
                { "nodeId": "1", "ignored": false, "role": { "value": "WebArea" },
                  "name": { "value": "测试页" }, "backendDOMNodeId": -1, "childIds": ["2", "3", "4", "5"] },
                { "nodeId": "2", "ignored": false, "role": { "value": "button" },
                  "name": { "value": "Press" }, "backendDOMNodeId": 42,
                  "properties": [{ "name": "focused", "value": { "value": "true" } }] },
                { "nodeId": "3", "ignored": false, "role": { "value": "checkbox" },
                  "name": { "value": "Agree" }, "value": { "value": "yes" }, "backendDOMNodeId": 43,
                  "properties": [{ "name": "checked", "value": { "value": "true" } },
                                 { "name": "hovered", "value": { "value": "true" } }] },
                { "nodeId": "4", "ignored": false, "role": { "value": "generic" },
                  "backendDOMNodeId": 99, "childIds": ["6"] },
                { "nodeId": "5", "ignored": true, "role": { "value": "button" },
                  "name": { "value": "Hidden" }, "backendDOMNodeId": 55 },
                { "nodeId": "6", "ignored": false, "role": { "value": "staticText" },
                  "name": { "value": "hello   world" }, "backendDOMNodeId": -1 }
            ]
        })
    }

    #[test]
    fn compress_ax_tree_should_keep_interactive_and_text_drop_generic_and_ignored() {
        let (nodes, truncated) = compress_ax_tree(&ax_fixture(), SNAPSHOT_NODE_CAP);
        assert!(!truncated);
        let uids: Vec<&str> = nodes.iter().map(|node| node.uid.as_str()).collect();
        assert!(uids.contains(&"n42"), "按钮应有后端 uid：{uids:?}");
        assert!(uids.contains(&"n43"), "复选框应有后端 uid：{uids:?}");
        assert!(!uids.contains(&"n99"), "无名 generic 容器不进列表：{uids:?}");
        assert!(!uids.contains(&"n55"), "ignored 节点不进列表：{uids:?}");

        let checkbox = nodes.iter().find(|node| node.uid == "n43").expect("有复选框");
        assert_eq!(checkbox.checked, Some(true), "checked 状态要带出来");
        assert!(checkbox.hover, "hovered 状态要带出来");
        assert_eq!(checkbox.value.as_deref(), Some("yes"));

        let button = nodes.iter().find(|node| node.uid == "n42").expect("有按钮");
        assert!(button.focused, "focused 状态要带出来");

        let text_node = nodes
            .iter()
            .find(|node| node.name.as_deref() == Some("hello world"))
            .expect("静态文本应折白后入选");
        assert!(text_node.uid.starts_with("ax-"), "无后端号的节点用 ax- uid");

        let text = snapshot_text(&nodes);
        assert!(text.contains("[checked=true]"), "文本行要带 checked 标记：\n{text}");
        assert!(text.contains("[hover]"), "文本行要带 hover 标记：\n{text}");
    }

    #[test]
    fn compress_ax_subtree_should_only_keep_target_descendants() {
        // 后端 99 是没名字的 generic 容器：自身不入选，但子树里的静态文本必须保留。
        let (nodes, truncated) = compress_ax_subtree(&ax_fixture(), 99, SNAPSHOT_NODE_CAP);
        assert!(!truncated);
        assert_eq!(nodes.len(), 1, "只回目标子树：{nodes:?}");
        assert_eq!(nodes[0].name.as_deref(), Some("hello world"));
        assert_eq!(nodes[0].depth, 1, "子树根从 0 起算，子节点深度为 1");

        let (button, _) = compress_ax_subtree(&ax_fixture(), 42, SNAPSHOT_NODE_CAP);
        assert_eq!(button.len(), 1);
        assert_eq!(button[0].uid, "n42");

        assert!(
            compress_ax_subtree(&ax_fixture(), 777, SNAPSHOT_NODE_CAP)
                .0
                .is_empty(),
            "后端号不存在时回空，不退回全树"
        );
    }

    #[test]
    fn compress_ax_tree_should_truncate_at_cap() {
        let (nodes, truncated) = compress_ax_tree(&ax_fixture(), 2);
        assert_eq!(nodes.len(), 2);
        assert!(truncated, "超上限必须明说截断");
    }

    #[test]
    fn parse_console_event_should_cover_api_log_and_exception() {
        let api = parse_console_event(
            "Runtime.consoleAPICalled",
            &json!({
                "type": "warning",
                "timestamp": 123.5,
                "args": [
                    { "type": "string", "value": "小心" },
                    { "type": "number", "value": 42 },
                    { "type": "object", "description": "Object" }
                ]
            }),
        )
        .expect("consoleAPICalled 应解析");
        assert_eq!(api.level, "warn", "warning 归一为 warn");
        assert_eq!(api.text, "小心 42 Object");
        assert_eq!(api.ts, 123.5);

        let log_entry = parse_console_event(
            "Log.entryAdded",
            &json!({ "entry": { "level": "warning", "text": "网络慢", "timestamp": 7.0, "source": "network" } }),
        )
        .expect("Log.entryAdded 应解析");
        assert_eq!(log_entry.level, "warn");
        assert_eq!(log_entry.text, "网络慢");

        let exception = parse_console_event(
            "Runtime.exceptionThrown",
            &json!({
                "timestamp": 9.0,
                "exceptionDetails": {
                    "text": "Uncaught",
                    "exception": { "description": "ReferenceError: x is not defined" }
                }
            }),
        )
        .expect("exceptionThrown 应解析");
        assert_eq!(exception.level, "error");
        assert!(exception.text.contains("ReferenceError"));

        assert!(parse_console_event("Page.loadEventFired", &json!({})).is_none());
    }

    fn entries(levels: &[&str]) -> Vec<ConsoleEntry> {
        levels
            .iter()
            .enumerate()
            .map(|(index, level)| ConsoleEntry {
                level: level.to_string(),
                text: format!("第{index}条"),
                ts: index as f64,
                source: None,
            })
            .collect()
    }

    #[test]
    fn filter_console_should_filter_by_level_and_take_last_lines() {
        let all = entries(&["info", "error", "warn", "error", "info"]);
        assert_eq!(filter_console(&all, Some(""), None).len(), 5, "空级别全部");
        assert_eq!(filter_console(&all, Some("all"), None).len(), 5);
        let errors = filter_console(&all, Some("error"), None);
        assert_eq!(errors.len(), 2);
        assert!(errors.iter().all(|entry| entry.level == "error"));
        let warns = filter_console(&all, Some("warning"), None);
        assert_eq!(warns.len(), 1, "warning 作为入参也要认");
        let last_two = filter_console(&all, Some(""), Some(2));
        assert_eq!(last_two.len(), 2);
        assert_eq!(last_two[0].text, "第3条", "limit 取最后 N 条");
        assert_eq!(last_two[1].text, "第4条");
    }

    #[test]
    fn network_events_should_upsert_and_failed_filter_should_catch_http_and_network() {
        let mut buffer: VecDeque<NetworkEntry> = VecDeque::new();
        apply_network_event(
            &mut buffer,
            "Network.requestWillBeSent",
            &json!({ "requestId": "r1", "request": { "method": "GET", "url": "https://x.test/a", "type": "Document" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.responseReceived",
            &json!({ "requestId": "r1", "response": { "status": 404, "statusText": "Not Found", "mimeType": "text/html", "type": "Document" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.requestWillBeSent",
            &json!({ "requestId": "r2", "request": { "method": "POST", "url": "https://x.test/b", "type": "Fetch" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.loadingFailed",
            &json!({ "requestId": "r2", "errorText": "net::ERR_FAILED" }),
        );
        apply_network_event(
            &mut buffer,
            "Network.requestWillBeSent",
            &json!({ "requestId": "r3", "request": { "method": "GET", "url": "https://x.test/c", "type": "Script" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.responseReceived",
            &json!({ "requestId": "r3", "response": { "status": 200, "mimeType": "application/javascript" } }),
        );

        assert_eq!(buffer.len(), 3, "同一 requestId 只一条");
        let all: Vec<NetworkEntry> = buffer.iter().cloned().collect();
        assert_eq!(all[0].status, Some(404));
        let failed = filter_network(&all, Some("failed"));
        assert_eq!(failed.len(), 2, "404 与网络失败都要进 failed");
        assert_eq!(filter_network(&all, Some("")).len(), 3);
        assert!(!network_failed(&all[2]), "200 不算失败");
    }

    #[test]
    fn network_entry_should_name_network_and_http_failure_separately() {
        let mut buffer: VecDeque<NetworkEntry> = VecDeque::new();
        apply_network_event(
            &mut buffer,
            "Network.requestWillBeSent",
            &json!({ "requestId": "r1", "request": { "method": "GET", "url": "https://x.test/502" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.responseReceived",
            &json!({ "requestId": "r1", "response": { "status": 502, "statusText": "Bad Gateway" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.requestWillBeSent",
            &json!({ "requestId": "r2", "request": { "method": "GET", "url": "https://x.test/down" } }),
        );
        apply_network_event(
            &mut buffer,
            "Network.loadingFailed",
            &json!({ "requestId": "r2", "errorText": "net::ERR_CONNECTION_RESET" }),
        );

        let http = serde_json::to_value(&buffer[0]).expect("可序列化");
        assert_eq!(http.get("networkFailed"), Some(&json!(false)));
        assert_eq!(http.get("httpFailed"), Some(&json!(true)));
        assert!(http.get("failed").is_none(), "旧字段名不得再出现");

        let network = serde_json::to_value(&buffer[1]).expect("可序列化");
        assert_eq!(network.get("networkFailed"), Some(&json!(true)));
        assert_eq!(network.get("httpFailed"), Some(&json!(false)));

        let all: Vec<NetworkEntry> = buffer.iter().cloned().collect();
        assert_eq!(
            filter_network(&all, Some("failed")).len(),
            2,
            "failed 过滤仍按两者取或"
        );
    }

    #[test]
    fn pick_inspect_styles_should_keep_only_default_set() {
        // 真机 Edge 回包是 computedStyle 键名（不是老文档的 computedStyleProperties）。
        let computed = json!({
            "computedStyle": [
                { "name": "color", "value": "rgb(0, 0, 0)" },
                { "name": "z-index", "value": "5" },
                { "name": "display", "value": "block" },
                { "name": "font-size", "value": "16px" }
            ]
        });
        let styles = pick_inspect_styles(&computed);
        assert_eq!(styles.get("color").and_then(Value::as_str), Some("rgb(0, 0, 0)"));
        assert_eq!(styles.get("display").and_then(Value::as_str), Some("block"));
        assert!(styles.get("z-index").is_none(), "默认集之外的键不回传");
    }
}
