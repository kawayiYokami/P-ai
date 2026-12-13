//! pi（`@earendil-works/pi-coding-agent`）适配器（headless JSON 事件流）。
//!
//! 口径来自两处，都在本机核过：本机 pi 0.87.1 的 `pi --help`，以及装在同一份包里的
//! `docs/json.md`、`docs/cli-integration.md`、`docs/message-types.md`（这几份是事件的规范来源，
//! 下面每条判定都指到它们上面）。实跑波形见 [`tests`] 里的原样行。
//!
//! # 为什么是 `--mode json` 而不是 `--mode rpc`
//!
//! 官方 `cli-integration.md` 的模式表把两者分得很清楚：JSON 是「一次调用、事件流、
//! 然后退出」，RPC 是「常驻、双向控制」。我们要的正是前者——PAI 的一次 `run_turn`
//! 就是一条消息一个进程，轮次与队列归调度层，这里不需要中途改模型、也不需要应答
//! 扩展对话框，而 RPC 的那些能力换来的是一条长连接的生命周期要自己管。
//! 实测也印证：往 rpc 的 stdin 写裸文本，它回
//! `{"type":"response","command":"parse","success":false,"error":"… is not valid JSON"}`，
//! 得按它的命令方言说话，与「写一段提示词就有结果」不是一回事。
//!
//! # 提示词走 stdin，不走位置参数
//!
//! 实测：`printf '第一行\n\n第二行 `@not-a-file`\n- 带减号的行' | pi -p --mode json …`
//! 整段只成为**一条**用户消息，多行、行首 `@`、行首 `-` 都不触发特殊语义（`@` 只在位置
//! 参数里才是文件引用，`-` 只在位置参数里才需要 `--` 隔开）。位置参数还要过 Windows
//! 32767 字符的命令行上限——贴一段长日志就会以「启动失败」收场，错误里看不出是长度。
//!
//! 代价是 stdin 必须**写完就关**：实测保持 stdin 打开 5 秒，pi 一行事件都不出；
//! 关掉之后立刻整轮 15 行并退出。它是把 stdin 读到 EOF 才开始跑的。
//!
//! # 续接用 `--session-id`，不用 `--session`
//!
//! `--help` 自己写明 `--session-id <id>` 是「按项目会话 id 精确取用，缺失就创建」；
//! `--session <path|id>` 是「按会话文件或 id 片段挑一条已有的」。实测差别是硬的：
//! 拿一个不存在的 id 走 `--session`，退出码 1、一行事件都不吐；走 `--session-id`
//! 则新建并正常跑完。会话文件被清掉时，前者会让这条对话永远发不出消息。

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessOutcome, ProcessSpec, RunningProcess};

/// pi 的适配器。
pub struct PiClient {
    /// 外部智能体可执行文件。默认 `pi`。
    pub program: String,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
}

