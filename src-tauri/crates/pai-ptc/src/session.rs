//! PTC 会话：拼源码、起子进程、逐行 NDJSON 事件循环与嵌套工具分发。

use std::collections::HashSet;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use pai_exec::ProcessTreeKiller;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use crate::interpreter::PythonInterpreter;
use crate::process::{self, TempScript, PRINTS_BYTES_CAP, STDERR_BYTES_CAP};
use crate::protocol::{encode_host_line, parse_event_line, HostToPython, PythonEvent};
use crate::wrapper::generate_wrappers;
use crate::{PtcError, PtcTool, PYTHON_RPC_CLIENT_SOURCE, PYTHON_RUNTIME_SOURCE};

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
        let wrappers = generate_wrappers(&request.tools)?;
        let script_source = build_script_source(&wrappers.source, &request.code);
        let temp_script = TempScript::create(&script_source).await?;
        let result = run_script(
            interpreter,
            temp_script.path(),
            cwd,
            dispatcher,
            &request.tools,
            killer,
        )
        .await;
        temp_script.cleanup().await;
        result
    }
}

fn build_script_source(wrappers_source: &str, user_code: &str) -> String {
    let mut source = String::new();
    source.push_str("# --- host rpc client ---\n");
    source.push_str(PYTHON_RPC_CLIENT_SOURCE);
    source.push_str("\n\n# --- generated wrappers ---\n");
    source.push_str(wrappers_source);
    source.push_str("\n\n# --- runtime ---\n");
    source.push_str(PYTHON_RUNTIME_SOURCE);
    source.push_str("\n\nasync def user_main():\n");
    let normalized = user_code.replace("\r\n", "\n").replace('\r', "\n");
    let mut wrote_line = false;
    for line in normalized.lines() {
        if line.trim().is_empty() {
            source.push('\n');
            continue;
        }
        source.push_str("    ");
        source.push_str(line);
        source.push('\n');
        wrote_line = true;
    }
    if !wrote_line {
        source.push_str("    pass\n");
    }
    source.push_str("\nimport asyncio\nasyncio.run(_runtime_main(user_main))\n");
    source
}

async fn run_script(
    interpreter: &PythonInterpreter,
    script: &Path,
    cwd: Option<&Path>,
    dispatcher: &dyn ToolDispatcher,
    tools: &[PtcTool],
    killer: Option<Arc<ProcessTreeKiller>>,
) -> Result<PtcOutput, PtcError> {
    let allowed_names: HashSet<String> = tools.iter().map(|tool| tool.name.clone()).collect();
    let mut process = process::spawn_python_process(interpreter, script, cwd, killer)?;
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

    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).await;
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
        let event = match parse_event_line(&line) {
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
            }
            PythonEvent::Error { message, traceback } => {
                error_event = Some((message, traceback));
                stdin.take();
            }
            PythonEvent::ToolCall { id, tool, params } => {
                let outcome = if allowed_names.contains(&tool) {
                    dispatcher.dispatch(&tool, params).await
                } else {
                    ToolCallOutcome::error(format!("工具 `{tool}` 不在本会话 PTC 可调用范围"))
                };
                let host_message = HostToPython::ToolResult {
                    id,
                    content: outcome.content,
                    is_error: outcome.is_error,
                };
                let encoded = encode_host_line(&host_message)?;
                let Some(stdin_writer) = stdin.as_mut() else {
                    loop_error = Some(PtcError::Io("Python 输入通道已关闭".to_string()));
                    break;
                };
                if let Err(err) = stdin_writer.write_all(encoded.as_bytes()).await {
                    loop_error = Some(PtcError::Io(format!("写入 Python 输入失败：{err}")));
                    break;
                }
                if let Err(err) = stdin_writer.flush().await {
                    loop_error = Some(PtcError::Io(format!("刷新 Python 输入失败：{err}")));
                    break;
                }
            }
        }
    }
    let status = process
        .child
        .wait()
        .await
        .map_err(|err| PtcError::Io(format!("等待 Python 子进程失败：{err}")))?;
    let stderr_text = stderr_task.await.unwrap_or_default();
    if let Some(err) = loop_error {
        return Err(err);
    }
    if let Some((message, traceback)) = error_event {
        return Err(PtcError::PythonExecution { message, traceback });
    }
    if !status.success() {
        let exit_code = status.code();
        let stderr_tail = tail_text(&stderr_text, 4096);
        return Err(PtcError::ProcessExited {
            code: exit_code,
            stderr: stderr_tail,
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

    struct EchoReadDispatcher;

    impl ToolDispatcher for EchoReadDispatcher {
        fn dispatch(
            &self,
            tool: &str,
            params: Value,
        ) -> Pin<Box<dyn Future<Output = ToolCallOutcome> + Send + '_>> {
            let tool = tool.to_string();
            Box::pin(async move {
                let path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                ToolCallOutcome::text(format!("{tool}:{path}"))
            })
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
        match error {
            PtcError::PythonExecution { message, traceback } => {
                assert!(message.contains("boom"), "message={message}");
                assert!(traceback.contains("RuntimeError"), "traceback={traceback}");
            }
            other => panic!("应返回 PythonExecution，实际：{other:?}"),
        }
    }
}
