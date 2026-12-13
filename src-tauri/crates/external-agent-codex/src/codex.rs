//! Codex CLI 适配器：`codex app-server --listen stdio://` 上的双向 JSON-RPC 2.0。
//!
//! # 与 claude 的根本差别
//!
//! claude 是单向 stream-json：写一条，逐行读。codex 是双向 RPC：我们发请求等应答，它也会
//! 反过来发请求（审批）与通知（流）。所以这一层需要一个最小的帧分类器：一行到底是应答、
//! 通知，还是对端发来的请求。
//!
//! # 一次 run_turn
//!
//! `initialize` → `initialized` 通知 → `thread/start`（有续接 id 时先试 `thread/resume`）
//! → `turn/start` → 读通知直到 `turn/completed` → 收尾。整条链严格顺序，所以只维护
//! 「当前在等哪一条应答」，不建 pending 表。
//!
//! # 打断
//!
//! `cancel` 触发时发 `turn/interrupt`（带 threadId + turnId），给 [`INTERRUPT_GRACE`] 宽限；
//! 到点仍未收口就 `kill_tree()`。已经推给通道的事件保留。
//!
//! # 协议事实来源
//!
//! 方法名、字段名与状态取值全部取自 codex 官方 `codex-rs/app-server-protocol`：
//!
//! - 方法名：`src/protocol/common.rs` 的 `client_request_definitions!` 与通知方法表；
//! - 通知字段：`src/protocol/v2/item.rs`（`AgentMessageDeltaNotification` /
//!   `ReasoningTextDeltaNotification` / `ReasoningSummaryTextDeltaNotification` /
//!   `ItemStartedNotification` / `ItemCompletedNotification`）；
//! - item 结构：`src/protocol/v2/item.rs` 的 `ThreadItem`（`type` tag，camelCase）；
//! - turn 结构：`src/protocol/v2/thread_data.rs` 的 `Turn` / `TurnStatus`。
//!
//! 没有一处是凭记忆写的。唯一由本层补的是「同一段思考不重复推两份」的取舍，见
//! [`TurnState`]。

use std::collections::HashSet;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessOutcome, ProcessSpec, RunningProcess};

/// 协议层打断的宽限窗口：发出 `turn/interrupt` 之后，等 `turn/completed` 的上界。
///
/// 到点仍未收口就杀进程树——打断的前提是不把用户卡在这里。
const INTERRUPT_GRACE: Duration = Duration::from_secs(2);

/// Codex app-server 的适配器。
pub struct CodexClient {
    /// 外部智能体可执行文件。默认 `codex`。
    pub program: String,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
}

impl CodexClient {
    pub fn new() -> Self {
        Self {
            program: "codex".to_string(),
            env: Vec::new(),
        }
    }

    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program = program.into();
        self
    }

    pub fn with_env(mut self, env: Vec<(String, String)>) -> Self {
        self.env = env;
        self
    }
}

impl Default for CodexClient {
    fn default() -> Self {
        Self::new()
    }
}

/// 当前在等哪一条应答。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Awaiting {
    Initialize,
    ThreadStart,
    ThreadResume,
    TurnStart,
}

#[async_trait]
impl ExternalAgentClient for CodexClient {
    async fn run_turn(
        &self,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: vec![
                "app-server".to_string(),
                "--listen".to_string(),
                "stdio://".to_string(),
            ],
            env: self.env.clone(),
            cwd: req.cwd.clone(),
        };
        let mut process = RunningProcess::spawn(&spec)?;

        let mut next_id: u64 = 1;
        let mut thread_id = String::new();
        let mut turn_id = String::new();
        let mut state = TurnState::default();
        let mut turn_error: Option<String> = None;

        // 取消之后不能再进取消分支，否则每轮都会重发 turn/interrupt。
        let mut cancelling: Option<tokio::time::Instant> = None;

