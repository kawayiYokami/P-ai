//! GitHub Copilot CLI 适配器。
//!
//! # 形态
//!
//! `copilot --output-format json --allow-all --no-ask-user` 在 stdin 被管道接管、且
//! 不带 `-p` 时进入非交互模式：**整段 stdin 就是 prompt**，跑完在 stdout 吐 NDJSON。
//! 一次 `run_turn`：起进程 → 写 prompt 进 stdin 并关掉 → 逐行读事件 → 读到 `result`
//! 收口 → 限时等退出。
//!
//! # prompt 必须走 stdin，不能上 argv
//!
//! 两个硬上限：Linux 的 `MAX_ARG_STRLEN`（131072 字节）会让长 prompt 在 fork/exec 阶段
//! 直接 `E2BIG`；Windows 的 `CreateProcessW` 命令行上限 32767 字符。把 prompt 塞 argv
//! 意味着「长一点的对话就跑不起来」。所以 argv 里只有开关、模型与续接 id。
//!
//! # 正文口径：只取最后一条非空的 `assistant.message.content`
//!
//! 这条与 claude 那套不同，值得写清：
//!
//! - `assistant.message_delta` 是流式增量，但**不进正文**。PAI 侧正文是所有 `TextDelta`
//!   的拼接，而 copilot 一个带工具的 run 会有多轮 `assistant.message`（先叙述、再调工具、
//!   最后给答案）。把 delta 全推出去，正文会变成「叙述 + 答案」连在一起，而不是答案。
//! - 现有 `ExternalStreamEvent` 没有「替换正文」的能力，所以只能选一侧：要么流式但正文
//!   脏，要么正文准但一次性。这里选后者——**正文在收口时一次性推出**，与 dsh 取
//!   `final.text` 同构。
//! - 代价是界面在整轮跑完才看到正文；工具调用与结果仍然是实时推的，过程不会消失。
//!
//! 思考同理：优先用 `assistant.reasoning` / `assistant.reasoning_delta` 事件；
//! `assistant.message.reasoningText` 只作兜底——两者是否同源没有实测，叠加推会重复。
//!
//! # Windows：必须绕过 `copilot.cmd` / `copilot.ps1`
//!
//! npm 全局装 `@github/copilot` 在 Windows 上只留 `.cmd` + `.ps1` 两个垫片，两层都会把
//! 命令行**重新分词**：`copilot.cmd` 用 `%*` 转发，cmd.exe 按自己的规则重新切；`.ps1`
//! 把 `$args` 重新序列化到 node 的命令行，内嵌双引号不再转义。prompt 虽然已经改走 stdin，
//! 但模型名、会话 id 仍走 argv，所以仍然优先直接起包里那个原生 `copilot.exe`：
//! 链路只剩「我们 → 原生二进制」一跳。
//!
//! 探测两种 npm 布局（当前嵌套布局与 hoisted 布局），包名按架构排优先级：
//! arm64 先试 `copilot-win32-arm64`，其余先试 x64——ARM64 上跑 x64 Node 时装的正是 x64 包。
//!
//! 本机没装 copilot，**这条路径没有在真实安装上跑过**；逻辑按参考实现的注释与 npm 布局写，
//! 探测本身用注入的 `is_file` 桩测过。

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{
    resolve_program_from_env, ProcessOutcome, ProcessSpec, RunningProcess,
};

/// 收到 `result` 之后等它自己退出的宽限。
const EXIT_GRACE: Duration = Duration::from_secs(3);

/// Copilot CLI 的适配器。
pub struct CopilotClient {
    /// 外部智能体可执行文件。默认 `copilot`。
    pub program: String,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
}

