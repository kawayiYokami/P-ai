//! DeepSeek Harness（dsh）适配器。
//!
//! # 它是什么形态
//!
//! dsh 是一个 profile 启动器：`dsh --profile <name> [options] [task...]`。`headless` 这个
//! profile 是「答一个问题就退出」，加 `--json` 时 stdout 变成一行一个的 NDJSON 事件流。
//!
//! 一次 `run_turn`：起进程 → 把任务写进 stdin 并**立刻关掉** → 逐行读事件 → 读到
//! `final` 帧收口 → 限时等它自己退，超时才杀树。
//!
//! # 两条实测出来的硬约束
//!
//! **一、stdin 必须关。** dsh 把 stdin **读到 EOF** 才把读到的内容当成任务开始跑。
//! 实测：写入任务后保持 stdin 打开 4 秒，这 4 秒里一个字节都不输出；4.01s 关掉 stdin，
//! 4.03s `session` 事件立刻出现。所以这不是 claude 那种「stdin 持续喂帧」的通道，
//! 写完不关就是永久挂起。见 [`feed_prompt`]。
//!
//! **二、正文只有 `final.text` 一份。** `text` 事件是「步骤文本」快照，单条上限 8 KiB，
//! 超长会带 `truncated` 标记——正文用它会静默截断，且它是一步一份、不是整轮累积。
//! 而 `final.text` 实测无损、是整轮最终回答（两段 delta 会被拼起来）。所以这里
//! `text` 事件一律不进正文流，只记一条 debug 日志；正文在 `final` 到达时一次性推出。
//!
//! # 步骤级，不是 token 级
//!
//! `text` / `thinking` 都在一个 `assistant/message` 提交时整段吐出，不是逐 token 增量。
//! 界面上看到的是「一步一段」，与 claude 那种 token 流不是一回事。
//!
//! # `--approval-policy never` 是自动拒绝，不是自动放行
//!
//! 语义取自 `@deepseek-ai/dsh-user-approval`：`never` 下一次 ask 都不问，每次审批请求都
//! 确定性 resolve 成 `rejected`，并且对模型明说「不要请求沙箱升级」。**不要**把它读成
//! `--yolo`：需要审批的动作在这里是被拒掉，不是被允许。实测里越界写文件是被沙箱直接
//! 挡回来的（`FS_SANDBOX_DENIED`），文件确实没写出来，那一轮照常继续收口。
//!
//! # 已知的事件词汇（本机 dsh 0.2.2-rc.5 实测）
//!
//! - `session{sessionId,cwd}`：会话 id，存下来供下次 `--session-id` 续接。
//! - `status{phase,turn,step?,reason?,usage?}`：进度帧，不翻译成事件。
//! - `thinking{text}`：思考。
//! - `text{text}`：步骤文本，只记日志（见上）。
//! - `tool_call{callId,tool,input}`：`input` 已解析成 JSON。
//! - `tool_result{callId,status,result,error?}`：`status` 只有 `completed` / `error`；
//!   `error` 只在 error 时出现，形如 `{name,code}`。**有 `callId`，能与调用正确配对。**
//! - `final{sessionId,reason,text}`：终帧。`reason.kind` 实测有 `completed` / `error`，
//!   error 时带 `reason.error{message,code,status?}`。
//! - `error{message}`：整轮级错误（例如续接一个不存在的 session）。
//!
//! 没见过的 `type` 与没见过的字段一律原样丢弃并记 debug 日志，不 panic、不猜。

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessOutcome, ProcessSpec, RunningProcess};

/// 收到 `final` 之后等它自己退出的宽限。
///
/// 不在收到终帧的那一刻杀树：`--session-id` 续接依赖它把 session 落盘，实测里 final 到
/// 退出之间还有几十毫秒在做这件事。到点还没退才强拆，并在日志里留一条——那是它自己的
/// 收尾问题，不是我们该无限等的理由。
const EXIT_GRACE: Duration = Duration::from_secs(3);