        let initialize_id = send_request(
            &mut process,
            &mut next_id,
            "initialize",
            json!({
                "clientInfo": {
                    "name": "p-ai-external-agent",
                    "title": "PAI External Agent",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "capabilities": { "experimentalApi": true },
            }),
        )
        .await?;
        let mut awaiting: Option<(u64, Awaiting)> = Some((initialize_id, Awaiting::Initialize));

        loop {
            let deadline = cancelling.map(|at| at + INTERRUPT_GRACE);
            tokio::select! {
                biased;
                _ = req.cancel.cancelled(), if cancelling.is_none() => {
                    if thread_id.is_empty() || turn_id.is_empty() {
                        // 还没有回合可打断，直接收尸。
                        process.kill_tree();
                        return Ok(ExternalTurnOutput::new(
                            option_of(&thread_id),
                            ExternalStopReason::Cancelled,
                        ));
                    }
                    log::info!(
                        target: "p_ai",
                        "[外部agent] codex 收到取消，发 turn/interrupt thread_id={thread_id} turn_id={turn_id}"
                    );
                    match send_request(
                        &mut process,
                        &mut next_id,
                        "turn/interrupt",
                        json!({ "threadId": thread_id, "turnId": turn_id }),
                    )
                    .await
                    {
                        // 这条应答不占 awaiting：宽限窗口里我们只等 turn/completed。
                        Ok(_) => {}
                        Err(err) => {
                            log::warn!(
                                target: "p_ai",
                                "[外部agent] codex turn/interrupt 写不出去，直接收尸: {err}"
                            );
                            process.kill_tree();
                            return Ok(ExternalTurnOutput::new(
                                option_of(&thread_id),
                                ExternalStopReason::Cancelled,
                            ));
                        }
                    }
                    cancelling = Some(tokio::time::Instant::now());
                }
                _ = sleep_until_opt(deadline) => {
                    // 宽限到点：协议层没接住打断，只能杀树。
                    log::warn!(
                        target: "p_ai",
                        "[外部agent] codex turn/interrupt 宽限到点仍未收口，杀进程树 thread_id={thread_id} turn_id={turn_id}"
                    );
                    process.kill_tree();
                    return Ok(ExternalTurnOutput::new(
                        option_of(&thread_id),
                        ExternalStopReason::Cancelled,
                    ));
                }
                line = process.read_line() => {
                    let line = match line {
                        Ok(Some(text)) => text,
                        Ok(None) => {
                            // 进程关掉了 stdout：没等到 turn/completed 就是失败。
                            process.kill_tree();
                            return Ok(finish(
                                thread_id,
                                cancelling.is_some(),
                                turn_error,
                                "codex 在回合结束前关闭了输出",
                            ));
                        }
                        Err(err) => {
                            process.kill_tree();
                            return Err(ExternalAgentError::new(format!(
                                "读取 codex 输出失败: {err}"
                            )));
                        }
                    };

                    match parse_frame(&line) {
                        Frame::Invalid => {}
                        Frame::Notification { method, params } => {
                            // `turn/started` 带本回合 id：turn/start 应答之外的第二处来源。
                            if method == "turn/started" {
                                let id = nested_str(&params, &["turn", "id"]);
                                if !id.is_empty() {
                                    turn_id = id;
                                }
                            }
                            if method == "turn/completed" {
                                let status = nested_str(&params, &["turn", "status"]);
                                if status == "inProgress" {
                                    continue;
                                }
                                if status == "failed" && turn_error.is_none() {
                                    let mut message =
                                        nested_str(&params, &["turn", "error", "message"]);
                                    if message.is_empty() {
                                        message = "codex turn failed".to_string();
                                    }
                                    turn_error = Some(message);
                                }
                                let aborted = matches!(
                                    status.as_str(),
                                    "interrupted" | "cancelled" | "canceled" | "aborted"
                                );
                                process.kill_tree();
                                let reason = if cancelling.is_some() {
                                    ExternalStopReason::Cancelled
                                } else if let Some(message) = turn_error {
                                    ExternalStopReason::Failed(message)
                                } else if aborted {
                                    ExternalStopReason::Failed(format!(
                                        "codex 回合被中止（status={status}）"
                                    ))
                                } else {
                                    ExternalStopReason::Completed
                                };
                                return Ok(ExternalTurnOutput::new(
                                    option_of(&thread_id),
                                    reason,
                                ));
                            }
                            if method == "error" {
                                let will_retry = params
                                    .get("willRetry")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false);
                                let mut message = nested_str(&params, &["error", "message"]);
                                if message.is_empty() {
                                    message = nested_str(&params, &["message"]);
                                }
                                if !message.is_empty() {
                                    log::warn!(
                                        target: "p_ai",
                                        "[外部agent] codex 错误通知 message={message} will_retry={will_retry}"
                                    );
                                    if !will_retry {
                                        turn_error = Some(message);
                                    }
                                }
                                continue;
                            }
                            for event in notification_events(&method, &params, &mut state) {
                                // 接收端关掉不算错误：调用方不要后续事件了。
                                let _ = tx.send(event).await;
                            }
                        }
                        Frame::Response { id, result, error } => {
                            let Some((expected_id, kind)) = awaiting else {
                                continue;
                            };
                            if id != expected_id {
                                continue;
                            }
                            awaiting = None;

                            if let Some(error) = error {
                                let message = nested_str(&error, &["message"]);
                                let message = if message.is_empty() {
                                    format!("codex {kind:?} 失败")
                                } else {
                                    message
                                };
                                // 续接失败可以回落新线程；其余都是硬失败。
                                if kind == Awaiting::ThreadResume {
                                    log::warn!(
                                        target: "p_ai",
                                        "[外部agent] codex thread/resume 失败，回落 thread/start: {message}"
                                    );
                                    let request_id = send_request(
                                        &mut process,
                                        &mut next_id,
                                        "thread/start",
                                        thread_params(
                                            &req.cwd,
                                            req.model.as_deref(),
                                            req.thinking_level.as_deref(),
                                        ),
                                    )
                                    .await?;
                                    awaiting = Some((request_id, Awaiting::ThreadStart));
                                    continue;
                                }
                                process.kill_tree();
                                return Ok(finish(
                                    thread_id,
                                    cancelling.is_some(),
                                    Some(format!("codex {kind:?} 失败: {message}")),
                                    "",
                                ));
                            }

                            let result = result.unwrap_or(Value::Null);
                            match kind {
                                Awaiting::Initialize => {
                                    send_notification(&mut process, "initialized", json!({})).await?;
                                    let resume = req
                                        .resume_session_id
                                        .as_deref()
                                        .filter(|id| !id.is_empty());
                                    let mut params = thread_params(
                                        &req.cwd,
                                        req.model.as_deref(),
                                        req.thinking_level.as_deref(),
                                    );
                                    // 续接把线程 id 一起带上；模型与档位照发，
                                    // 换模型不该被当成「恢复失败」而重开线程。
                                    if let Some(prior) = resume {
                                        params["threadId"] = json!(prior);
                                    }
                                    let method = if resume.is_some() {
                                        "thread/resume"
                                    } else {
                                        "thread/start"
                                    };
                                    let kind = if resume.is_some() {
                                        Awaiting::ThreadResume
                                    } else {
                                        Awaiting::ThreadStart
                                    };
                                    let request_id =
                                        send_request(&mut process, &mut next_id, method, params)
                                            .await?;
                                    awaiting = Some((request_id, kind));
                                }
                                Awaiting::ThreadStart | Awaiting::ThreadResume => {
                                    let id = nested_str(&result, &["thread", "id"]);
                                    if id.is_empty() {
                                        process.kill_tree();
                                        return Ok(finish(
                                            thread_id,
                                            cancelling.is_some(),
                                            Some(
                                                "codex 建线程没有返回 thread id".to_string(),
                                            ),
                                            "",
                                        ));
                                    }
                                    thread_id = id.clone();
                                    let _ = tx
                                        .send(ExternalStreamEvent::SessionId(id))
                                        .await;
                                    let mut turn_params = json!({
                                        "threadId": thread_id,
                                        "input": [{ "type": "text", "text": req.prompt }],
                                    });
                                    // turn 这一侧的档位是顶层 `effort`，与 thread/* 的
                                    // `config.model_reasoning_effort` 不是一个位置。
                                    if let Some(level) = req
                                        .thinking_level
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|value| !value.is_empty())
                                    {
                                        turn_params["effort"] = json!(level);
                                    }
                                    let request_id = send_request(
                                        &mut process,
                                        &mut next_id,
                                        "turn/start",
                                        turn_params,
                                    )
                                    .await?;
                                    awaiting = Some((request_id, Awaiting::TurnStart));
                                }
                                Awaiting::TurnStart => {
                                    // 应答里带本回合 id，打断要用它。
                                    let id = nested_str(&result, &["turn", "id"]);
                                    if !id.is_empty() {
                                        turn_id = id;
                                    }
                                }
                            }
                        }
                        Frame::ServerRequest { id, method } => {
                            // 极简适配器不接审批：回一条 method not found，让对端自己降级。
                            // 不回帧会让 app-server 卡在那里等，整轮挂住。
                            log::warn!(
                                target: "p_ai",
                                "[外部agent] codex 反向请求未实现，回错误帧 method={method}"
                            );
                            let frame = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": { "code": -32601, "message": "unsupported client request" },
                            });
                            write_line(&mut process, &frame).await?;
                        }
                    }
                }
            }
        }
    }

    /// 归档一条会话：起 `codex archive <id>`，等它自己退出。
    ///
    /// 与 ACP 的 `session/delete` 语义对齐：从 codex 的「最近」列表消失，
    /// rollout 文件留在 `archived_sessions/`。产品路径里不用 `codex delete --force`。
    async fn delete_session(&self, session_id: &str) -> Result<bool, ExternalAgentError> {
        // 归档不关心工作目录，但 `ProcessSpec` 必须给一个；用调用方当前目录。
        let cwd = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".".to_string());
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: archive_args(session_id),
            env: self.env.clone(),
            cwd,
        };
        let mut process = RunningProcess::spawn(&spec)?;
        process.close_stdin();
        // 归档命令可能打点日志；不排空 stdout 会让管道写满把子进程卡住。
        while let Ok(Some(line)) = process.read_line().await {
            log::debug!(target: "p_ai", "codex archive 输出: {}", line.trim_end());
        }
        match process.wait().await {
            ProcessOutcome::Exited => Ok(true),
            ProcessOutcome::Cancelled => {
                Err(ExternalAgentError::new("归档 codex 会话时进程被取消"))
            }
            ProcessOutcome::Failed(reason) => Err(ExternalAgentError::new(format!(
                "归档 codex 会话失败: {reason}"
            ))),
        }
    }
}

