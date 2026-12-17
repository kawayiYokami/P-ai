//! PTC 会话：拼源码、起子进程、逐行 NDJSON 事件循环与嵌套工具分发。

use std::collections::HashSet;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use pai_exec::{ProcessTreeKiller, TreeProcess};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::interpreter::PythonInterpreter;
use crate::process::{self, TempScript, PRINTS_BYTES_CAP, STDERR_BYTES_CAP};
use crate::protocol::{encode_host_line, parse_event_line, HostToPython, PythonEvent};
use crate::wrapper::generate_wrappers;
use crate::{PtcError, PtcTool, PYTHON_RPC_CLIENT_SOURCE, PYTHON_RUNTIME_SOURCE};

/// 默认执行总超时：与 `code_execution` 外层 `timeout_override` 同口径。
pub const PTC_DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
/// 取消/超时时等 Python 自己收尾的宽限；超过就硬杀整棵进程树。
const PYTHON_ABORT_GRACE: Duration = Duration::from_millis(500);
/// 正常结束后等 stderr 排空的上限（后代若继承写端，不能无限等）。
const STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

static PROTOCOL_PREFIX_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn generate_protocol_prefix() -> String {
    let sequence = PROTOCOL_PREFIX_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!(
        "__PAI_PTC_EVT_{:x}_{:x}_{:x}__",
        std::process::id(),
        nanos,
        sequence
    )
}

/// 一次 PTC 执行的超时与取消控制。
#[derive(Debug, Clone)]
pub struct PtcExecutionControl {
    pub timeout: Duration,
    pub cancellation: Option<CancellationToken>,
}

impl Default for PtcExecutionControl {
    fn default() -> Self {
        Self {
            timeout: PTC_DEFAULT_TIMEOUT,
            cancellation: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopReason {
    TimedOut,
    Cancelled,
}

/// 一次 PTC 执行请求：用户代码 + 允许在 Python 里调用的宿主工具清单。
#[derive(Debug, Clone)]
pub struct PtcRequest {
    pub code: String,
    pub tools: Vec<PtcTool>,
}

/// 单个嵌套工具调用返回给 Python 的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallOutcome {
    pub content: String,
    pub is_error: bool,
}

impl ToolCallOutcome {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
        }
    }

    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
        }
    }
}

/// 宿主侧嵌套工具分发器：由主仓装配层实现，按名调用本会话已装配的工具。
pub trait ToolDispatcher: Send + Sync {
    fn dispatch(
        &self,
        tool: &str,
        params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolCallOutcome> + Send + '_>>;
}

/// PTC 执行产物：`prints` 是 stdout 收集，`output` 是 `user_main` 的返回值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PtcOutput {
    pub prints: String,
    pub output: String,
    pub text: String,
}

pub struct PtcSession;

impl PtcSession {
    /// 执行一次 PTC 请求。临时脚本文件在返回前清理；子进程异常退出会带回 stderr 尾部。
    pub async fn run(
        interpreter: &PythonInterpreter,
        request: &PtcRequest,
        cwd: Option<&Path>,
        dispatcher: &dyn ToolDispatcher,
        killer: Option<Arc<ProcessTreeKiller>>,
    ) -> Result<PtcOutput, PtcError> {
        Self::run_with_control(
            interpreter,
            request,
            cwd,
            dispatcher,
            killer,
            PtcExecutionControl::default(),
        )
        .await
    }

    /// 带总超时与取消令牌的执行入口：超时或取消时先让 Python 收尾，
    /// 失效则杀掉整棵进程树，并返回明确的 [`PtcError::TimedOut`] / [`PtcError::Cancelled`]。
    pub async fn run_with_control(
        interpreter: &PythonInterpreter,
        request: &PtcRequest,
        cwd: Option<&Path>,
        dispatcher: &dyn ToolDispatcher,
        killer: Option<Arc<ProcessTreeKiller>>,
        control: PtcExecutionControl,
    ) -> Result<PtcOutput, PtcError> {
        let wrappers = generate_wrappers(&request.tools)?;
        let script_source = build_script_source(&wrappers.source, &request.code)?;
        let temp_script = TempScript::create(&script_source).await?;
        let result = run_script(
            interpreter,
            temp_script.path(),
            cwd,
            dispatcher,
            &request.tools,
            killer,
            control,
        )
        .await;
        temp_script.cleanup().await;
        result
    }
}