impl PiClient {
    pub fn new() -> Self {
        Self {
            program: "pi".to_string(),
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

impl Default for PiClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExternalAgentClient for PiClient {
    async fn run_turn(
        &self,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: build_args(&req),
            env: self.env.clone(),
            cwd: req.cwd.clone(),
        };
        let mut process = RunningProcess::spawn(&spec)?;

        process
            .write_stdin(req.prompt.as_bytes())
            .await
            .map_err(|err| ExternalAgentError::new(format!("写入 pi 提示词失败: {err}")))?;
        // 不是收尾装饰：pi 在 -p 下把 stdin 读到 EOF 才开工，留着不关就永远不出一个字。
        process.close_stdin();

        let mut tally = TurnTally::default();
        loop {
            tokio::select! {
                biased;
                _ = req.cancel.cancelled() => {
                    process.kill_tree();
                    return Ok(ExternalTurnOutput::new(
                        tally.session_id,
                        ExternalStopReason::Cancelled,
                    ));
                }
                line = process.read_line() => {
                    match line {
                        Ok(Some(text)) => {
                            for event in parse_line(&text, &mut tally) {
                                // 接收端关掉不算错误：调用方不要后续事件了。
                                let _ = tx.send(event).await;
                            }
                            if tally.settled {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            process.kill_tree();
                            return Err(ExternalAgentError::new(format!("读取 pi 输出失败: {err}")));
                        }
                    }
                }
            }
        }

        // 收到 `agent_settled` 就不用再等进程了：那是 pi 自己给的收尾标记。
        // 没收到说明对面没跑完（崩溃、被外部杀掉、启动即失败），这时才去问退出码。
        let outcome = if tally.settled {
            None
        } else {
            Some(process.wait().await)
        };
        let stop = stop_after_stream(&tally, outcome);

        process.kill_tree();
        Ok(ExternalTurnOutput::new(tally.session_id, stop))
    }

    /// 这家 CLI 没有会话清理入口；运行时只清 PAI 侧的绑定。
    async fn delete_session(&self, _session_id: &str) -> Result<bool, ExternalAgentError> {
        Ok(false)
    }
}

/// 拼启动参数。
///
/// `-p` 与 `--mode json` 是这一家的入口形态，缺任一个就不是「一次调用回事件流」：
/// 不带 `-p` 会进交互界面，不带 `--mode json` 就只有一句最终文本。
///
/// 模型、思考档位、续接 id 都只在明确非空时才传，让 pi 自己的配置决定其余。
/// 思考档位原样透传：`--help` 写明取值是 `off` / `minimal` / `low` / `medium` /
/// `high` / `xhigh` / `max`，与人格上的档位是同一套词，不需要二次映射。
fn build_args(req: &ExternalTurnRequest) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        "--mode".to_string(),
        "json".to_string(),
    ];
    if let Some(model) = non_empty(&req.model) {
        args.push("--model".to_string());
        args.push(model);
    }
    if let Some(level) = non_empty(&req.thinking_level) {
        args.push("--thinking".to_string());
        args.push(level);
    }
    if let Some(session_id) = non_empty(&req.resume_session_id) {
        args.push("--session-id".to_string());
        args.push(session_id);
    }
    args
}

/// 去掉首尾空白；空串当没写。
///
/// 三处都用它，免得「空白算不算设置过」在三个分支里各有一份口径。
fn non_empty(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

/// 一轮读到现在的账。
#[derive(Default)]
struct TurnTally {
    /// 对面分配或确认的会话 id，下一轮拿它续接。
    session_id: Option<String>,
    /// 最后一条助手消息给出的终局判定。
    ///
    /// 重试是先来一条失败、再来一条成功，后到的必须覆盖先到的，所以这里只留最后一个。
    verdict: Option<ExternalStopReason>,
    /// 收到 `agent_settled`：pi 没有剩余的自动工作了。
    ///
    /// `turn_end` 当不了收尾标记——工具轮里它会出现多次；`agent_end` 也不行，
    /// 官方 `json.md` 明写它之后还可能有重试、溢出恢复与排队工作。
    settled: bool,
}

/// 把一行 JSON 翻译成事件，顺手把会话 id 与终局判定记到账上。
fn parse_line(line: &str, tally: &mut TurnTally) -> Vec<ExternalStreamEvent> {
    let mut events = Vec::new();
    // 非 JSON 行直接跳过：stdout 约定只有 JSONL，但 warning 之类在极少数情况下也可能
    // 混进来，一行解析失败不该把整轮打死。
    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
        return events;
    };

    match value["type"].as_str().unwrap_or("") {
        // JSON 模式的第一行永远是会话头，`id` 就是下一次 `--session-id` 要传的值。
        "session" => {
            if let Some(id) = value["id"].as_str().map(str::trim).filter(|id| !id.is_empty()) {
                tally.session_id = Some(id.to_string());
                events.push(ExternalStreamEvent::SessionId(id.to_string()));
            }
        }
        "message_update" => {
            let event = &value["assistantMessageEvent"];
            match event["type"].as_str().unwrap_or("") {
                "text_delta" => {
                    if let Some(delta) = event["delta"].as_str().filter(|delta| !delta.is_empty()) {
                        events.push(ExternalStreamEvent::TextDelta(delta.to_string()));
                    }
                }
                // 思考增量同样只认 delta：`thinking_end` 带的是同一段内容的完整副本。
                "thinking_delta" => {
                    if let Some(delta) = event["delta"].as_str().filter(|delta| !delta.is_empty()) {
                        events.push(ExternalStreamEvent::ThinkingDelta(delta.to_string()));
                    }
                }
                // 只认 `toolcall_end`。`toolcall_start` 只有 id 与工具名、`toolcall_delta`
                // 是半截 JSON，三个都发就是同一次调用报三遍，历史里会留下三条同 id 的
                // 工具调用；只发 start 又会把参数丢掉。
                "toolcall_end" => {
                    let call = &event["toolCall"];
                    events.push(ExternalStreamEvent::ToolCall {
                        id: call["id"].as_str().unwrap_or("").to_string(),
                        name: call["name"].as_str().unwrap_or("").to_string(),
                        input: call["arguments"].clone(),
                    });
                }
                // `start` / `done` / `error` 是流内部事件，正常轮次会被翻译成
                // `message_start` / `message_end`，这里不重复生产。
                _ => {}
            }
        }
        // 工具执行结束才发结果：`tool_execution_update` 的 `partialResult` 是中间快照，
        // 每收到一条就发一条，界面上会看到同一份输出被重写多次。
        "tool_execution_end" => {
            events.push(ExternalStreamEvent::ToolResult {
                id: value["toolCallId"].as_str().unwrap_or("").to_string(),
                output: tool_result_text(&value["result"]),
                is_error: value["isError"].as_bool().unwrap_or(false),
            });
        }
        // 只认助手消息的收尾。系统消息、用户消息、`toolResult` 消息都不给终局判定——
        // 后者与上面的 `tool_execution_end` 是同一件事，认它会往历史里多写一条结果。
        "message_end" => {
            let message = &value["message"];
            if message["role"].as_str() == Some("assistant") {
                if let Some(verdict) = assistant_verdict(message) {
                    tally.verdict = Some(verdict);
                }
            }
        }
        "agent_settled" => tally.settled = true,
        _ => {}
    }

    events
}

/// 一条助手消息的终局判定。
///
/// 取值域照 `message-types.md` 的 `AssistantMessage.stopReason`：
/// `pending` / `stop` / `length` / `toolUse` / `error` / `aborted` / `deferred`。
///
/// - `error` 是唯一的失败判据。JSON 模式下失败**不会**让退出码非零（`cli-integration.md`
///   原话：a failed or aborted assistant response appears in the event stream but does not
///   by itself produce a nonzero exit status），所以成败只能从事件判。
/// - `aborted` 是对端自己中止了这一轮。我们取消是直接杀进程树，那条路读不到后续行，
///   所以能走到这里的 `aborted` 不是我们干的——按取消收口，界面显示「已停止」而不是一条失败。
/// - `pending` 只属于流式中的 `message_start`；真出现在收尾里就不当作判定，让后面的覆盖它。
/// - 其余（`stop` / `length` / `toolUse` / `deferred`）都算这一轮正常结束。`length` 是被
///   max tokens 截断，正文已经在流里；判成失败会把「拿到半段答案」讲成「执行失败」。
fn assistant_verdict(message: &Value) -> Option<ExternalStopReason> {
    match message["stopReason"].as_str().unwrap_or("") {
        "error" => Some(ExternalStopReason::Failed(failure_reason(message))),
        "aborted" => Some(ExternalStopReason::Cancelled),
        "pending" | "" => None,
        _ => Some(ExternalStopReason::Completed),
    }
}

/// 失败轮的原因。
///
/// pi 把原因放在助手消息的 `errorMessage` 上（实测失败轮原样：
/// `{"role":"assistant","content":[],…,"stopReason":"error","errorMessage":"503: {\"code\":\"model_not_found\"…}"}`）。
/// 重试耗尽后的 `auto_retry_end.finalError` 是同一段话的副本，不必读第二处。
fn failure_reason(message: &Value) -> String {
    if let Some(text) = message["errorMessage"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return text.to_string();
    }
    "pi 报告本轮执行失败".to_string()
}

/// 工具结果里的正文：把 `result.content` 里各 `text` 块按序拼起来。
///
/// 实测 `bash` 的结果是 `{"content":[{"type":"text","text":"hi\n"}],"details":{}}`。
/// 非文本块（图片等）没有能写成字符串的形态，跳过而不是塞占位符——占位符会被当成
/// 工具真的说过这句话。
fn tool_result_text(result: &Value) -> String {
    result["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

/// 流读完之后的终局。
///
/// `outcome` 为 `None` 表示收到了 `agent_settled`，这一轮由 pi 自己收的口，以账上的
/// 判定为准。给了 `Some(..)` 说明对面没给收尾标记，只能用退出码补——但退出码正常
/// **不**等于成功：账上记着失败时不许被「进程正常退出」冲成完成。
fn stop_after_stream(tally: &TurnTally, outcome: Option<ProcessOutcome>) -> ExternalStopReason {
    match outcome {
        Some(ProcessOutcome::Failed(reason)) => ExternalStopReason::Failed(reason),
        Some(ProcessOutcome::Cancelled) => ExternalStopReason::Cancelled,
        Some(ProcessOutcome::Exited) | None => tally
            .verdict
            .clone()
            .unwrap_or(ExternalStopReason::Completed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_request() -> ExternalTurnRequest {
        ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "hi".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        }
    }

    /// 本机实跑的会话头（`pi -p --mode json`，pi 0.87.1）。
    const MEASURED_SESSION: &str = r#"{"type":"session","version":3,"id":"probe-a","timestamp":"2026-12-02T08:01:54.243Z","cwd":"E:\\github\\easy_call_ai\\.pai\\temp"}"#;

    fn feed(lines: &[&str]) -> (TurnTally, Vec<ExternalStreamEvent>) {
        let mut tally = TurnTally::default();
        let mut events = Vec::new();
        for line in lines {
            events.extend(parse_line(line, &mut tally));
        }
        (tally, events)
    }

    /// 启动参数就是这三个：`-p` 进非交互、`--mode json` 换事件流。
    ///
    /// 一条都不许多。顺带钉住「不许出现 acp」——pi 没有 ACP 形态，把它当 `acp` 起
    /// 会把子命令当提示词，或者干脆起不来。
    #[test]
    fn build_args_is_print_json_mode() {
        let args = build_args(&empty_request());
        assert_eq!(
            args,
            ["-p", "--mode", "json"]
                .iter()
                .map(|item| item.to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            !args.iter().any(|arg| arg == "acp" || arg == "--acp"),
            "pi 走 JSON 事件流，argv 里不该出现 acp，实际：{args:?}"
        );
    }

    /// 续接必须走 `--session-id`（缺失就创建），不能走 `--session`（找不到就退出码 1、
    /// 一行事件不吐，实测如此）。这条守卫防的是「两种开关看着都能接 id」的顺手写错。
    #[test]
    fn build_args_resumes_with_session_id_not_session() {
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            resume_session_id: Some("probe-a".to_string()),
            ..empty_request()
        };
        let args = build_args(&req);
        let at = args
            .iter()
            .position(|arg| arg == "--session-id")
            .expect("续接就要带 --session-id");
        assert_eq!(args[at + 1], "probe-a");
        assert!(
            !args.iter().any(|arg| arg == "--session"),
            "不许用 --session：找不到会话时它退出码 1、不给任何事件，实际：{args:?}"
        );
    }

    #[test]
    fn build_args_carries_model_and_thinking_only_when_set() {
        let args = build_args(&empty_request());
        assert!(!args.iter().any(|arg| arg == "--model"));
        assert!(!args.iter().any(|arg| arg == "--thinking"));
        assert!(!args.iter().any(|arg| arg == "--session-id"));

        let selected = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: Some("sensenova-6.8-flash-lite".to_string()),
            thinking_level: Some("high".to_string()),
            resume_session_id: Some("probe-a".to_string()),
            ..empty_request()
        };
        let args = build_args(&selected);
        let model_at = args
            .iter()
            .position(|arg| arg == "--model")
            .expect("选了模型就要带 --model");
        assert_eq!(args[model_at + 1], "sensenova-6.8-flash-lite");
        let thinking_at = args
            .iter()
            .position(|arg| arg == "--thinking")
            .expect("选了档位就要带 --thinking");
        assert_eq!(args[thinking_at + 1], "high");
    }

    /// 空白不是「设置过」：三处都走同一个判据，免得各写一份。
    #[test]
    fn build_args_skips_blank_values() {
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: Some("   ".to_string()),
            thinking_level: Some("".to_string()),
            resume_session_id: Some("\t".to_string()),
            ..empty_request()
        };
        assert_eq!(build_args(&req).len(), 3, "只在明确非空时才追加参数");
    }

    #[test]
    fn session_header_gives_session_id() {
        let (tally, events) = feed(&[MEASURED_SESSION]);
        assert_eq!(tally.session_id.as_deref(), Some("probe-a"));
        assert!(matches!(
            events.first(),
            Some(ExternalStreamEvent::SessionId(id)) if id == "probe-a"
        ));
        assert!(!tally.settled);
    }

    /// 正文与思考都只认 `*_delta`：`text_end` / `thinking_end` 是同一段内容的副本。
    #[test]
    fn maps_text_and_thinking_deltas() {
        let (_, events) = feed(&[
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_start","contentIndex":0}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"输出"}}"#,
            r#"{"type":"message_update","usage":{"input":543,"output":9},"assistantMessageEvent":{"type":"text_end","contentIndex":0,"content":"输出是：hi"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"thinking_delta","contentIndex":1,"delta":"想一下"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"thinking_end","contentIndex":1,"content":"想一下"}}"#,
        ]);
        assert_eq!(events.len(), 2, "只发两条增量，end 不该重复发：{events:?}");
        assert!(matches!(&events[0], ExternalStreamEvent::TextDelta(t) if t == "输出"));
        assert!(matches!(&events[1], ExternalStreamEvent::ThinkingDelta(t) if t == "想一下"));
    }

    /// 工具调用只在 `toolcall_end` 发一次，且带完整参数。
    ///
    /// 本机实测带工具那一轮的原始三段（pi 0.87.1，`bash` 工具）。
    #[test]
    fn maps_tool_call_once_with_complete_arguments() {
        let (_, events) = feed(&[
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"call_v9Tv","toolName":"bash"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"toolcall_delta","contentIndex":0,"delta":"{\"command\":\""}}"#,
            r#"{"type":"message_update","usage":{"input":519,"output":15},"assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"type":"toolCall","id":"call_v9Tv","name":"bash","arguments":{"command":"echo hi"}}}}"#,
        ]);
        assert_eq!(events.len(), 1, "同一次调用只能报一条：{events:?}");
        match &events[0] {
            ExternalStreamEvent::ToolCall { id, name, input } => {
                assert_eq!(id, "call_v9Tv");
                assert_eq!(name, "bash");
                assert_eq!(input["command"], "echo hi");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }
    }

    /// 工具结果取 `tool_execution_end`；中间快照不发，`toolResult` 消息也不发。
    #[test]
    fn maps_tool_result_from_execution_end() {
        let (_, events) = feed(&[
            r#"{"type":"tool_execution_start","toolCallId":"call_v9Tv","toolName":"bash","args":{"command":"echo hi"}}"#,
            r#"{"type":"tool_execution_update","toolCallId":"call_v9Tv","toolName":"bash","args":{"command":"echo hi"},"partialResult":{"content":[]}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"call_v9Tv","toolName":"bash","result":{"content":[{"type":"text","text":"hi\n"}]},"isError":false}"#,
            r#"{"type":"message_start","message":{"role":"toolResult","toolCallId":"call_v9Tv","toolName":"bash","content":[{"type":"text","text":"hi\n"}],"isError":false,"timestamp":1796198414332}}"#,
            r#"{"type":"message_end","message":{"role":"toolResult","toolCallId":"call_v9Tv","toolName":"bash","content":[{"type":"text","text":"hi\n"}],"isError":false,"timestamp":1796198414332}}"#,
        ]);
        assert_eq!(events.len(), 1, "结果只发一条：{events:?}");
        match &events[0] {
            ExternalStreamEvent::ToolResult {
                id,
                output,
                is_error,
            } => {
                assert_eq!(id, "call_v9Tv");
                assert_eq!(output, "hi\n");
                assert!(!is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    /// 失败轮原样（本机实测：给一个不存在的模型）。
    ///
    /// 判据只有一条：`stopReason:"error"`。这时候退出码是 0——所以这条守卫的第二半
    /// 是 [`stop_after_stream`]：流里没收到 `agent_settled`，进程正常退出，终局仍然是失败，
    /// 不许被「进程退出码 0」冲成完成。
    #[test]
    fn failed_round_without_settled_is_not_success() {
        let failure = r#"{"type":"message_end","message":{"role":"assistant","content":[],"api":"openai-completions","provider":"pai-probe","model":"no-such-model","usage":{"input":0,"output":0,"totalTokens":0},"stopReason":"error","timestamp":1796198559933,"errorMessage":"503: {\"code\":\"model_not_found\",\"message\":\"No available channel for model no-such-model under group Codex\"}"}}"#;
        let (tally, events) = feed(&[failure]);

        assert!(events.is_empty(), "失败轮不该产出正文增量");
        assert!(!tally.settled, "没收到 agent_settled");
        match &tally.verdict {
            Some(ExternalStopReason::Failed(reason)) => {
                assert!(
                    reason.contains("model_not_found"),
                    "失败原因要保留对端原文，实际：{reason}"
                );
            }
            other => panic!("stopReason:error 必须判失败，实际：{other:?}"),
        }

        // 进程正常退出也改不了这个判定——这是 JSON 模式最容易写错的一处。
        assert_eq!(
            stop_after_stream(&tally, Some(ProcessOutcome::Exited)),
            tally.verdict.clone().expect("账上有判定")
        );
        assert_ne!(
            stop_after_stream(&tally, Some(ProcessOutcome::Exited)),
            ExternalStopReason::Completed,
            "退出码 0 不等于这一轮答完了"
        );
    }

    /// 正常的纯文本轮：正文 → 助手收尾 → `agent_settled`。
    #[test]
    fn successful_round_settles_as_completed() {
        let (tally, events) = feed(&[
            MEASURED_SESSION,
            r#"{"type":"agent_start"}"#,
            r#"{"type":"turn_start"}"#,
            r#"{"type":"message_start","message":{"role":"assistant","content":[],"api":"openai-completions","provider":"pai-probe","model":"gpt-4","stopReason":"pending"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"一"}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"一"}],"stopReason":"stop"}}"#,
            r#"{"type":"turn_end","message":{"role":"assistant","content":[{"type":"text","text":"一"}],"stopReason":"stop"},"toolResults":[]}"#,
            r#"{"type":"agent_end","messages":[],"willRetry":false}"#,
            r#"{"type":"agent_settled"}"#,
        ]);
        assert!(tally.settled);
        assert_eq!(tally.verdict, Some(ExternalStopReason::Completed));
        assert_eq!(
            stop_after_stream(&tally, None),
            ExternalStopReason::Completed
        );
        assert!(events
            .iter()
            .any(|event| matches!(event, ExternalStreamEvent::TextDelta(text) if text == "一")));
    }

    /// 重试会先来一条失败、再来一条成功：后到的覆盖先到的，不能把整轮记成失败。
    #[test]
    fn retry_overwrites_the_earlier_failure() {
        let (tally, _) = feed(&[
            r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":"529 overloaded"}}"#,
            r#"{"type":"agent_end","messages":[],"willRetry":true}"#,
            r#"{"type":"auto_retry_start","attempt":1,"maxAttempts":3,"delayMs":2000,"errorMessage":"529 overloaded"}"#,
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"好了"}],"stopReason":"stop"}}"#,
            r#"{"type":"agent_settled"}"#,
        ]);
        assert_eq!(tally.verdict, Some(ExternalStopReason::Completed));
        assert!(tally.settled);
    }

    /// `aborted` 是对端自己中止的（我们的取消直接杀进程树，读不到后续行），按取消收口。
    #[test]
    fn aborted_round_reports_cancelled() {
        let (tally, _) = feed(&[
            r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"aborted"}}"#,
        ]);
        assert_eq!(tally.verdict, Some(ExternalStopReason::Cancelled));
    }

    /// 非 JSON 行不该打断这一轮：pi 把诊断写在 stderr，但一行解析失败不能把整轮打死。
    #[test]
    fn ignores_non_json_lines() {
        let (tally, events) = feed(&[
            "Warning: No project session found with id 'probe-d'; creating a new session with that id.",
            "not json at all",
        ]);
        assert!(events.is_empty());
        assert!(tally.session_id.is_none());
        assert!(!tally.settled);
        assert_eq!(
            stop_after_stream(&tally, None),
            ExternalStopReason::Completed
        );
    }
}