/// dsh 的适配器。
pub struct DshClient {
    /// 外部智能体可执行文件。默认 `dsh`。
    pub program: String,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
}

impl DshClient {
    pub fn new() -> Self {
        Self {
            program: "dsh".to_string(),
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

impl Default for DshClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExternalAgentClient for DshClient {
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

        feed_prompt(&mut process, &req.prompt)
            .await
            .map_err(|err| ExternalAgentError::new(format!("写入 dsh 任务失败: {err}")))?;

        let mut turn = TurnState::default();

        loop {
            tokio::select! {
                biased;
                _ = req.cancel.cancelled() => {
                    process.kill_tree();
                    return Ok(ExternalTurnOutput::new(
                        turn.session_id,
                        ExternalStopReason::Cancelled,
                    ));
                }
                line = process.read_line() => {
                    match line {
                        Ok(Some(text)) => {
                            let events = parse_line(&text, &mut turn);
                            for event in events {
                                // 接收端关掉不算错误：调用方不要后续事件了。
                                let _ = tx.send(event).await;
                            }
                            if turn.saw_final {
                                break;
                            }
                        }
                        // stdout 先关不等于这一轮答完了（对端起不来、崩了、被外部杀掉都会先关）。
                        // 退出码与 `reason.kind` 一起判，具体口径见 `resolve_stop`。
                        Ok(None) => {
                            let outcome = process.wait().await;
                            let stop = resolve_stop(&turn, Some(&outcome));
                            process.kill_tree();
                            return Ok(ExternalTurnOutput::new(turn.session_id, stop));
                        }
                        Err(err) => {
                            process.kill_tree();
                            return Err(ExternalAgentError::new(format!("读取 dsh 输出失败: {err}")));
                        }
                    }
                }
            }
        }

        // 收到终帧：先关 stdin（已经关了，这里只是把「不断开输入就不收口」这条契约写明），
        // 再限时等它自己退。等不到就强拆，并靠 final 判终局——不拿被强拆这件事冒充失败。
        process.close_stdin();
        let outcome = tokio::time::timeout(EXIT_GRACE, process.wait()).await;
        let stop = match outcome {
            Ok(outcome) => resolve_stop(&turn, Some(&outcome)),
            Err(_) => {
                log::warn!(
                    target: "p_ai",
                    "dsh 收到结束帧后 {}s 内未退出，已强拆进程树",
                    EXIT_GRACE.as_secs()
                );
                process.kill_tree();
                resolve_stop(&turn, None)
            }
        };
        Ok(ExternalTurnOutput::new(turn.session_id, stop))
    }

    /// 这家 CLI 没有会话清理入口；运行时只清 PAI 侧的绑定。
    async fn delete_session(&self, _session_id: &str) -> Result<bool, ExternalAgentError> {
        Ok(false)
    }
}

/// 拼启动参数。
///
/// 模型与思考档位**不传**：`dsh --profile headless` 没有 `--model` / 档位开关（`--help`
/// 只有 `--json` / `--session-id` / `--permission-mode` / `--approval-policy` / `--add-dir`），
/// 选哪个模型由 profile 自己的配置决定。`ExternalTurnRequest::model` / `thinking_level`
/// 在这一家是空操作，不假装传过去。
///
/// 用显式 `--profile headless` 而不是简写：它自己的 help 里 Usage 就写成
/// `dsh --profile headless [options] [task...]`，显式形态不依赖「profile 名与 app 名同名」
/// 这个巧合。
fn build_args(req: &ExternalTurnRequest) -> Vec<String> {
    let mut args = vec![
        "--profile".to_string(),
        "headless".to_string(),
        "--json".to_string(),
        // 需要审批的动作在这里是自动拒绝，不是自动放行——语义见模块文档。
        "--approval-policy".to_string(),
        "never".to_string(),
    ];
    if let Some(session_id) = req
        .resume_session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        args.push("--session-id".to_string());
        args.push(session_id.to_string());
    }
    // `-` 表示「任务从 stdin 读」，并且必须与别的 task 词分开用——混用是用法错误。
    args.push("-".to_string());
    args
}

/// 把任务写进 stdin 并立刻关掉。
///
/// 关 stdin 不是礼貌性收尾，是开工条件：dsh 读到 EOF 才开始跑（见模块文档的 4 秒实测）。
/// 单拎成一个函数是为了让守卫测试能直接对它下手——删掉 `close_stdin` 那行，测试会挂。
async fn feed_prompt(process: &mut RunningProcess, prompt: &str) -> std::io::Result<()> {
    let mut data = prompt.as_bytes().to_vec();
    data.push(b'\n');
    process.write_stdin(&data).await?;
    process.close_stdin();
    Ok(())
}

/// 一轮里攒下来的收口依据。
#[derive(Default)]
struct TurnState {
    /// 会话 id，供上层存下来续接。
    session_id: Option<String>,
    /// 有没有收到 `final` 终帧。
    saw_final: bool,
    /// `final.reason.kind`。
    final_kind: Option<String>,
    /// `final.reason.error.message`。
    final_error: Option<String>,
    /// 单独一条 `error` 事件的文案。
    error_event: Option<String>,
}

/// 把一行 NDJSON 翻译成事件，并把收口依据记进 `state`。
fn parse_line(line: &str, state: &mut TurnState) -> Vec<ExternalStreamEvent> {
    let mut events = Vec::new();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return events;
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        // 不是 JSON 的行只可能来自垫片或 shell 的杂音，丢掉但留痕。
        log::debug!(target: "p_ai", "dsh 输出不是 JSON 行，已丢弃: {trimmed}");
        return events;
    };