fn build_script_source(wrappers_source: &str, user_code: &str) -> Result<String, PtcError> {
    let normalized = user_code.replace("\r\n", "\n").replace('\r', "\n");
    let code_literal = serde_json::to_string(&normalized)
        .map_err(|err| PtcError::Io(format!("序列化用户代码失败：{err}")))?;
    let mut source = String::new();
    source.push_str("# --- host rpc client ---\n");
    source.push_str(PYTHON_RPC_CLIENT_SOURCE);
    source.push_str("\n\n# --- generated wrappers ---\n");
    source.push_str(wrappers_source);
    source.push_str("\n\n# --- runtime ---\n");
    source.push_str(PYTHON_RUNTIME_SOURCE);
    source.push_str("\nimport asyncio\nasyncio.run(_runtime_main(");
    source.push_str(&code_literal);
    source.push_str("))\n");
    Ok(source)
}

async fn run_script(
    interpreter: &PythonInterpreter,
    script: &Path,
    cwd: Option<&Path>,
    dispatcher: &dyn ToolDispatcher,
    tools: &[PtcTool],
    killer: Option<Arc<ProcessTreeKiller>>,
    control: PtcExecutionControl,
) -> Result<PtcOutput, PtcError> {
    let timeout_ms = control.timeout.as_millis().min(u64::MAX as u128) as u64;
    let deadline = tokio::time::Instant::now() + control.timeout;
    let timeout_sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(timeout_sleep);
    let cancellation = control.cancellation.clone();
    let cancel_fut = async move {
        match cancellation {
            Some(token) => token.cancelled().await,
            None => std::future::pending::<()>().await,
        }
    };
    tokio::pin!(cancel_fut);

    let allowed_names: HashSet<String> = tools.iter().map(|tool| tool.name.clone()).collect();
    let protocol_prefix = generate_protocol_prefix();
    let mut process =
        process::spawn_python_process(interpreter, script, cwd, killer, &protocol_prefix)?;
    let Some(stdin) = process.child.stdin.take() else {
        return Err(PtcError::Io("Python 子进程缺少 stdin 管道".to_string()));
    };
    let mut stdin = Some(stdin);
    let Some(stdout) = process.child.stdout.take() else {
        return Err(PtcError::Io("Python 子进程缺少 stdout 管道".to_string()));
    };
    let Some(stderr) = process.child.stderr.take() else {
        return Err(PtcError::Io("Python 子进程缺少 stderr 管道".to_string()));
    };
    let stderr_task = tokio::spawn(drain_stderr(stderr));
    let mut reader = BufReader::new(stdout);
    let mut prints = String::new();
    let mut prints_bytes = 0usize;
    let mut completed_output: Option<String> = None;
    let mut error_event: Option<(String, String)> = None;
    let mut loop_error: Option<PtcError> = None;
    let mut stop_reason: Option<StopReason> = None;

    loop {
        let mut line = String::new();
        let read = tokio::select! {
            biased;
            _ = cancel_fut.as_mut() => {
                stop_reason = Some(StopReason::Cancelled);
                break;
            }
            _ = timeout_sleep.as_mut() => {
                stop_reason = Some(StopReason::TimedOut);
                break;
            }
            result = reader.read_line(&mut line) => result,
        };
        let bytes = match read {
            Ok(0) => break,
            Ok(bytes) => bytes,
            Err(err) => {
                loop_error = Some(PtcError::Io(format!("读取 Python 输出失败：{err}")));
                break;
            }
        };
        if bytes == 0 {
            break;
        }
        let event = match parse_event_line(&line, &protocol_prefix) {
            Ok(event) => event,
            Err(err) => {
                loop_error = Some(err);
                break;
            }
        };
        match event {
            PythonEvent::Stdout(text) => {
                if prints_bytes < PRINTS_BYTES_CAP {
                    let remaining = PRINTS_BYTES_CAP - prints_bytes;
                    let mut chunk = text;
                    if chunk.len() > remaining {
                        let mut end = remaining;
                        while end > 0 && !chunk.is_char_boundary(end) {
                            end -= 1;
                        }
                        chunk.truncate(end);
                    }
                    prints_bytes += chunk.len();
                    prints.push_str(&chunk);
                    prints.push('\n');
                }
            }
            PythonEvent::Progress { message } => {
                let _ = message;
            }
            PythonEvent::ExecutionProgress { line: _ } => {}
            PythonEvent::Complete { output } => {
                completed_output = Some(output);
                // 会话收尾：关掉 stdin 让后台读线程退出，避免解释器收尾时与线程抢管道。
                stdin.take();
                // 收到最终事件即可收口：脚本里再起的后代进程可能继承 stdout 写端，
                // 继续等 EOF 会被后代拖住，后面的 terminate 环节就无机会执行。
                break;
            }
            PythonEvent::Error { message, traceback } => {
                error_event = Some((message, traceback));
                stdin.take();
                break;
            }
            PythonEvent::ToolCall { id, tool, params } => {
                let tool = tool.trim().to_string();
                let outcome = if allowed_names.contains(&tool) {
                    tokio::select! {
                        biased;
                        _ = cancel_fut.as_mut() => {
                            stop_reason = Some(StopReason::Cancelled);
                            break;
                        }
                        _ = timeout_sleep.as_mut() => {
                            stop_reason = Some(StopReason::TimedOut);
                            break;
                        }
                        result = dispatcher.dispatch(&tool, params) => result,
                    }
                } else {
                    ToolCallOutcome::error(format!(
                        "工具 `{tool}` 不在本会话 PTC 可调用范围"
                    ))
                };
                let host_message = HostToPython::ToolResult {
                    id,
                    content: outcome.content,
                    is_error: outcome.is_error,
                };
                let encoded = match encode_host_line(&host_message) {
                    Ok(line) => line,
                    Err(err) => {
                        loop_error = Some(err);
                        break;
                    }
                };
                let Some(stdin_writer) = stdin.as_mut() else {
                    loop_error = Some(PtcError::Io("Python 输入通道已关闭".to_string()));
                    break;
                };
                let write_result: Result<(), std::io::Error> = tokio::select! {
                    biased;
                    _ = cancel_fut.as_mut() => {
                        stop_reason = Some(StopReason::Cancelled);
                        break;
                    }
                    _ = timeout_sleep.as_mut() => {
                        stop_reason = Some(StopReason::TimedOut);
                        break;
                    }
                    result = async {
                        stdin_writer.write_all(encoded.as_bytes()).await?;
                        stdin_writer.flush().await
                    } => result,
                };
                if let Err(err) = write_result {
                    loop_error = Some(PtcError::Io(format!("写入 Python 输入失败：{err}")));
                    break;
                }
            }
        }
    }

    if let Some(reason) = stop_reason {
        return Err(finish_stopped_process(process, stdin, stderr_task, reason, timeout_ms).await);
    }
    if let Some(err) = loop_error {
        drop(stdin);
        terminate_process_tree(&mut process).await;
        process.release();
        stderr_task.abort();
        return Err(err);
    }

    let status_result = tokio::select! {
        biased;
        _ = cancel_fut.as_mut() => Err(StopReason::Cancelled),
        _ = timeout_sleep.as_mut() => Err(StopReason::TimedOut),
        result = process.child.wait() => Ok(result),
    };
    let status = match status_result {
        Ok(Ok(status)) => status,
        Ok(Err(err)) => {
            drop(stdin);
            terminate_process_tree(&mut process).await;
            process.release();
            stderr_task.abort();
            return Err(PtcError::Io(format!("等待 Python 子进程失败：{err}")));
        }
        Err(reason) => {
            return Err(finish_stopped_process(process, stdin, stderr_task, reason, timeout_ms).await);
        }
    };
    // 根进程正常退出也清残留：脚本里再起的子进程可能还活着并握着 stderr 写端。
    process.terminate();
    process.release();
    let stderr_text = match tokio::time::timeout(STDERR_DRAIN_TIMEOUT, stderr_task).await {
        Ok(Ok(text)) => text,
        _ => String::new(),
    };
    if let Some((message, traceback)) = error_event {
        return Err(PtcError::PythonExecution {
            message,
            traceback,
            prints,
        });
    }
    if !status.success() {
        let exit_code = status.code();
        let stderr_tail = tail_text(&stderr_text, 4096);
        return Err(PtcError::ProcessExited {
            code: exit_code,
            stderr: stderr_tail,
            prints,
        });
    }
    let output = completed_output.unwrap_or_default();
    let text = if prints.is_empty() {
        output.clone()
    } else if output.is_empty() {
        prints.clone()
    } else {
        format!("{prints}{output}")
    };
    Ok(PtcOutput {
        prints,
        output,
        text,
    })
}