/// `codex archive <id>` 的参数。归档而不是真删：rollout 留在 `archived_sessions/`。
fn archive_args(session_id: &str) -> Vec<String> {
    vec!["archive".to_string(), session_id.to_string()]
}

/// 收尾时把「会话 id + 终局」折成输出。
fn finish(
    thread_id: String,
    cancelled: bool,
    turn_error: Option<String>,
    eof_message: &str,
) -> ExternalTurnOutput {
    let reason = if cancelled {
        ExternalStopReason::Cancelled
    } else if let Some(message) = turn_error {
        ExternalStopReason::Failed(message)
    } else {
        ExternalStopReason::Failed(eof_message.to_string())
    };
    ExternalTurnOutput::new(option_of(&thread_id), reason)
}

fn option_of(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// 一行的分类。
#[derive(Debug)]
enum Frame {
    /// 应答：有 `id`、无 `method`。
    Response {
        id: u64,
        result: Option<Value>,
        error: Option<Value>,
    },
    /// 通知：有 `method`、无 `id`。
    Notification { method: String, params: Value },
    /// 对端发来的请求：`id` 与 `method` 都有。
    ServerRequest { id: u64, method: String },
    /// 不是 JSON 或者没有可用的 id/method。
    Invalid,
}

fn parse_frame(line: &str) -> Frame {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Frame::Invalid;
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        return Frame::Invalid;
    };
    let id = value.get("id").and_then(Value::as_u64);
    match (id, value.get("method").and_then(Value::as_str)) {
        (Some(id), Some(method)) => Frame::ServerRequest {
            id,
            method: method.to_string(),
        },
        (Some(id), None) => Frame::Response {
            id,
            result: value.get("result").cloned(),
            error: value.get("error").cloned(),
        },
        (None, Some(method)) => Frame::Notification {
            method: method.to_string(),
            params: value.get("params").cloned().unwrap_or(Value::Null),
        },
        (None, None) => Frame::Invalid,
    }
}