    match value["type"].as_str().unwrap_or("") {
        "session" => {
            if let Some(id) = non_empty(&value["sessionId"]) {
                state.session_id = Some(id.to_string());
                events.push(ExternalStreamEvent::SessionId(id.to_string()));
            }
        }
        "thinking" => {
            if let Some(text) = non_empty(&value["text"]) {
                events.push(ExternalStreamEvent::ThinkingDelta(text.to_string()));
            }
        }
        // 步骤文本：不进正文流（8 KiB 上限 + 一步一份，见模块文档）。
        "text" => {
            let chars = value["text"].as_str().map_or(0, |text| text.chars().count());
            log::debug!(target: "p_ai", "dsh 步骤文本 {chars} 字（不进正文，正文取 final.text）");
        }
        "tool_call" => {
            let id = value["callId"].as_str().unwrap_or("").trim();
            let name = value["tool"].as_str().unwrap_or("").trim();
            if id.is_empty() || name.is_empty() {
                log::warn!(
                    target: "p_ai",
                    "dsh 工具调用缺少 callId 或工具名，已丢弃: {trimmed}"
                );
            } else {
                events.push(ExternalStreamEvent::ToolCall {
                    id: id.to_string(),
                    name: name.to_string(),
                    input: value["input"].clone(),
                });
            }
        }
        "tool_result" => {
            let id = value["callId"].as_str().unwrap_or("").trim();
            if id.is_empty() {
                log::warn!(target: "p_ai", "dsh 工具结果缺少 callId，已丢弃: {trimmed}");
            } else {
                events.push(ExternalStreamEvent::ToolResult {
                    id: id.to_string(),
                    output: value["result"].as_str().unwrap_or("").to_string(),
                    // 实测 `status` 只有 `completed` / `error` 两个取值。
                    is_error: value["status"].as_str() == Some("error"),
                });
            }
        }
        "final" => {
            state.saw_final = true;
            if let Some(id) = non_empty(&value["sessionId"]) {
                if state.session_id.as_deref() != Some(id) {
                    state.session_id = Some(id.to_string());
                    events.push(ExternalStreamEvent::SessionId(id.to_string()));
                }
            }
            state.final_kind = value["reason"]["kind"].as_str().map(str::to_string);
            state.final_error = non_empty(&value["reason"]["error"]["message"]).map(str::to_string);
            // 正文只有这一份：整轮最终回答，一次性推出。
            if let Some(text) = value["text"].as_str() {
                if !text.trim().is_empty() {
                    events.push(ExternalStreamEvent::TextDelta(text.to_string()));
                }
            }
        }
        "error" => {
            let message = value["message"]
                .as_str()
                .unwrap_or("dsh 报错但没给文案")
                .to_string();
            log::warn!(target: "p_ai", "dsh 报告错误: {message}");
            state.error_event = Some(message);
        }
        // 进度帧：不翻译成事件。终局依据取 `final`，不拿 `turn_end` 的 reason 冒充终帧——
        // 它只是「这一步的 turn 结束了」，`final` 才是整轮的结论。
        "status" => {}
        other => {
            log::debug!(target: "p_ai", "dsh 输出未确认的事件类型 {other}，已丢弃: {trimmed}");
        }
    }