async fn finish_stopped_process(
    mut process: TreeProcess,
    mut stdin: Option<tokio::process::ChildStdin>,
    stderr_task: tokio::task::JoinHandle<String>,
    reason: StopReason,
    timeout_ms: u64,
) -> PtcError {
    // 先请求 Python 侧取消用户协程并正常退出，给它极短宽限；宽限内没退就硬杀整棵树。
    if let Some(mut writer) = stdin.take() {
        if let Ok(line) = encode_host_line(&HostToPython::Abort) {
            let _ = tokio::time::timeout(Duration::from_millis(50), async {
                let _ = writer.write_all(line.as_bytes()).await;
                let _ = writer.flush().await;
            })
            .await;
        }
        // writer 离开作用域即关闭 stdin，Python 侧读取线程随之退出。
    }
    let clean_exit = matches!(
        tokio::time::timeout(PYTHON_ABORT_GRACE, process.child.wait()).await,
        Ok(Ok(status)) if status.success()
    );
    if clean_exit {
        // 根进程自己退出，仍要清掉它留下的后代进程。
        process.terminate();
    } else {
        terminate_process_tree(&mut process).await;
    }
    process.release();
    stderr_task.abort();
    match reason {
        StopReason::TimedOut => PtcError::TimedOut { timeout_ms },
        StopReason::Cancelled => PtcError::Cancelled,
    }
}