/// 事件映射的跨行状态。
///
/// 只记「哪些 item 已经走流式通道推过」。用途是兜底：某些版本不发 delta，只在
/// `item/completed` 里给整段文本；此时若已经推过 delta，再推整段就是重复。
///
/// 这里有一处本层自己的取舍：reasoning item 同时有 `textDelta`（原始内容）与
/// `summaryTextDelta`（摘要）两条流。同一条 item 两路都来时会推送两份思考，所以
/// 以 `textDelta` 为准，summary 只在没有 text 时补。
#[derive(Default)]
struct TurnState {
    text_items: HashSet<String>,
    reasoning_text_items: HashSet<String>,
}

/// 把一条通知折成事件。没有事件的通知返回空。
fn notification_events(
    method: &str,
    params: &Value,
    state: &mut TurnState,
) -> Vec<ExternalStreamEvent> {
    match method {
        // 扁平 schema：{ threadId, turnId, itemId, delta }
        "item/agentMessage/delta" => {
            let item_id = str_field(params, "itemId");
            let delta = str_field(params, "delta");
            if delta.is_empty() {
                return Vec::new();
            }
            state.text_items.insert(item_id);
            vec![ExternalStreamEvent::TextDelta(delta)]
        }
        // { threadId, turnId, itemId, delta, contentIndex }
        "item/reasoning/textDelta" => {
            let item_id = str_field(params, "itemId");
            let delta = str_field(params, "delta");
            if delta.is_empty() {
                return Vec::new();
            }
            state.reasoning_text_items.insert(item_id);
            vec![ExternalStreamEvent::ThinkingDelta(delta)]
        }
        // { threadId, turnId, itemId, delta, summaryIndex }
        "item/reasoning/summaryTextDelta" => {
            let item_id = str_field(params, "itemId");
            let delta = str_field(params, "delta");
            // 已经有原始思考内容时，摘要就是同一段意思的第二份。
            if delta.is_empty() || state.reasoning_text_items.contains(&item_id) {
                return Vec::new();
            }
            vec![ExternalStreamEvent::ThinkingDelta(delta)]
        }
        "item/started" => item_started(params),
        "item/completed" => item_completed(params, state),
        _ => Vec::new(),
    }
}