    events
}

/// 取一个非空字符串字段；空串当没给。
fn non_empty(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// 收口判定：`reason.kind` 与进程退出码一起看。
///
/// `outcome` 为 `None` 表示「收到终帧后等不到它自己退出、已经强拆」，此时不拿退出码判，
/// 只看终帧——强拆是我们等不及，不是它的结论。
///
/// 关键一条：**退出码 0 但没有 `final` 必须判失败**。stdout 先关只说明它不再说话了，
/// 不说明它说完了；把「没说结论」记成成功，就是拿一个没被验证过的绿灯当交付。
fn resolve_stop(state: &TurnState, outcome: Option<&ProcessOutcome>) -> ExternalStopReason {
    if let Some(ProcessOutcome::Cancelled) = outcome {
        return ExternalStopReason::Cancelled;
    }

    if !state.saw_final {
        return ExternalStopReason::Failed(no_final_reason(state, outcome));
    }

    match state.final_kind.as_deref() {
        Some("completed") => match outcome {
            // 报告完成却异常退出：两侧矛盾，按失败处理，不挑好听的那一侧。
            Some(ProcessOutcome::Failed(reason)) => {
                ExternalStopReason::Failed(format!("dsh 报告 completed 但进程异常退出：{reason}"))
            }
            _ => ExternalStopReason::Completed,
        },
        Some("error") => ExternalStopReason::Failed(failure_text(state)),
        // 除 completed / error 外的取值未实测：不猜它是不是成功，照失败处理并留日志。
        Some(other) => {
            log::warn!(target: "p_ai", "dsh 给出了未确认的结束原因 kind={other}，按失败处理");
            ExternalStopReason::Failed(format!("dsh 给出了未确认的结束原因：{other}"))
        }
        None => ExternalStopReason::Failed("dsh 的结束帧没有给出原因".to_string()),
    }
}

/// `reason.kind = error` 时的文案：优先终帧里的 message，其次单独一条 error 事件。
fn failure_text(state: &TurnState) -> String {
    state
        .final_error
        .clone()
        .or_else(|| state.error_event.clone())
        .unwrap_or_else(|| "dsh 报告执行失败".to_string())
}

/// 没有终帧时的失败文案：把退出码/异常和单独一条 error 事件都带上，别只剩一句「失败了」。
fn no_final_reason(state: &TurnState, outcome: Option<&ProcessOutcome>) -> String {
    let detail = match outcome {
        Some(ProcessOutcome::Exited) => "退出码 0".to_string(),
        Some(ProcessOutcome::Failed(reason)) => reason.clone(),
        Some(ProcessOutcome::Cancelled) => "已取消".to_string(),
        None => format!("{}s 内未退出、已强拆", EXIT_GRACE.as_secs()),
    };
    match &state.error_event {
        Some(message) => format!("dsh 没有给出结束帧就结束（{detail}）：{message}"),
        None => format!("dsh 没有给出结束帧就结束（{detail}）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(resume: Option<&str>) -> ExternalTurnRequest {
        ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "你好".to_string(),
            cwd: ".".to_string(),
            resume_session_id: resume.map(str::to_string),
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        }
    }

    #[test]
    fn args_carry_json_and_approval_policy_never() {
        let args = build_args(&request(None));
        assert_eq!(
            args,
            vec![
                "--profile",
                "headless",
                "--json",
                "--approval-policy",
                "never",
                "-"
            ]
        );
        // `--json` 要是真 flag：少了它 stdout 是纯文本，一行都解析不出来。
        assert!(args.iter().any(|arg| arg == "--json"));
        // `-` 必须留在最后且唯一——与别的 task 词混用是用法错误。
        assert_eq!(args.last().map(String::as_str), Some("-"));
        assert_eq!(args.iter().filter(|arg| *arg == "-").count(), 1);
    }

    #[test]
    fn args_put_session_id_before_the_stdin_marker() {
        let args = build_args(&request(Some("session-abc")));
        let position = args
            .iter()
            .position(|arg| arg == "--session-id")
            .expect("续接必须带 --session-id");
        assert_eq!(args.get(position + 1).map(String::as_str), Some("session-abc"));
        assert_eq!(args.last().map(String::as_str), Some("-"));
    }

    #[test]
    fn blank_session_id_is_not_sent_as_an_option_operand() {
        // 空 id 发出去会变成「--session-id 后面跟 -」，把 stdin 标记当成了 id。
        let args = build_args(&request(Some("   ")));
        assert!(!args.iter().any(|arg| arg == "--session-id"));
    }

    #[tokio::test]
    async fn prompt_goes_to_stdin_and_stdin_is_closed_so_the_run_can_start() {
        // 真起一个「读 stdin 到 EOF 再回显」的程序：它退得出来且回显了内容，
        // 才说明 stdin 既被关了、内容也真的进去了。不关的话这个测试会挂到超时——
        // 那正是 dsh 的挂法。
        //
        // Windows 侧不能用 `cmd /c type`：`type` 不带文件参数不读 stdin，直接报
        // 「The syntax of the command is incorrect」并以 1 退出（实测），回显永远为空。
        // `more` 会把 stdin 原样搬到 stdout，实测 exit 0、内容逐行回显。
        #[cfg(windows)]
        let spec = ProcessSpec {
            program: "cmd".to_string(),
            args: vec!["/c".to_string(), "more".to_string()],
            env: Vec::new(),
            cwd: ".".to_string(),
        };
        #[cfg(unix)]
        let spec = ProcessSpec {
            program: "cat".to_string(),
            args: Vec::new(),
            env: Vec::new(),
            cwd: ".".to_string(),
        };

        let (collected, outcome) = tokio::time::timeout(Duration::from_secs(30), async move {
            let mut process = RunningProcess::spawn(&spec).expect("起回显程序");
            feed_prompt(&mut process, "dsh-stdin-probe")
                .await
                .expect("写任务");
            let mut collected = String::new();
            while let Ok(Some(line)) = process.read_line().await {
                collected.push_str(&line);
            }
            let outcome = process.wait().await;
            process.kill_tree();
            (collected, outcome)
        })
        .await
        .expect("stdin 没关的话这里会等不到 EOF，直接判失败");

        assert!(
            collected.contains("dsh-stdin-probe"),
            "回显里应看到写进去的任务，实际 {collected:?}"
        );
        assert_eq!(outcome, ProcessOutcome::Exited);
    }

    #[test]
    fn completed_final_with_clean_exit_is_completed() {
        let mut state = TurnState::default();
        parse_line(
            r#"{"type":"final","sessionId":"s1","reason":{"kind":"completed"},"text":"答完了"}"#,
            &mut state,
        );
        assert_eq!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Completed
        );
    }

    #[test]
    fn exit_code_zero_without_a_final_frame_is_a_failure() {
        // stdout 关掉不等于答完：没有终帧就是没有结论，不能记成功。
        let state = TurnState::default();
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(message) if message.contains("没有给出结束帧")
        ));
    }

    #[test]
    fn error_final_is_a_failure_carrying_its_message() {
        let mut state = TurnState::default();
        parse_line(
            r#"{"type":"final","sessionId":"s1","reason":{"kind":"error","error":{"message":"no API key","code":"AUTH"}},"text":""}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Failed("进程退出码 1".to_string()))),
            ExternalStopReason::Failed(message) if message == "no API key"
        ));
    }

    #[test]
    fn unknown_reason_kind_is_treated_as_failure() {
        let mut state = TurnState::default();
        parse_line(
            r#"{"type":"final","sessionId":"s1","reason":{"kind":"something_new"},"text":"x"}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(message) if message.contains("something_new")
        ));
    }

    #[test]
    fn completed_final_with_nonzero_exit_is_a_failure() {
        let mut state = TurnState::default();
        parse_line(
            r#"{"type":"final","sessionId":"s1","reason":{"kind":"completed"},"text":"x"}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Failed("进程退出码 2".to_string()))),
            ExternalStopReason::Failed(_)
        ));
    }

    #[test]
    fn final_body_is_pushed_once_and_step_text_is_not() {
        let mut state = TurnState::default();
        let step = parse_line(r#"{"type":"text","text":"第一步"}"#, &mut state);
        assert!(step.is_empty(), "步骤文本不进正文流");
        let final_frame = parse_line(
            r#"{"type":"final","sessionId":"s1","reason":{"kind":"completed"},"text":"整轮回答"}"#,
            &mut state,
        );
        let bodies: Vec<&str> = final_frame
            .iter()
            .filter_map(|event| match event {
                ExternalStreamEvent::TextDelta(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(bodies, vec!["整轮回答"]);
        assert!(state.saw_final);
    }

    #[test]
    fn tool_call_and_result_pair_up_by_call_id() {
        let mut state = TurnState::default();
        let call = parse_line(
            r#"{"type":"tool_call","callId":"c1","tool":"read","input":{"file_path":"a.md"}}"#,
            &mut state,
        );
        assert!(matches!(
            call.first(),
            Some(ExternalStreamEvent::ToolCall { id, name, input })
                if id == "c1" && name == "read" && input["file_path"] == "a.md"
        ));

        let ok = parse_line(
            r#"{"type":"tool_result","callId":"c1","status":"completed","result":"内容"}"#,
            &mut state,
        );
        assert!(matches!(
            ok.first(),
            Some(ExternalStreamEvent::ToolResult { id, output, is_error })
                if id == "c1" && output == "内容" && !*is_error
        ));

        let denied = parse_line(
            r#"{"type":"tool_result","callId":"c1","status":"error","result":"denied","error":{"name":"FsError","code":"FS_SANDBOX_DENIED"}}"#,
            &mut state,
        );
        assert!(matches!(
            denied.first(),
            Some(ExternalStreamEvent::ToolResult { is_error: true, .. })
        ));
    }

    #[test]
    fn unknown_event_types_are_dropped_without_panicking() {
        let mut state = TurnState::default();
        assert!(parse_line(r#"{"type":"hologram","payload":{}}"#, &mut state).is_empty());
        assert!(parse_line("not json at all", &mut state).is_empty());
        assert!(parse_line("", &mut state).is_empty());
        assert!(!state.saw_final);
    }

    #[test]
    fn session_event_yields_the_resume_id() {
        let mut state = TurnState::default();
        let events = parse_line(
            r#"{"type":"session","sessionId":"session-1","cwd":"C:\\tmp"}"#,
            &mut state,
        );
        assert!(matches!(
            events.first(),
            Some(ExternalStreamEvent::SessionId(id)) if id == "session-1"
        ));
        assert_eq!(state.session_id.as_deref(), Some("session-1"));
    }
}