async fn terminate_process_tree(process: &mut TreeProcess) {
    process.terminate();
    let _ = process.child.start_kill();
    let _ = process.child.wait().await;
}

async fn drain_stderr(mut stderr: tokio::process::ChildStderr) -> String {
    let mut kept = Vec::<u8>::with_capacity(4096);
    let mut buffer = [0u8; 4096];
    loop {
        match stderr.read(&mut buffer).await {
            Ok(0) => break,
            Ok(bytes) => {
                if kept.len() < STDERR_BYTES_CAP {
                    let remaining = STDERR_BYTES_CAP - kept.len();
                    let take = remaining.min(bytes);
                    kept.extend_from_slice(&buffer[..take]);
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&kept).trim_end().to_string()
}

fn tail_text(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    text.chars().skip(count - max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::detect_system_python_interpreter;
    use serde_json::json;

    use std::sync::atomic::AtomicUsize;

    struct EchoReadDispatcher;

    fn echo_outcome(tool: &str, params: &Value) -> ToolCallOutcome {
        let path = params
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        ToolCallOutcome::text(format!("{tool}:{path}"))
    }

    impl ToolDispatcher for EchoReadDispatcher {
        fn dispatch(
            &self,
            tool: &str,
            params: Value,
        ) -> Pin<Box<dyn Future<Output = ToolCallOutcome> + Send + '_>> {
            let tool = tool.to_string();
            Box::pin(async move { echo_outcome(&tool, &params) })
        }
    }

    struct CountingDispatcher {
        calls: AtomicUsize,
    }

    impl CountingDispatcher {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl ToolDispatcher for CountingDispatcher {
        fn dispatch(
            &self,
            tool: &str,
            params: Value,
        ) -> Pin<Box<dyn Future<Output = ToolCallOutcome> + Send + '_>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let tool = tool.to_string();
            Box::pin(async move { echo_outcome(&tool, &params) })
        }
    }

    fn read_tool() -> PtcTool {
        PtcTool::new(
            "read",
            "读取文件",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "路径"}
                },
                "required": ["path"]
            }),
        )
    }

    #[tokio::test]
    async fn session_should_run_python_call_tool_print_and_return() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "print(\"你好\")\nres = await read(path=\"C:/a.txt\")\nreturn res".to_string(),
            tools: vec![read_tool()],
        };
        let output = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect("PTC 最小闭环应成功");
        assert!(output.prints.contains("你好"), "prints={:?}", output.prints);
        assert_eq!(output.output, "read:C:/a.txt");
        assert!(output.text.contains("你好"));
        assert!(output.text.contains("read:C:/a.txt"));
    }

    #[tokio::test]
    async fn session_should_reject_tool_not_in_request_list() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "await call_tool(\"question\", {\"items\": []})".to_string(),
            tools: vec![read_tool()],
        };
        let error = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect_err("未列入允许清单的工具必须被宿主拒绝");
        match error {
            PtcError::PythonExecution { message, .. } => {
                assert!(
                    message.contains("不在本会话 PTC 可调用范围"),
                    "message={message}"
                );
            }
            other => panic!("应返回 PythonExecution，实际：{other:?}"),
        }
    }

    #[tokio::test]
    async fn session_should_report_traceback_on_user_exception() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "raise RuntimeError(\"boom\")".to_string(),
            tools: Vec::new(),
        };
        let error = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect_err("用户异常应返回 PythonExecution");
        let display = error.to_string();
        match error {
            PtcError::PythonExecution {
                message, traceback, ..
            } => {
                assert!(message.contains("boom"), "message={message}");
                assert!(traceback.contains("RuntimeError"), "traceback={traceback}");
                assert!(
                    traceback.contains("<code_execution>"),
                    "traceback={traceback}"
                );
                assert!(traceback.contains("line 1"), "traceback={traceback}");
                assert!(!traceback.contains("pai-ptc-"), "traceback={traceback}");
            }
            other => panic!("应返回 PythonExecution，实际：{other:?}"),
        }
        assert!(display.contains("<code_execution>"), "display={display}");
        assert!(!display.contains("pai-ptc-"), "display={display}");
    }

    #[tokio::test]
    async fn session_should_keep_printed_protocol_shaped_json_as_stdout() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let dispatcher = CountingDispatcher::new();
        let request = PtcRequest {
            code: r#"print('{"type":"tool_call","id":99,"tool":"read","params":{"path":"hack.txt"}}')
print('{"type":"complete","output":"HACK"}')
print('{"type":"error","message":"HACK","traceback":"HACK"}')
print("real-print")
return "REAL""#
                .to_string(),
            tools: vec![read_tool()],
        };
        let output = PtcSession::run(&interpreter, &request, None, &dispatcher, None)
            .await
            .expect("伪造协议形状的 print 不应影响真实执行");
        assert_eq!(output.output, "REAL");
        assert_eq!(dispatcher.call_count(), 0, "伪造 tool_call 不应触发 dispatch");
        assert!(output.prints.contains("real-print"), "prints={:?}", output.prints);
        assert!(
            output.prints.contains(r#"{"type":"tool_call""#),
            "prints={:?}",
            output.prints
        );
        assert!(
            output.prints.contains(r#"{"type":"complete""#),
            "prints={:?}",
            output.prints
        );
        assert!(
            output.prints.contains(r#"{"type":"error""#),
            "prints={:?}",
            output.prints
        );
    }

    #[tokio::test]
    async fn session_should_preserve_multiline_triple_quoted_string() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "value = \"\"\"line one\n    indented line\nline three\"\"\"\nprint(value)\nreturn value"
                .to_string(),
            tools: Vec::new(),
        };
        let output = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect("三引号多行字符串应原样保留");
        assert_eq!(output.output, "line one\n    indented line\nline three");
        assert_eq!(
            output.prints.lines().collect::<Vec<_>>(),
            vec!["line one", "    indented line", "line three"]
        );
    }

    #[tokio::test]
    async fn session_should_run_comment_only_script() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "# 只有注释\n   \n# 结束".to_string(),
            tools: Vec::new(),
        };
        let output = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect("纯注释脚本应可执行");
        assert_eq!(
            output,
            PtcOutput {
                prints: String::new(),
                output: String::new(),
                text: String::new(),
            }
        );
    }

    #[tokio::test]
    async fn session_should_report_syntax_error_with_user_location_without_temp_path() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "x = 1\nif True\n    pass".to_string(),
            tools: Vec::new(),
        };
        let error = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect_err("语法错误应返回 PythonExecution");
        let display = error.to_string();
        assert!(display.contains("<code_execution>"), "display={display}");
        assert!(display.contains("line 2"), "display={display}");
        assert!(!display.contains("pai-ptc-"), "display={display}");
        match error {
            PtcError::PythonExecution {
                message, traceback, ..
            } => {
                let combined = format!("{message}\n{traceback}");
                assert!(combined.contains("<code_execution>"), "combined={combined}");
                assert!(combined.contains("line 2"), "combined={combined}");
                assert!(!combined.contains("pai-ptc-"), "combined={combined}");
            }
            other => panic!("应返回 PythonExecution，实际：{other:?}"),
        }
    }

    #[tokio::test]
    async fn session_should_keep_prints_before_runtime_exception() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "print(\"before-crash\")\nraise RuntimeError(\"boom-after-print\")".to_string(),
            tools: Vec::new(),
        };
        let error = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect_err("异常应返回 PythonExecution");
        let display = error.to_string();
        assert!(display.contains("before-crash"), "display={display}");
        match error {
            PtcError::PythonExecution {
                message,
                traceback,
                prints,
            } => {
                assert!(message.contains("boom-after-print"), "message={message}");
                assert!(traceback.contains("<code_execution>"), "traceback={traceback}");
                assert!(traceback.contains("line 2"), "traceback={traceback}");
                assert!(!traceback.contains("pai-ptc-"), "traceback={traceback}");
                assert_eq!(prints, "before-crash\n");
            }
            other => panic!("应返回 PythonExecution，实际：{other:?}"),
        }
    }

    #[tokio::test]
    async fn session_should_trim_whitespace_padded_tool_name() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let request = PtcRequest {
            code: "return await call_tool(\" read \", {\"path\": \"trimmed.txt\"})".to_string(),
            tools: vec![read_tool()],
        };
        let output = PtcSession::run(&interpreter, &request, None, &EchoReadDispatcher, None)
            .await
            .expect("带两侧空格的工具名应 trim 后调用成功");
        assert_eq!(output.output, "read:trimmed.txt");
    }

    fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("pai-ptc-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    #[test]
    fn default_control_timeout_should_be_300_seconds() {
        let control = PtcExecutionControl::default();
        assert_eq!(control.timeout, PTC_DEFAULT_TIMEOUT);
        assert_eq!(PTC_DEFAULT_TIMEOUT.as_secs(), 300);
        assert!(control.cancellation.is_none());
    }

    #[tokio::test]
    async fn session_should_timeout_with_clear_error_and_kill_descendants() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let dir = unique_temp_dir("timeout");
        let request = PtcRequest {
            code: "import asyncio\nimport os\nimport subprocess\nimport sys\nimport time\nchild_code = \"import pathlib, time; pathlib.Path('timeout-child-started.txt').write_text('1'); time.sleep(1.0); pathlib.Path('timeout-child-alive.txt').write_text('1')\"\nsubprocess.Popen([sys.executable, \"-c\", child_code])\ndeadline = time.time() + 3\nwhile not os.path.exists(\"timeout-child-started.txt\") and time.time() < deadline:\n    await asyncio.sleep(0.02)\nawait asyncio.sleep(5)".to_string(),
            tools: Vec::new(),
        };
        let started = tokio::time::Instant::now();
        let error = PtcSession::run_with_control(
            &interpreter,
            &request,
            Some(dir.as_path()),
            &EchoReadDispatcher,
            None,
            PtcExecutionControl {
                timeout: Duration::from_millis(1000),
                cancellation: None,
            },
        )
        .await
        .expect_err("超过总超时必须返回失败");
        match error {
            PtcError::TimedOut { timeout_ms } => assert_eq!(timeout_ms, 1000),
            other => panic!("应返回 TimedOut，实际：{other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "超时收口耗时过长：{:?}",
            started.elapsed()
        );
        tokio::time::sleep(Duration::from_millis(1300)).await;
        assert!(
            dir.join("timeout-child-started.txt").exists(),
            "测试前提：超时脚本的子进程应确实启动过"
        );
        assert!(
            !dir.join("timeout-child-alive.txt").exists(),
            "超时终止后残留的后代进程仍存活"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn session_should_cancel_cleanly_and_run_user_finally() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let dir = unique_temp_dir("cancel");
        let request = PtcRequest {
            code: "import asyncio\nimport pathlib\npathlib.Path(\"started.txt\").write_text(\"1\", encoding=\"utf-8\")\ntry:\n    await asyncio.sleep(5)\nfinally:\n    pathlib.Path(\"cancel-marker.txt\").write_text(\"clean\", encoding=\"utf-8\")".to_string(),
            tools: Vec::new(),
        };
        let token = CancellationToken::new();
        let cancel_token = token.clone();
        let started_path = dir.join("started.txt");
        let cancel_task = tokio::spawn(async move {
            for _ in 0..150 {
                if started_path.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            cancel_token.cancel();
        });
        let control = PtcExecutionControl {
            timeout: Duration::from_secs(5),
            cancellation: Some(token),
        };
        let error = PtcSession::run_with_control(
            &interpreter,
            &request,
            Some(dir.as_path()),
            &EchoReadDispatcher,
            None,
            control,
        )
        .await
        .expect_err("取消后应返回 Cancelled");
        let _ = cancel_task.await;
        assert_eq!(error, PtcError::Cancelled);
        let marker = std::fs::read_to_string(dir.join("cancel-marker.txt")).unwrap_or_default();
        assert_eq!(marker, "clean", "取消时 Python finally 块应执行");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn session_should_cancel_one_call_without_affecting_concurrent_call() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let dir_a = unique_temp_dir("concurrent-a");
        let dir_b = unique_temp_dir("concurrent-b");
        let request_a = PtcRequest {
            code: "import asyncio\nimport pathlib\npathlib.Path(\"a-started.txt\").write_text(\"1\", encoding=\"utf-8\")\nawait asyncio.sleep(5)".to_string(),
            tools: Vec::new(),
        };
        let request_b = PtcRequest {
            code: "import asyncio\nimport pathlib\npathlib.Path(\"b-started.txt\").write_text(\"1\", encoding=\"utf-8\")\nawait asyncio.sleep(0.5)\nreturn \"ok-b\"".to_string(),
            tools: Vec::new(),
        };
        let token_a = CancellationToken::new();
        let cancel_token = token_a.clone();
        let started_a = dir_a.join("a-started.txt");
        let cancel_task = tokio::spawn(async move {
            for _ in 0..150 {
                if started_a.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            cancel_token.cancel();
        });
        let control_a = PtcExecutionControl {
            timeout: Duration::from_secs(5),
            cancellation: Some(token_a),
        };
        let control_b = PtcExecutionControl {
            timeout: Duration::from_secs(5),
            cancellation: None,
        };
        let (result_a, result_b) = tokio::join!(
            PtcSession::run_with_control(
                &interpreter,
                &request_a,
                Some(dir_a.as_path()),
                &EchoReadDispatcher,
                Some(ProcessTreeKiller::new()),
                control_a,
            ),
            PtcSession::run_with_control(
                &interpreter,
                &request_b,
                Some(dir_b.as_path()),
                &EchoReadDispatcher,
                Some(ProcessTreeKiller::new()),
                control_b,
            ),
        );
        let _ = cancel_task.await;
        assert_eq!(result_a.expect_err("A 应被取消"), PtcError::Cancelled);
        let output_b = result_b.expect("B 不应受 A 取消影响");
        assert_eq!(output_b.output, "ok-b");
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
    }

    #[tokio::test]
    async fn session_should_clean_descendant_process_on_normal_finish() {
        let Ok(interpreter) = detect_system_python_interpreter() else {
            return;
        };
        let dir = unique_temp_dir("normal-cleanup");
        let request = PtcRequest {
            code: "import asyncio\nimport os\nimport subprocess\nimport sys\nimport time\nchild_code = \"import pathlib, time; pathlib.Path('child-started.txt').write_text('1'); time.sleep(1.0); pathlib.Path('child-alive.txt').write_text('1')\"\nsubprocess.Popen([sys.executable, \"-c\", child_code])\ndeadline = time.time() + 3\nwhile not os.path.exists(\"child-started.txt\") and time.time() < deadline:\n    await asyncio.sleep(0.02)\nprint(\"parent-done\")".to_string(),
            tools: Vec::new(),
        };
        let output = PtcSession::run_with_control(
            &interpreter,
            &request,
            Some(dir.as_path()),
            &EchoReadDispatcher,
            None,
            PtcExecutionControl {
                timeout: Duration::from_secs(10),
                cancellation: None,
            },
        )
        .await
        .expect("正常结束应成功");
        assert!(output.text.contains("parent-done"), "text={:?}", output.text);
        tokio::time::sleep(Duration::from_millis(1300)).await;
        assert!(
            dir.join("child-started.txt").exists(),
            "测试前提：子进程应确实启动过"
        );
        assert!(
            !dir.join("child-alive.txt").exists(),
            "正常结束后残留的后代进程仍存活"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