/// `item/started`：工具调用开始。
fn item_started(params: &Value) -> Vec<ExternalStreamEvent> {
    let item = &params["item"];
    let id = str_field(item, "id");
    if id.is_empty() {
        return Vec::new();
    }
    match str_field(item, "type").as_str() {
        "commandExecution" => vec![ExternalStreamEvent::ToolCall {
            id,
            name: "exec_command".to_string(),
            input: json!({ "command": str_field(item, "command") }),
        }],
        "fileChange" => vec![ExternalStreamEvent::ToolCall {
            id,
            name: "patch_apply".to_string(),
            input: json!({ "changes": item.get("changes").cloned().unwrap_or(Value::Null) }),
        }],
        "mcpToolCall" => vec![ExternalStreamEvent::ToolCall {
            id,
            name: mcp_tool_name(item),
            input: json!({
                "server": str_field(item, "server"),
                "arguments": item.get("arguments").cloned().unwrap_or(Value::Null),
            }),
        }],
        _ => Vec::new(),
    }
}

/// `item/completed`：工具结果；正文与思考的兜底通道。
fn item_completed(params: &Value, state: &mut TurnState) -> Vec<ExternalStreamEvent> {
    let item = &params["item"];
    let id = str_field(item, "id");
    if id.is_empty() {
        return Vec::new();
    }
    let status = str_field(item, "status");
    let is_error = status == "failed";
    match str_field(item, "type").as_str() {
        "commandExecution" => vec![ExternalStreamEvent::ToolResult {
            id,
            output: str_field(item, "aggregatedOutput"),
            is_error,
        }],
        "fileChange" => {
            let count = item
                .get("changes")
                .and_then(Value::as_array)
                .map(|changes| changes.len())
                .unwrap_or(0);
            vec![ExternalStreamEvent::ToolResult {
                id,
                output: format!("status: {status}；changes: {count} 个文件"),
                is_error,
            }]
        }
        "mcpToolCall" => {
            let mut output = status.clone();
            let message = nested_str(item, &["error", "message"]);
            if !message.is_empty() {
                output.push_str(&format!("\nerror: {message}"));
            }
            vec![ExternalStreamEvent::ToolResult {
                id,
                output,
                is_error,
            }]
        }
        "agentMessage" => {
            // 有流式 delta 时整段文本已经在通道上了，再推一份就是重复。
            if state.text_items.contains(&id) {
                return Vec::new();
            }
            let text = str_field(item, "text");
            if text.is_empty() {
                return Vec::new();
            }
            vec![ExternalStreamEvent::TextDelta(text)]
        }
        "reasoning" => {
            if state.reasoning_text_items.contains(&id) {
                return Vec::new();
            }
            let text = join_strings(item.get("content"))
                + &join_strings(item.get("summary"));
            if text.is_empty() {
                return Vec::new();
            }
            vec![ExternalStreamEvent::ThinkingDelta(text)]
        }
        _ => Vec::new(),
    }
}