impl CopilotClient {
    pub fn new() -> Self {
        Self {
            program: "copilot".to_string(),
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

impl Default for CopilotClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExternalAgentClient for CopilotClient {
    async fn run_turn(
        &self,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        // 先解析出真实程序路径：Windows 上要看它是不是 `.cmd` 垫片，再看包里有没有原生
        // 二进制可以直起。非 Windows 这一步原样返回程序名。
        let looked_up = resolve_program_from_env(&self.program);
        let program = match resolve_copilot_native_from_shim(
            &looked_up,
            std::env::consts::ARCH,
            &|path| path.is_file(),
        ) {
            Some(native) => {
                log::info!(
                    target: "p_ai",
                    "copilot 绕过垫片直起原生二进制: shim={looked_up} native={native}"
                );
                native
            }
            None => looked_up,
        };

        let spec = ProcessSpec {
            program,
            args: build_args(&req),
            env: self.env.clone(),
            cwd: req.cwd.clone(),
        };
        let mut process = RunningProcess::spawn(&spec)?;

        feed_prompt(&mut process, &req.prompt)
            .await
            .map_err(|err| ExternalAgentError::new(format!("写入 copilot 任务失败: {err}")))?;

        let mut state = CopilotState::default();

        loop {
            tokio::select! {
                biased;
                _ = req.cancel.cancelled() => {
                    process.kill_tree();
                    return Ok(ExternalTurnOutput::new(
                        state.session_id,
                        ExternalStopReason::Cancelled,
                    ));
                }
                line = process.read_line() => {
                    match line {
                        Ok(Some(text)) => {
                            let events = parse_line(&text, &mut state);
                            for event in events {
                                let _ = tx.send(event).await;
                            }
                            if state.saw_result {
                                break;
                            }
                        }
                        Ok(None) => {
                            // stdout 先关不等于答完：没有 `result` 就没有结论。
                            //
                            // 但也不能在这里无条件 `wait`：包装脚本或孙进程仍握着句柄时，
                            // 进程退出可能永远等不到——那时用户点取消会一点反应都没有。
                            // 所以这一条链路与下面的收口路径对齐：取消可打断、有界等待、
                            // 超时就杀树。
                            let outcome = tokio::select! {
                                biased;
                                _ = req.cancel.cancelled() => {
                                    process.kill_tree();
                                    return Ok(ExternalTurnOutput::new(
                                        state.session_id,
                                        ExternalStopReason::Cancelled,
                                    ));
                                }
                                outcome = tokio::time::timeout(EXIT_GRACE, process.wait()) => outcome,
                            };
                            let stop = match outcome {
                                Ok(outcome) => resolve_stop(&state, Some(&outcome)),
                                Err(_) => {
                                    log::warn!(
                                        target: "p_ai",
                                        "copilot stdout 已关闭但 {}s 内未退出，已强拆进程树",
                                        EXIT_GRACE.as_secs()
                                    );
                                    process.kill_tree();
                                    resolve_stop(&state, None)
                                }
                            };
                            push_tail_events(&state, &tx).await;
                            process.kill_tree();
                            return Ok(ExternalTurnOutput::new(state.session_id, stop));
                        }
                        Err(err) => {
                            process.kill_tree();
                            return Err(ExternalAgentError::new(format!("读取 copilot 输出失败: {err}")));
                        }
                    }
                }
            }
        }

        process.close_stdin();
        let outcome = tokio::time::timeout(EXIT_GRACE, process.wait()).await;
        let stop = match outcome {
            Ok(outcome) => resolve_stop(&state, Some(&outcome)),
            Err(_) => {
                log::warn!(
                    target: "p_ai",
                    "copilot 收到 result 后 {}s 内未退出，已强拆进程树",
                    EXIT_GRACE.as_secs()
                );
                process.kill_tree();
                resolve_stop(&state, None)
            }
        };
        push_tail_events(&state, &tx).await;
        Ok(ExternalTurnOutput::new(state.session_id, stop))
    }

    /// 这家 CLI 没有会话清理入口；运行时只清 PAI 侧的绑定。
    async fn delete_session(&self, _session_id: &str) -> Result<bool, ExternalAgentError> {
        Ok(false)
    }
}

/// 收口时补推思考与正文。
///
/// 正文只有这里推（`assistant.message_delta` 不进正文，见模块文档）；思考只在整轮
/// 没有 `assistant.reasoning*` 事件时用 `message.reasoningText` 兜底。
async fn push_tail_events(state: &CopilotState, tx: &mpsc::Sender<ExternalStreamEvent>) {
    if !state.saw_reasoning_stream {
        if let Some(text) = state.fallback_reasoning.as_deref() {
            if !text.trim().is_empty() {
                let _ = tx
                    .send(ExternalStreamEvent::ThinkingDelta(text.to_string()))
                    .await;
            }
        }
    }
    if let Some(text) = state.final_text.as_deref() {
        if !text.trim().is_empty() {
            let _ = tx
                .send(ExternalStreamEvent::TextDelta(text.to_string()))
                .await;
        }
    }
}

/// 拼启动参数。
///
/// `--allow-all` 是工具 + 路径 + URL 全放开的 headless 模式，`--no-ask-user` 让它不等人。
/// prompt 不上 argv（见模块文档）。思考档位不传：Copilot CLI 没有对应开关，这一项在
/// 这一家是空操作，不假装传过去。
fn build_args(req: &ExternalTurnRequest) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--output-format".to_string(),
        "json".to_string(),
        "--allow-all".to_string(),
        "--no-ask-user".to_string(),
    ];
    if let Some(model) = trimmed(&req.model) {
        args.push("--model".to_string());
        args.push(model);
    }
    if let Some(session_id) = trimmed(&req.resume_session_id) {
        args.push("--resume".to_string());
        args.push(session_id);
    }
    args
}

/// 取非空字符串（去两端空白）。
fn trimmed(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

/// 把 prompt 写进 stdin 并立刻关掉。
///
/// copilot 读到 stdin EOF 才开始跑（参考实现同样依赖这一点），所以关 stdin 是开工条件，
/// 不是礼貌性收尾。单拎成函数是为了让守卫测试能直接对它下手。
async fn feed_prompt(process: &mut RunningProcess, prompt: &str) -> std::io::Result<()> {
    let mut data = prompt.as_bytes().to_vec();
    data.push(b'\n');
    process.write_stdin(&data).await?;
    process.close_stdin();
    Ok(())
}

/// 从 npm 的 `copilot.cmd` 垫片反推出包里原生 `copilot.exe` 的路径。
///
/// 只认 `.cmd` 结尾的垫片；找不到任何一种布局就返回 `None`，调用方退回原来的程序名
/// （那仍然是垫片，比直起差，但比走到错误路径强）。
///
/// `arch` 与 `is_file` 都是注入的：`arch` 让「按架构排序」能被测到，`is_file` 让这条
/// 纯路径逻辑不必真去 stat 一个装了 copilot 的目录。
fn resolve_copilot_native_from_shim(
    shim_path: &str,
    arch: &str,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<String> {
    let shim = Path::new(shim_path);
    let extension = shim
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    if !extension.eq_ignore_ascii_case("cmd") {
        return None;
    }
    let prefix = shim.parent()?;
    for package in copilot_windows_package_candidates(arch) {
        for candidate in [
            // npm 当前布局：平台包嵌在父包里。
            prefix
                .join("node_modules")
                .join("@github")
                .join("copilot")
                .join("node_modules")
                .join("@github")
                .join(package)
                .join("copilot.exe"),
            // hoisted 布局：老版本 npm 与其它包管理器把它提到顶层。
            prefix
                .join("node_modules")
                .join("@github")
                .join(package)
                .join("copilot.exe"),
        ] {
            if is_file(&candidate) {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// 可能承载原生二进制的 npm 平台包名，按架构排优先级。
///
/// ARM64 主机先试 arm64 包；其余先试 x64——ARM64 上跑 x64 Node 时装的是 x64 包。
fn copilot_windows_package_candidates(arch: &str) -> [&'static str; 2] {
    match arch {
        "aarch64" | "arm64" => ["copilot-win32-arm64", "copilot-win32-x64"],
        _ => ["copilot-win32-x64", "copilot-win32-arm64"],
    }
}

/// 一轮里攒下来的收口依据。
#[derive(Default)]
struct CopilotState {
    session_id: Option<String>,
    /// 最后一条非空 `assistant.message.content`，收口时作为正文推出。
    final_text: Option<String>,
    /// 最后一条非空 `assistant.message.reasoningText`，仅在没有思考事件时兜底。
    fallback_reasoning: Option<String>,
    /// 是否收到过 `assistant.reasoning` / `assistant.reasoning_delta`。
    saw_reasoning_stream: bool,
    /// 是否收到终帧 `result`。
    saw_result: bool,
    /// 已知的失败原因（`session.error` 或 `result.exitCode != 0`）。
    failure: Option<String>,
}

/// 把一行 NDJSON 翻译成事件，并把收口依据记进 `state`。
fn parse_line(line: &str, state: &mut CopilotState) -> Vec<ExternalStreamEvent> {
    let mut events = Vec::new();
    let trimmed_line = line.trim();
    if trimmed_line.is_empty() {
        return events;
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed_line) else {
        log::warn!(target: "p_ai", "copilot 输出不是 JSON 行，已丢弃: {trimmed_line}");
        return events;
    };

    match value["type"].as_str().unwrap_or("") {
        "session.start" => {
            if let Some(id) = non_empty(&value["data"]["sessionId"]) {
                if state.session_id.as_deref() != Some(id) {
                    state.session_id = Some(id.to_string());
                    events.push(ExternalStreamEvent::SessionId(id.to_string()));
                }
            }
        }
        // 流式增量：正文不取它（见模块文档），这里什么都不做。
        "assistant.message_delta" => {}
        "assistant.message" => {
            let data = &value["data"];
            // 一轮的完整内容：只保留最后一条非空，正文在收口时一次性推出。
            if let Some(content) = non_empty(&data["content"]) {
                state.final_text = Some(content.to_string());
            }
            if let Some(reasoning) = non_empty(&data["reasoningText"]) {
                state.fallback_reasoning = Some(reasoning.to_string());
            }
            for request in data["toolRequests"].as_array().into_iter().flatten() {
                let id = request["toolCallId"].as_str().unwrap_or("").trim();
                let name = request["name"].as_str().unwrap_or("").trim();
                if id.is_empty() || name.is_empty() {
                    log::warn!(
                        target: "p_ai",
                        "copilot 工具调用缺少 toolCallId 或工具名，已丢弃: {trimmed_line}"
                    );
                    continue;
                }
                events.push(ExternalStreamEvent::ToolCall {
                    id: id.to_string(),
                    name: name.to_string(),
                    input: tool_arguments(&request["arguments"]),
                });
            }
        }
        "assistant.usage" | "session.shutdown" => {
            // 用量账本不在这条通道上；`ExternalStreamEvent` 也没有用量事件。
            // 记一条 debug，别让人以为这里漏解析了。
            log::debug!(target: "p_ai", "copilot 用量事件不进外部事件流，已忽略");
        }
        "assistant.reasoning" | "assistant.reasoning_delta" => {
            let data = &value["data"];
            let text = non_empty(&data["content"]).or_else(|| non_empty(&data["deltaContent"]));
            if let Some(text) = text {
                state.saw_reasoning_stream = true;
                events.push(ExternalStreamEvent::ThinkingDelta(text.to_string()));
            }
        }
        "tool.execution_complete" => {
            let data = &value["data"];
            let id = data["toolCallId"].as_str().unwrap_or("").trim();
            if id.is_empty() {
                log::warn!(
                    target: "p_ai",
                    "copilot 工具结果缺少 toolCallId，已丢弃: {trimmed_line}"
                );
                return events;
            }
            // 口径照参考实现：成功取 result.content；失败优先 error.message，没有才回
            // result.content——失败但只带了输出时，把输出丢掉等于让用户看不到现场。
            let success = data["success"].as_bool().unwrap_or(false);
            let result_content = data["result"]["content"].as_str().unwrap_or("");
            let error_message = data["error"]["message"].as_str().unwrap_or("");
            let output = if success {
                result_content.to_string()
            } else if !error_message.is_empty() {
                format!("Error: {error_message}")
            } else {
                result_content.to_string()
            };
            events.push(ExternalStreamEvent::ToolResult {
                id: id.to_string(),
                output,
                is_error: !success,
            });
        }
        // 一轮开始的进度帧，没有对应的事件类型。
        "assistant.turn_start" => {}
        "session.error" => {
            let message = value["data"]["message"]
                .as_str()
                .unwrap_or("copilot 报错但没给文案")
                .to_string();
            log::warn!(target: "p_ai", "copilot 会话错误: {message}");
            if state.failure.is_none() {
                state.failure = Some(message);
            }
        }
        "session.warning" => {
            let message = value["data"]["message"].as_str().unwrap_or("");
            log::warn!(target: "p_ai", "copilot 会话警告: {message}");
        }
        "result" => {
            state.saw_result = true;
            if let Some(id) = non_empty(&value["sessionId"]) {
                if state.session_id.as_deref() != Some(id) {
                    state.session_id = Some(id.to_string());
                    events.push(ExternalStreamEvent::SessionId(id.to_string()));
                }
            }
            // 退出码在 `result` 里是权威的：进程还没退出，先把结论记下来。
            if let Some(code) = value["exitCode"].as_i64() {
                if code != 0 {
                    let previous = state.failure.take();
                    state.failure = Some(with_exit_code(previous, code));
                }
            }
        }
        other => {
            log::debug!(
                target: "p_ai",
                "copilot 输出未确认的事件类型 {other}，已丢弃: {trimmed_line}"
            );
        }
    }

    events
}

/// `arguments` 是 JSON 字符串（偶尔已经是对象）。解析失败就保留原文，不编造结构。
fn tool_arguments(value: &Value) -> Value {
    if let Some(raw) = value.as_str() {
        return serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::String(raw.to_string()));
    }
    if value.is_null() {
        return Value::Object(Default::default());
    }
    value.clone()
}

/// 取一个非空字符串字段；空串当没给。
fn non_empty(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// 把退出码并进已有失败文案，不覆盖原有原因。
fn with_exit_code(message: Option<String>, code: i64) -> String {
    let exit_text = format!("copilot 退出码 {code}");
    match message.map(|text| text.trim().to_string()) {
        Some(text) if text.contains(&exit_text) => text,
        Some(text) if !text.is_empty() => format!("{text}; {exit_text}"),
        _ => exit_text,
    }
}

/// 收口判定：`result` 终帧、进程退出码与正文一起看。
///
/// `outcome` 为 `None` 表示「等不到它自己退出、已经强拆」——两条路径都会走到这里：
/// 收到终帧后的宽限超时，以及 stdout 关闭后的宽限超时。此时不拿退出码判，因为它没给。
///
/// 两条关键口径：
///
/// - **退出码 0 但没有 `result` 必须判失败**。stdout 先关只说明它不再说话了；把「没说
///   结论」记成成功，等于把没被验证过的东西当交付。
/// - **有 `result` 但没有正文也判失败**。一轮只调工具、没有最终 `assistant.message.content`
///   时，记成「完成」在界面上就是一条空消息。口径与 muse 的 `turn_stop` 一致。
fn resolve_stop(state: &CopilotState, outcome: Option<&ProcessOutcome>) -> ExternalStopReason {
    if let Some(ProcessOutcome::Cancelled) = outcome {
        return ExternalStopReason::Cancelled;
    }
    if let Some(failure) = state.failure.as_deref() {
        return ExternalStopReason::Failed(failure.to_string());
    }
    if !state.saw_result {
        let detail = match outcome {
            Some(ProcessOutcome::Exited) => "退出码 0".to_string(),
            Some(ProcessOutcome::Failed(reason)) => reason.clone(),
            Some(ProcessOutcome::Cancelled) => "已取消".to_string(),
            None => format!("{}s 内未退出、已强拆", EXIT_GRACE.as_secs()),
        };
        return ExternalStopReason::Failed(format!("copilot 没有给出结束帧就结束（{detail}）"));
    }
    match outcome {
        // 终帧说完成、进程却异常退出：两侧矛盾，按失败处理，不挑好听的那一侧。
        Some(ProcessOutcome::Failed(reason)) => {
            ExternalStopReason::Failed(format!("copilot 报告完成但进程异常退出：{reason}"))
        }
        // 完成了却没有正文，不算成功：UI 上会是一条空回复，看起来像挂了。
        // 口径与 muse 的 `turn_stop` 一致——两个协议族对同一件事不能有两种判法。
        _ => match state.final_text.as_deref() {
            Some(text) if !text.trim().is_empty() => ExternalStopReason::Completed,
            _ => ExternalStopReason::Failed(
                "copilot 完成了这一轮，但没有给出最终正文".to_string(),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn request() -> ExternalTurnRequest {
        ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: "你好".to_string(),
            cwd: ".".to_string(),
            resume_session_id: None,
            model: None,
            thinking_level: None,
            cancel: tokio_util::sync::CancellationToken::new(),
        }
    }

    #[test]
    fn args_carry_json_and_the_headless_switches() {
        let args = build_args(&request());
        assert_eq!(
            args,
            vec!["--output-format", "json", "--allow-all", "--no-ask-user"]
        );
        // prompt 不上 argv：上了就会撞 MAX_ARG_STRLEN / 32767 字符上限。
        assert!(!args.iter().any(|arg| arg == "-p"));
        assert!(!args.iter().any(|arg| arg == "你好"));
    }

    #[test]
    fn args_add_model_and_resume_only_when_set() {
        let mut req = request();
        assert!(!build_args(&req).iter().any(|arg| arg == "--model"));
        req.model = Some("  gpt-5  ".to_string());
        req.resume_session_id = Some("sess-1".to_string());
        let args = build_args(&req);
        let model_at = args.iter().position(|arg| arg == "--model").expect("带模型");
        assert_eq!(args.get(model_at + 1).map(String::as_str), Some("gpt-5"));
        let resume_at = args.iter().position(|arg| arg == "--resume").expect("带续接");
        assert_eq!(args.get(resume_at + 1).map(String::as_str), Some("sess-1"));
    }

    #[test]
    fn blank_model_and_resume_are_not_sent() {
        let mut req = request();
        req.model = Some("   ".to_string());
        req.resume_session_id = Some(String::new());
        let args = build_args(&req);
        assert!(!args.iter().any(|arg| arg == "--model"));
        assert!(!args.iter().any(|arg| arg == "--resume"));
    }

    #[test]
    fn session_start_yields_the_resume_id() {
        let mut state = CopilotState::default();
        let events = parse_line(
            r#"{"type":"session.start","data":{"sessionId":"sess-1","selectedModel":"gpt-5"}}"#,
            &mut state,
        );
        assert!(matches!(
            events.first(),
            Some(ExternalStreamEvent::SessionId(id)) if id == "sess-1"
        ));
        assert_eq!(state.session_id.as_deref(), Some("sess-1"));
    }

    #[test]
    fn body_is_the_last_complete_assistant_message_not_the_deltas() {
        let mut state = CopilotState::default();
        // 第一轮：叙述。
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"我先读一下文件"}}"#,
            &mut state,
        );
        // 流式增量不进正文。
        let delta = parse_line(
            r#"{"type":"assistant.message_delta","data":{"deltaContent":"我先读"}}"#,
            &mut state,
        );
        assert!(delta.is_empty(), "delta 不能进正文流");
        // 第二轮：最终答案覆盖叙述。
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"文件里写的是 X"}}"#,
            &mut state,
        );
        assert_eq!(state.final_text.as_deref(), Some("文件里写的是 X"));
    }

    #[test]
    fn empty_tool_only_message_does_not_wipe_the_previous_body() {
        let mut state = CopilotState::default();
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"最终答案"}}"#,
            &mut state,
        );
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"","toolRequests":[]}}"#,
            &mut state,
        );
        assert_eq!(state.final_text.as_deref(), Some("最终答案"));
    }

    #[test]
    fn tool_requests_become_tool_calls_with_parsed_arguments() {
        let mut state = CopilotState::default();
        let events = parse_line(
            r#"{"type":"assistant.message","data":{"content":"","toolRequests":[
                {"toolCallId":"c1","name":"bash","arguments":"{\"command\":\"ls\"}"}
            ]}}"#,
            &mut state,
        );
        assert!(matches!(
            events.first(),
            Some(ExternalStreamEvent::ToolCall { id, name, input })
                if id == "c1" && name == "bash" && input["command"] == "ls"
        ));
    }

    #[test]
    fn unparseable_tool_arguments_are_kept_verbatim() {
        let mut state = CopilotState::default();
        let events = parse_line(
            r#"{"type":"assistant.message","data":{"content":"","toolRequests":[
                {"toolCallId":"c1","name":"bash","arguments":"not-json{"}
            ]}}"#,
            &mut state,
        );
        assert!(matches!(
            events.first(),
            Some(ExternalStreamEvent::ToolCall { input, .. }) if input == "not-json{"
        ));
    }

    #[test]
    fn tool_completion_pairs_by_call_id_and_flags_failures() {
        let mut state = CopilotState::default();
        let ok = parse_line(
            r#"{"type":"tool.execution_complete","data":{"toolCallId":"c1","success":true,"result":{"content":"输出"}}}"#,
            &mut state,
        );
        assert!(matches!(
            ok.first(),
            Some(ExternalStreamEvent::ToolResult { id, output, is_error })
                if id == "c1" && output == "输出" && !*is_error
        ));

        let failed = parse_line(
            r#"{"type":"tool.execution_complete","data":{"toolCallId":"c2","success":false,"error":{"message":"权限不足"}}}"#,
            &mut state,
        );
        assert!(matches!(
            failed.first(),
            Some(ExternalStreamEvent::ToolResult { output, is_error: true, .. })
                if output == "Error: 权限不足"
        ));
    }

    #[test]
    fn reasoning_streams_but_message_reasoning_is_only_a_fallback() {
        let mut state = CopilotState::default();
        let stream = parse_line(
            r#"{"type":"assistant.reasoning_delta","data":{"deltaContent":"想一想"}}"#,
            &mut state,
        );
        assert!(matches!(
            stream.first(),
            Some(ExternalStreamEvent::ThinkingDelta(text)) if text == "想一想"
        ));
        assert!(state.saw_reasoning_stream);
        // 同轮的 reasoningText 不应再叠加一遍。
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"答案","reasoningText":"想一想"}}"#,
            &mut state,
        );
        assert_eq!(state.fallback_reasoning.as_deref(), Some("想一想"));
    }

    #[test]
    fn result_with_clean_exit_is_completed() {
        let mut state = CopilotState::default();
        // 完成的前提是「有结论、也有正文」：只有 result 没有正文是空回复，不算成功。
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"最终答案"}}"#,
            &mut state,
        );
        parse_line(
            r#"{"type":"result","sessionId":"sess-1","exitCode":0}"#,
            &mut state,
        );
        assert!(state.saw_result);
        assert_eq!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Completed
        );
    }

    #[test]
    fn result_without_any_body_is_a_failure() {
        // 一轮只调工具、没有 assistant.message.content：落成「完成 + 空回复」，
        // 用户看到的就是一条空消息。口径与 muse 一致，判失败。
        let mut state = CopilotState::default();
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"","toolRequests":[
                {"toolCallId":"c1","name":"bash","arguments":"{}"}
            ]}}"#,
            &mut state,
        );
        parse_line(
            r#"{"type":"result","sessionId":"sess-1","exitCode":0}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(message) if message.contains("没有给出最终正文")
        ));
    }

    #[test]
    fn whitespace_only_body_is_not_a_body() {
        let mut state = CopilotState::default();
        parse_line(
            r#"{"type":"assistant.message","data":{"content":"   \n  "}}"#,
            &mut state,
        );
        parse_line(
            r#"{"type":"result","sessionId":"sess-1","exitCode":0}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(_)
        ));
    }

    #[test]
    fn nonzero_exit_without_a_result_frame_is_a_failure() {
        // stdout 关了不等于答完：没有 result 就是没有结论。
        let state = CopilotState::default();
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Failed("进程退出码 3".to_string()))),
            ExternalStopReason::Failed(message) if message.contains("没有给出结束帧")
        ));
    }

    #[test]
    fn exit_code_zero_without_a_result_frame_is_still_a_failure() {
        let state = CopilotState::default();
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(_)
        ));
    }

    #[test]
    fn session_error_is_a_failure_carrying_its_message() {
        let mut state = CopilotState::default();
        parse_line(
            r#"{"type":"session.error","data":{"errorType":"auth","message":"token 过期"}}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(message) if message == "token 过期"
        ));
    }

    #[test]
    fn result_with_nonzero_exit_code_is_a_failure() {
        let mut state = CopilotState::default();
        parse_line(
            r#"{"type":"result","sessionId":"sess-1","exitCode":2}"#,
            &mut state,
        );
        assert!(matches!(
            resolve_stop(&state, Some(&ProcessOutcome::Exited)),
            ExternalStopReason::Failed(message) if message.contains("退出码 2")
        ));
    }

    #[test]
    fn unknown_events_and_garbage_lines_are_dropped_without_panicking() {
        let mut state = CopilotState::default();
        assert!(parse_line(r#"{"type":"teleport","data":{}}"#, &mut state).is_empty());
        assert!(parse_line("not json", &mut state).is_empty());
        assert!(parse_line("   ", &mut state).is_empty());
        assert!(!state.saw_result);
        assert!(state.failure.is_none());
    }

    // ── Windows shim 反推（注入 is_file，不真去 stat）──

    /// 用平台原生的临时路径当垫片位置，断言也用同一套 join 构造期望值，跨平台一致。
    fn shim_path() -> PathBuf {
        std::env::temp_dir().join("npm").join("copilot.cmd")
    }

    fn expected_native(prefix: &Path, package: &str, nested: bool) -> PathBuf {
        let base = if nested {
            prefix
                .join("node_modules")
                .join("@github")
                .join("copilot")
                .join("node_modules")
        } else {
            prefix.join("node_modules")
        };
        base.join("@github").join(package).join("copilot.exe")
    }

    #[test]
    fn shim_resolves_the_nested_native_binary_first() {
        let shim = shim_path();
        let prefix = shim.parent().expect("垫片有父目录").to_path_buf();
        let wanted = expected_native(&prefix, "copilot-win32-x64", true);
        let resolved = resolve_copilot_native_from_shim(
            &shim.to_string_lossy(),
            "x86_64",
            &|candidate| candidate == wanted.as_path(),
        );
        let wanted_text = wanted.to_string_lossy().into_owned();
        assert_eq!(resolved.as_deref(), Some(wanted_text.as_str()));
    }

    #[test]
    fn shim_falls_back_to_the_hoisted_layout() {
        let shim = shim_path();
        let prefix = shim.parent().expect("垫片有父目录").to_path_buf();
        let wanted = expected_native(&prefix, "copilot-win32-x64", false);
        let resolved = resolve_copilot_native_from_shim(
            &shim.to_string_lossy(),
            "x86_64",
            &|candidate| candidate == wanted.as_path(),
        );
        let wanted_text = wanted.to_string_lossy().into_owned();
        assert_eq!(resolved.as_deref(), Some(wanted_text.as_str()));
    }

    #[test]
    fn arm64_prefers_the_arm64_package_and_others_prefer_x64() {
        assert_eq!(
            copilot_windows_package_candidates("aarch64"),
            ["copilot-win32-arm64", "copilot-win32-x64"]
        );
        assert_eq!(
            copilot_windows_package_candidates("x86_64"),
            ["copilot-win32-x64", "copilot-win32-arm64"]
        );
        // ARM64 上若只装了 x64 包，要能落到第二候选，而不是报找不到。
        let shim = shim_path();
        let prefix = shim.parent().expect("垫片有父目录").to_path_buf();
        let x64 = expected_native(&prefix, "copilot-win32-x64", true);
        let resolved = resolve_copilot_native_from_shim(
            &shim.to_string_lossy(),
            "aarch64",
            &|candidate| candidate == x64.as_path(),
        );
        let x64_text = x64.to_string_lossy().into_owned();
        assert_eq!(resolved.as_deref(), Some(x64_text.as_str()));
    }

    #[test]
    fn non_cmd_shims_are_left_alone() {
        let shim = std::env::temp_dir().join("npm").join("copilot.ps1");
        assert_eq!(
            resolve_copilot_native_from_shim(&shim.to_string_lossy(), "x86_64", &|_| true),
            None
        );
        let bare = std::env::temp_dir().join("npm").join("copilot");
        assert_eq!(
            resolve_copilot_native_from_shim(&bare.to_string_lossy(), "x86_64", &|_| true),
            None
        );
    }

    // ── stdin 契约 ──

    #[tokio::test]
    async fn prompt_goes_to_stdin_and_stdin_is_closed_so_the_run_can_start() {
        // copilot 读到 stdin EOF 才开始跑。这里用一个「读 stdin 到 EOF 再回显」的程序：
        // 它退得出来且回显了内容，才说明 stdin 既被关了、内容也真的进去了。
        //
        // Windows 不能用 `cmd /c type`：不带文件参数时它不读 stdin，直接报
        // 「The syntax of the command is incorrect」并以 1 退出（实测）；`more` 会把
        // stdin 原样搬到 stdout（实测 exit 0）。unix 用 `cat`。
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
            feed_prompt(&mut process, "copilot-stdin-probe")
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
            collected.contains("copilot-stdin-probe"),
            "回显里应看到写进去的任务，实际 {collected:?}"
        );
        assert_eq!(outcome, ProcessOutcome::Exited);
    }
}
