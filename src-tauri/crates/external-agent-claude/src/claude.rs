//! Claude Code 适配器。
//!
//! 参数与事件字段来自 Claude Code 的 stream-json 无头模式：
//! `--print --output-format stream-json --input-format stream-json`。
//!
//! 一次 `run_turn`：起进程 → 写一条 user 帧 → 逐行读 → 读到 `type == "result"` 收尾。
//! 续接靠 `--resume <session_id>`，会话存在 Claude 自己那边，进程关掉不影响下次续接。

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessOutcome, ProcessSpec, RunningProcess};

/// Claude Code 的适配器。
pub struct ClaudeClient {
    /// 外部智能体可执行文件。默认 `claude`。
    pub program: String,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
}

impl ClaudeClient {
    pub fn new() -> Self {
        Self {
            program: "claude".to_string(),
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

impl Default for ClaudeClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExternalAgentClient for ClaudeClient {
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

        let input = build_input(&req.prompt);
        process
            .write_stdin(&input)
            .await
            .map_err(|err| ExternalAgentError::new(format!("写入 claude 输入失败: {err}")))?;

        let mut session_id: Option<String> = None;
        let mut stop = ExternalStopReason::Completed;
        // 是否收到过对端自己给出的终帧（`type == "result"`）。只有它才算「这一轮有结论」。
        let mut saw_final_frame = false;

        loop {
            tokio::select! {
                biased;
                _ = req.cancel.cancelled() => {
                    process.kill_tree();
                    return Ok(ExternalTurnOutput::new(session_id, ExternalStopReason::Cancelled));
                }
                line = process.read_line() => {
                    match line {
                        Ok(Some(text)) => {
                            let parsed = parse_line(&text, &mut session_id);
                            for event in parsed.events {
                                // 接收端关掉不算错误：调用方不要后续事件了。
                                let _ = tx.send(event).await;
                            }
                            if let Some(reason) = parsed.finished {
                                stop = reason;
                                saw_final_frame = true;
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            process.kill_tree();
                            return Err(ExternalAgentError::new(format!("读取 claude 输出失败: {err}")));
                        }
                    }
                }
            }
        }

        // stdout 先关不等于这一轮答完了：对端起不来、崩溃、被外部杀掉，都会先关掉输出。
        // 只有「没收到终帧」时才去问进程自己的退出码——收到终帧说明对端已经收口，
        // 此时再等退出等于白等一个可能不来的结束。
        if !saw_final_frame {
            stop = match process.wait().await {
                // 退出码为 0 却没吐终帧：对端确实什么都没说，保持原判定交给上层兜底。
                ProcessOutcome::Exited => stop,
                ProcessOutcome::Failed(reason) => ExternalStopReason::Failed(reason),
                ProcessOutcome::Cancelled => ExternalStopReason::Cancelled,
            };
        }

        process.kill_tree();
        Ok(ExternalTurnOutput::new(session_id, stop))
    }

    /// 这家 CLI 没有会话清理入口；运行时只清 PAI 侧的绑定。
    async fn delete_session(&self, _session_id: &str) -> Result<bool, ExternalAgentError> {
        Ok(false)
    }
}

/// 拼启动参数。续接时补 `--resume`。
///
/// 模型与档位在这一层就交给外部智能体：`--model` / `--effort` 只在明确非空时传，
/// 空值一律不发，让外部智能体自己的默认配置（账号偏好、settings.json）继续生效。
/// 不做探测、不做重试：取值是否被接受由外部智能体自己判，档位可选值由人格配置那侧收敛。
fn build_args(req: &ExternalTurnRequest) -> Vec<String> {
    let mut args = vec![
        "--print".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--verbose".to_string(),
        // 不注入工具、不需要人工批准：外部智能体只用它自己的能力。
        "--dangerously-skip-permissions".to_string(),
    ];
    let trimmed = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    if let Some(model) = trimmed(&req.model) {
        args.push("--model".to_string());
        args.push(model);
    }
    // 档位紧跟在模型后面：同一行日志里读得出「哪一家模型、几档思考」。
    if let Some(level) = trimmed(&req.thinking_level) {
        args.push("--effort".to_string());
        args.push(level);
    }
    if let Some(session_id) = &req.resume_session_id {
        if !session_id.is_empty() {
            args.push("--resume".to_string());
            args.push(session_id.clone());
        }
    }
    args
}

/// 一条 user 帧（换行结尾）。
fn build_input(prompt: &str) -> Vec<u8> {
    let frame = json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": [{ "type": "text", "text": prompt }],
        },
    });
    let mut data = serde_json::to_vec(&frame).unwrap_or_default();
    data.push(b'\n');
    data
}