fn mcp_tool_name(item: &Value) -> String {
    let tool = str_field(item, "tool");
    if tool.is_empty() {
        "mcp_tool".to_string()
    } else {
        tool
    }
}

fn join_strings(value: Option<&Value>) -> String {
    let Some(items) = value.and_then(Value::as_array) else {
        return String::new();
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("")
}

fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn nested_str(value: &Value, path: &[&str]) -> String {
    let mut current = value;
    for key in path {
        current = current.get(key).unwrap_or(&Value::Null);
    }
    current.as_str().unwrap_or_default().to_string()
}

/// 建线程 / 续线程的参数。
///
/// 模型与思考档位只在明确非空时发：codex 对这两个字段拒绝空字符串，空值应当让它自己的
/// 配置（`config.toml`、账号级模型偏好）继续生效。
///
/// 档位在两个地方形状不同：`thread/start` 与 `thread/resume` 嵌在
/// `config.model_reasoning_effort`，`turn/start` 是顶层 `effort`。这里只负责建线程那一侧，
/// turn 那一侧在调用点单独补。
fn thread_params(cwd: &str, model: Option<&str>, level: Option<&str>) -> Value {
    let mut params = json!({ "cwd": cwd });
    if let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) {
        params["model"] = json!(model);
    }
    if let Some(level) = level.map(str::trim).filter(|value| !value.is_empty()) {
        params["config"] = json!({ "model_reasoning_effort": level });
    }
    params
}

/// 发一条 JSON-RPC 请求，返回它的 id。
async fn send_request(
    process: &mut RunningProcess,
    next_id: &mut u64,
    method: &str,
    params: Value,
) -> Result<u64, ExternalAgentError> {
    let id = *next_id;
    *next_id += 1;
    let frame = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    write_line(process, &frame).await?;
    Ok(id)
}

/// 发一条通知（无 id）。
async fn send_notification(
    process: &mut RunningProcess,
    method: &str,
    params: Value,
) -> Result<(), ExternalAgentError> {
    let frame = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    write_line(process, &frame).await
}

async fn write_line(
    process: &mut RunningProcess,
    frame: &Value,
) -> Result<(), ExternalAgentError> {
    let mut data = serde_json::to_vec(frame)
        .map_err(|err| ExternalAgentError::new(format!("序列化 codex 帧失败: {err}")))?;
    data.push(b'\n');
    process
        .write_stdin(&data)
        .await
        .map_err(|err| ExternalAgentError::new(format!("写入 codex 输入失败: {err}")))
}

/// 有 deadline 就睡到那时，没有就永远 pending（`select!` 需要一条永不就绪的分支）。
async fn sleep_until_opt(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending::<()>().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(value: Value) -> String {
        value.to_string()
    }

    /// 删除会话走的是 `codex archive <id>`：归档而不是真删，rollout 留在
    /// `archived_sessions/`。产品路径里不允许出现 `codex delete --force`。
    #[test]
    fn archive_args_use_the_archive_subcommand() {
        assert_eq!(archive_args("t-1"), vec!["archive".to_string(), "t-1".to_string()]);
        assert!(
            !archive_args("t-1").iter().any(|arg| arg == "delete" || arg == "--force"),
            "产品路径只能归档，不能真删"
        );
    }

    /// 建线程参数只带用户明确选过的东西：没选就不发，让 codex 自己的配置继续生效。
    #[test]
    fn thread_params_carry_model_and_effort_only_when_set() {
        assert_eq!(
            thread_params(".", None, None),
            json!({ "cwd": "." }),
            "两项都没选时只发 cwd"
        );
        assert_eq!(
            thread_params(".", Some("  "), Some("")),
            json!({ "cwd": "." }),
            "空白值不作为覆盖发出去（codex 拒绝空字符串）"
        );

        let selected = thread_params(".", Some("gpt-5-codex"), Some("high"));
        assert_eq!(selected["model"], json!("gpt-5-codex"));
        assert_eq!(
            selected["config"]["model_reasoning_effort"],
            json!("high"),
            "thread/* 的档位嵌在 config 里"
        );
    }

    #[test]
    fn classifies_response_and_notification_and_server_request() {
        let response = parse_frame(r#"{"jsonrpc":"2.0","id":3,"result":{"thread":{"id":"t-1"}}}"#);
        match response {
            Frame::Response { id, result, error } => {
                assert_eq!(id, 3);
                assert_eq!(nested_str(result.as_ref().unwrap(), &["thread", "id"]), "t-1");
                assert!(error.is_none());
            }
            other => panic!("期望 Response，实际 {other:?}"),
        }

        let notification = parse_frame(
            r#"{"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"itemId":"i-1","delta":"你"}}"#,
        );
        match notification {
            Frame::Notification { method, params } => {
                assert_eq!(method, "item/agentMessage/delta");
                assert_eq!(str_field(&params, "delta"), "你");
            }
            other => panic!("期望 Notification，实际 {other:?}"),
        }

        let request = parse_frame(
            r#"{"jsonrpc":"2.0","id":9,"method":"item/commandExecution/requestApproval","params":{}}"#,
        );
        match request {
            Frame::ServerRequest { id, method } => {
                assert_eq!(id, 9);
                assert_eq!(method, "item/commandExecution/requestApproval");
            }
            other => panic!("期望 ServerRequest，实际 {other:?}"),
        }
    }

    #[test]
    fn ignores_non_json_and_empty_lines() {
        assert!(matches!(parse_frame("not json"), Frame::Invalid));
        assert!(matches!(parse_frame("   "), Frame::Invalid));
        assert!(matches!(parse_frame(r#"{"jsonrpc":"2.0"}"#), Frame::Invalid));
    }

    #[test]
    fn agent_message_delta_is_text_and_marks_the_item() {
        let mut state = TurnState::default();
        let params = json!({"threadId":"t","turnId":"r","itemId":"i-1","delta":"你好"});
        let events = notification_events("item/agentMessage/delta", &params, &mut state);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], ExternalStreamEvent::TextDelta(t) if t == "你好"));
        assert!(state.text_items.contains("i-1"));
    }

    #[test]
    fn reasoning_text_delta_is_thinking_and_suppresses_summary() {
        let mut state = TurnState::default();
        let text = json!({"itemId":"r-1","delta":"先想一下","contentIndex":0});
        let events = notification_events("item/reasoning/textDelta", &text, &mut state);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], ExternalStreamEvent::ThinkingDelta(t) if t == "先想一下"));

        // 同一条 item 的 summary 不再重复推一份。
        let summary = json!({"itemId":"r-1","delta":"摘要","summaryIndex":0});
        assert!(
            notification_events("item/reasoning/summaryTextDelta", &summary, &mut state).is_empty(),
            "已有原始思考内容时，摘要不该再推一份"
        );
    }

    #[test]
    fn reasoning_summary_is_thinking_when_no_text_delta_arrived() {
        let mut state = TurnState::default();
        let summary = json!({"itemId":"r-2","delta":"只有摘要","summaryIndex":0});
        let events = notification_events("item/reasoning/summaryTextDelta", &summary, &mut state);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], ExternalStreamEvent::ThinkingDelta(t) if t == "只有摘要"));
    }

    #[test]
    fn command_execution_becomes_tool_call_then_result() {
        let mut state = TurnState::default();
        let started = json!({
            "threadId":"t","turnId":"r",
            "item":{"type":"commandExecution","id":"c-1","command":"ls -la"}
        });
        let events = notification_events("item/started", &started, &mut state);
        match &events[0] {
            ExternalStreamEvent::ToolCall { id, name, input } => {
                assert_eq!(id, "c-1");
                assert_eq!(name, "exec_command");
                assert_eq!(input["command"], "ls -la");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }

        let completed = json!({
            "threadId":"t","turnId":"r",
            "item":{"type":"commandExecution","id":"c-1","aggregatedOutput":"file.txt","status":"completed"}
        });
        let events = notification_events("item/completed", &completed, &mut state);
        match &events[0] {
            ExternalStreamEvent::ToolResult { id, output, is_error } => {
                assert_eq!(id, "c-1");
                assert_eq!(output, "file.txt");
                assert!(!is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    #[test]
    fn failed_command_marks_the_result_as_error() {
        let mut state = TurnState::default();
        let completed = json!({
            "item":{"type":"commandExecution","id":"c-2","aggregatedOutput":"not found","status":"failed"}
        });
        let events = notification_events("item/completed", &completed, &mut state);
        assert!(matches!(
            &events[0],
            ExternalStreamEvent::ToolResult { is_error: true, .. }
        ));
    }

    #[test]
    fn file_change_becomes_patch_apply() {
        let mut state = TurnState::default();
        let started = json!({
            "item":{"type":"fileChange","id":"f-1","changes":[{"path":"a.rs"},{"path":"b.rs"}]}
        });
        match &notification_events("item/started", &started, &mut state)[0] {
            ExternalStreamEvent::ToolCall { name, input, .. } => {
                assert_eq!(name, "patch_apply");
                assert_eq!(input["changes"].as_array().unwrap().len(), 2);
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }

        let completed = json!({
            "item":{"type":"fileChange","id":"f-1","changes":[{"path":"a.rs"},{"path":"b.rs"}],"status":"completed"}
        });
        match &notification_events("item/completed", &completed, &mut state)[0] {
            ExternalStreamEvent::ToolResult { output, is_error, .. } => {
                assert!(output.contains("2 个文件"), "实际 {output}");
                assert!(!is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    #[test]
    fn mcp_tool_call_uses_the_tool_name_and_reports_errors() {
        let mut state = TurnState::default();
        let started = json!({
            "item":{"type":"mcpToolCall","id":"m-1","server":"fs","tool":"read_file",
                    "arguments":{"path":"a.txt"},"status":"inProgress"}
        });
        match &notification_events("item/started", &started, &mut state)[0] {
            ExternalStreamEvent::ToolCall { name, input, .. } => {
                assert_eq!(name, "read_file");
                assert_eq!(input["server"], "fs");
                assert_eq!(input["arguments"]["path"], "a.txt");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }

        let completed = json!({
            "item":{"type":"mcpToolCall","id":"m-1","server":"fs","tool":"read_file",
                    "status":"failed","error":{"message":"权限不足"}}
        });
        match &notification_events("item/completed", &completed, &mut state)[0] {
            ExternalStreamEvent::ToolResult { output, is_error, .. } => {
                assert!(output.contains("权限不足"), "实际 {output}");
                assert!(is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    #[test]
    fn completed_agent_message_falls_back_to_whole_text_without_deltas() {
        let mut state = TurnState::default();
        let completed = json!({
            "item":{"type":"agentMessage","id":"a-1","text":"整段回答"}
        });
        let events = notification_events("item/completed", &completed, &mut state);
        assert!(matches!(&events[0], ExternalStreamEvent::TextDelta(t) if t == "整段回答"));

        // 已经有过 delta 的同一 item 不再推整段。
        let mut state = TurnState::default();
        notification_events(
            "item/agentMessage/delta",
            &json!({"itemId":"a-2","delta":"前半"}),
            &mut state,
        );
        let again = json!({"item":{"type":"agentMessage","id":"a-2","text":"前半后半"}});
        assert!(notification_events("item/completed", &again, &mut state).is_empty());
    }

    #[test]
    fn completed_reasoning_without_deltas_joins_content_and_summary() {
        let mut state = TurnState::default();
        let completed = json!({
            "item":{"type":"reasoning","id":"r-9","content":["想法甲","想法乙"],"summary":["摘要丙"]}
        });
        let events = notification_events("item/completed", &completed, &mut state);
        assert!(matches!(&events[0], ExternalStreamEvent::ThinkingDelta(t) if t == "想法甲想法乙摘要丙"));
    }

    #[test]
    fn unknown_notifications_and_items_produce_nothing() {
        let mut state = TurnState::default();
        assert!(notification_events("thread/started", &json!({}), &mut state).is_empty());
        assert!(notification_events(
            "item/started",
            &json!({"item":{"type":"webSearch","id":"w-1"}}),
            &mut state
        )
        .is_empty());
        assert!(notification_events(
            "item/completed",
            &json!({"item":{"type":"userMessage","id":"u-1"}}),
            &mut state
        )
        .is_empty());
    }

    #[test]
    fn frame_round_trip_keeps_request_id() {
        // 请求 id 由 send_request 递增，这里只验它写出的帧能被自己解析回来。
        let frame = json!({"jsonrpc":"2.0","id":7,"method":"turn/start","params":{"threadId":"t"}});
        match parse_frame(&line(frame)) {
            Frame::ServerRequest { id, method } => {
                // 注意：带 method 的帧一律按对端请求分类——我方请求不会被读回来，
                // 除非对端把我们发的东西原样回显，那种情况按未实现请求回错误帧。
                assert_eq!(id, 7);
                assert_eq!(method, "turn/start");
            }
            other => panic!("期望 ServerRequest，实际 {other:?}"),
        }
    }
}