/// 一行解析出来的东西。
#[derive(Default)]
struct LineParse {
    events: Vec<ExternalStreamEvent>,
    finished: Option<ExternalStopReason>,
}

/// 把一行 stream-json 翻译成事件。
fn parse_line(line: &str, session_id: &mut Option<String>) -> LineParse {
    let mut out = LineParse::default();
    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
        return out;
    };

    match value["type"].as_str().unwrap_or("") {
        "system" => {
            if let Some(id) = value["session_id"].as_str() {
                if !id.is_empty() {
                    *session_id = Some(id.to_string());
                    out.events
                        .push(ExternalStreamEvent::SessionId(id.to_string()));
                }
            }
        }
        "assistant" => {
            if let Some(blocks) = value["message"]["content"].as_array() {
                for block in blocks {
                    match block["type"].as_str().unwrap_or("") {
                        "text" => {
                            if let Some(text) = block["text"].as_str() {
                                if !text.is_empty() {
                                    out.events
                                        .push(ExternalStreamEvent::TextDelta(text.to_string()));
                                }
                            }
                        }
                        "thinking" => {
                            if let Some(text) = block["thinking"].as_str() {
                                if !text.is_empty() {
                                    out.events
                                        .push(ExternalStreamEvent::ThinkingDelta(text.to_string()));
                                }
                            }
                        }
                        "tool_use" => {
                            out.events.push(ExternalStreamEvent::ToolCall {
                                id: block["id"].as_str().unwrap_or("").to_string(),
                                name: block["name"].as_str().unwrap_or("").to_string(),
                                input: block["input"].clone(),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        "user" => {
            if let Some(blocks) = value["message"]["content"].as_array() {
                for block in blocks {
                    if block["type"].as_str() == Some("tool_result") {
                        out.events.push(ExternalStreamEvent::ToolResult {
                            id: block["tool_use_id"].as_str().unwrap_or("").to_string(),
                            output: content_to_text(&block["content"]),
                            is_error: block["is_error"].as_bool().unwrap_or(false),
                        });
                    }
                }
            }
        }
        "result" => {
            if let Some(id) = value["session_id"].as_str() {
                if !id.is_empty() {
                    *session_id = Some(id.to_string());
                    out.events
                        .push(ExternalStreamEvent::SessionId(id.to_string()));
                }
            }
            let is_error = value["is_error"].as_bool().unwrap_or(false);
            out.finished = Some(if is_error {
                ExternalStopReason::Failed(failure_reason(&value))
            } else {
                ExternalStopReason::Completed
            });
        }
        _ => {}
    }

    out
}

/// 终帧里的失败原因。
///
/// claude 把原因放在 `result` 字符串里；codebuddy 同一个字段不给，改放在 `errors`
/// 数组里——实测未登录时终帧是
/// `{"type":"result","subtype":"error_during_execution","is_error":true,
///   "errors":["Authentication required. Please use /login command ..."]}`。
/// 只认 `result` 会把真实原因换成一句笼统文案，界面上就只剩「失败了」，看不出是没登录。
fn failure_reason(value: &Value) -> String {
    if let Some(text) = value["result"].as_str() {
        if !text.is_empty() {
            return text.to_string();
        }
    }
    if let Some(text) = value["errors"]
        .as_array()
        .and_then(|items| items.first())
        .and_then(Value::as_str)
    {
        if !text.is_empty() {
            return text.to_string();
        }
    }
    "外部智能体报告执行失败".to_string()
}

/// 工具结果的 `content` 可能是字符串，也可能是内容块数组。
fn content_to_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    if let Some(blocks) = content.as_array() {
        let mut out = String::new();
        for block in blocks {
            if let Some(text) = block["text"].as_str() {
                out.push_str(text);
            } else if let Some(text) = block.as_str() {
                out.push_str(text);
            }
        }
        return out;
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// claude 没有会话清理入口：`delete_session` 如实回 `Ok(false)`，不当失败处理。
    #[tokio::test]
    async fn delete_session_reports_unsupported_instead_of_failing() {
        let client = ClaudeClient::new();
        assert_eq!(client.delete_session("ses-1").await.ok(), Some(false));
    }

    #[test]
    fn parses_system_session_id() {
        let mut session = None;
        let parsed = parse_line(r#"{"type":"system","session_id":"ses-1"}"#, &mut session);
        assert_eq!(session.as_deref(), Some("ses-1"));
        assert!(matches!(
            parsed.events.first(),
            Some(ExternalStreamEvent::SessionId(id)) if id == "ses-1"
        ));
        assert!(parsed.finished.is_none());
    }

    #[test]
    fn parses_assistant_text_thinking_and_tool_use() {
        let mut session = None;
        let line = r#"{"type":"assistant","message":{"role":"assistant","content":[
            {"type":"text","text":"你好"},
            {"type":"thinking","thinking":"想一下"},
            {"type":"tool_use","id":"call-1","name":"Bash","input":{"command":"pwd"}}
        ]}}"#;
        let parsed = parse_line(line, &mut session);
        assert_eq!(parsed.events.len(), 3);
        assert!(matches!(&parsed.events[0], ExternalStreamEvent::TextDelta(t) if t == "你好"));
        assert!(matches!(&parsed.events[1], ExternalStreamEvent::ThinkingDelta(t) if t == "想一下"));
        match &parsed.events[2] {
            ExternalStreamEvent::ToolCall { id, name, input } => {
                assert_eq!(id, "call-1");
                assert_eq!(name, "Bash");
                assert_eq!(input["command"], "pwd");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }
    }

    #[test]
    fn parses_tool_result() {
        let mut session = None;
        let line = r#"{"type":"user","message":{"role":"user","content":[
            {"type":"tool_result","tool_use_id":"call-1","content":"/home","is_error":false}
        ]}}"#;
        let parsed = parse_line(line, &mut session);
        match &parsed.events[0] {
            ExternalStreamEvent::ToolResult { id, output, is_error } => {
                assert_eq!(id, "call-1");
                assert_eq!(output, "/home");
                assert!(!is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    #[test]
    fn parses_result_success_and_failure() {
        let mut session = None;
        let ok = parse_line(
            r#"{"type":"result","subtype":"success","is_error":false,"session_id":"ses-2","result":"done"}"#,
            &mut session,
        );
        assert_eq!(ok.finished, Some(ExternalStopReason::Completed));

        let mut session = None;
        let bad = parse_line(
            r#"{"type":"result","subtype":"error","is_error":true,"session_id":"ses-3","result":"boom"}"#,
            &mut session,
        );
        assert_eq!(
            bad.finished,
            Some(ExternalStopReason::Failed("boom".to_string()))
        );
    }

    /// codebuddy 的错误终帧把原因放在 `errors` 数组里，不在 `result`。
    ///
    /// 这一行是实测原始输出（本机未登录时跑 codebuddy 得到的），照抄当样本。只认
    /// `result` 会把原因换成一句笼统文案，界面上就只剩「失败了」，看不出是没登录。
    #[test]
    fn parses_codebuddy_error_reason_from_errors_array() {
        let mut session = None;
        let line = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"ses-9","errors":["Authentication required. Please use /login command to sign in to your account"]}"#;
        let parsed = parse_line(line, &mut session);
        assert_eq!(
            parsed.finished,
            Some(ExternalStopReason::Failed(
                "Authentication required. Please use /login command to sign in to your account"
                    .to_string()
            ))
        );
    }

    #[test]
    fn ignores_unknown_lines() {
        let mut session = None;
        let parsed = parse_line("not json at all", &mut session);
        assert!(parsed.events.is_empty());
        assert!(parsed.finished.is_none());
    }

    /// 基础 argv 就是这一组：一个字都不许多、不许少。
    ///
    /// codebuddy 与 claude 共用这个函数（见 `external_turn.rs` 的 `external_cli_target`），
    /// 所以这条同时是两家的守卫。`--output-format stream-json` 与
    /// `--input-format stream-json` 是双向流的前提，去掉任何一个，PAI 写进去的 user 帧
    /// 就不再被当成流式输入；`--print` 非交互、`--dangerously-skip-permissions` 不弹
    /// 权限确认，缺一样都会把这一轮挂死。这组开关逐条对着 `codebuddy --help` 核过。
    #[test]
    fn build_args_is_the_stream_json_pair() {
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "hi".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        assert_eq!(
            build_args(&req),
            [
                "--print",
                "--output-format",
                "stream-json",
                "--input-format",
                "stream-json",
                "--verbose",
                "--dangerously-skip-permissions",
            ]
            .iter()
            .map(|item| item.to_string())
            .collect::<Vec<_>>()
        );
    }

    #[test]
    fn build_args_carries_model_and_effort_only_when_set() {
        let base = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "hi".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        // 都没选：命令行里不该出现这两个开关，外部智能体自己的配置继续生效。
        let args = build_args(&base);
        assert!(!args.iter().any(|arg| arg == "--model"));
        assert!(!args.iter().any(|arg| arg == "--effort"));

        let selected = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: Some("claude-sonnet-4-5".to_string()),
            thinking_level: Some("high".to_string()),
            ..base
        };
        let args = build_args(&selected);
        let model_at = args
            .iter()
            .position(|arg| arg == "--model")
            .expect("选了模型就要带 --model");
        assert_eq!(args[model_at + 1], "claude-sonnet-4-5");
        let effort_at = args
            .iter()
            .position(|arg| arg == "--effort")
            .expect("选了档位就要带 --effort");
        assert_eq!(args[effort_at + 1], "high");
        assert_eq!(effort_at, model_at + 2, "档位紧跟模型");
    }

    #[test]
    fn build_args_skips_blank_model_and_effort() {
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "hi".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: Some("   ".to_string()),
            thinking_level: Some(String::new()),
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        let args = build_args(&req);
        assert!(!args.iter().any(|arg| arg == "--model"), "空白模型不许发");
        assert!(!args.iter().any(|arg| arg == "--effort"), "空档位不许发");
    }

    #[test]
    fn build_args_appends_resume_only_when_present() {
        let base = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "hi".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        assert!(!build_args(&base).iter().any(|arg| arg == "--resume"));

        let resumed = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            resume_session_id: Some("ses-9".to_string()),
            ..base
        };
        let args = build_args(&resumed);
        let position = args.iter().position(|arg| arg == "--resume").unwrap();
        assert_eq!(args[position + 1], "ses-9");
    }

    /// 对端起得来、却不吐终帧就退出，且退出码非 0 时，必须判失败。
    ///
    /// 这条守卫防的是：stdout 一关就当成「答完了、什么都没说」。那样秒退或崩溃的
    /// 外部智能体会变成一条空回复的成功，委托被记成 completed，根会话回「已处理完成」。
    #[cfg(windows)]
    #[tokio::test]
    async fn failed_when_cli_exits_without_final_frame() {
        let dir = std::env::temp_dir().join(format!("pai-ext-agent-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let script = dir.join("exit3.cmd");
        std::fs::write(&script, "@echo off\r\nping -n 3 127.0.0.1 > nul\r\nexit /b 3\r\n")
            .expect("写夹具脚本");

        let client = ClaudeClient {
            program: script.to_string_lossy().to_string(),
            env: Vec::new(),
        };
        let (tx, mut rx) = mpsc::channel(8);
        // 事件没人收会把发送端卡住，这里只管排空。
        let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
        let result = client
            .run_turn(
                ExternalTurnRequest {
                    mcp_servers: Vec::new(),
                    prompt: "你好".to_string(),
                    cwd: dir.to_string_lossy().to_string(),
                    resume_session_id: None,
                    model: None,
                    thinking_level: None,
                    cancel: tokio_util::sync::CancellationToken::new(),
                },
                tx,
            )
            .await;
        let _ = drain.await;
        let _ = std::fs::remove_dir_all(&dir);

        let output = result.expect("进程起得来，run_turn 本身应当返回 Ok");
        match output.stop_reason {
            ExternalStopReason::Failed(reason) => {
                assert!(reason.contains('3'), "失败原因要带上退出码，实际：{reason}");
            }
            other => panic!("非 0 退出且没有终帧应判失败，实际：{other:?}"),
        }
    }
}
