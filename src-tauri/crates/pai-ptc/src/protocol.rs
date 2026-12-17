//! Python 与宿主之间的 NDJSON 协议（一行一条 JSON）。
//!
//! 宿主 → Python：`tool_result{id,content,is_error}`。
//! Python → 宿主：`tool_call{id,tool,params}`、`complete{output}`、`error{message,traceback}`、
//! `progress{message}`、`execution_progress{line}`；非协议 JSON 的 stdout 行归为
//! [`PythonEvent::Stdout`]（用户 `print` 输出），由宿主收集后拼进最终输出前。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::PtcError;

/// 宿主 → Python 消息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostToPython {
    /// 对 Python 发来的 `tool_call` 的应答。`is_error` 为真时 Python 侧抛 `ToolError`。
    ToolResult {
        id: u32,
        content: String,
        is_error: bool,
    },
    /// 宿主请求中止当前脚本：Python 侧取消用户协程并正常退出，不输出 error/traceback。
    Abort,
}

/// Python → 宿主事件（解析一行 stdout 的结果）。
#[derive(Debug, Clone, PartialEq)]
pub enum PythonEvent {
    /// Python 请求宿主执行一个工具。
    ToolCall {
        id: u32,
        tool: String,
        params: Value,
    },
    /// 用户代码正常结束；`output` 是 `user_main` 的返回值（无返回值时为空串）。
    Complete {
        output: String,
    },
    /// 用户代码抛异常或运行时错误；`traceback` 是格式化后的栈。
    Error {
        message: String,
        traceback: String,
    },
    /// 运行时发出的普通进度消息。
    Progress {
        message: String,
    },
    /// 行级执行进度（`sys.settrace` 产出行号）。
    ExecutionProgress {
        line: u32,
    },
    /// 非协议行的 stdout（用户 `print` 等），宿主拼进最终输出之前。
    Stdout(String),
}

/// 把一条宿主消息编码成一行 NDJSON（含结尾换行）。
pub fn encode_host_line(message: &HostToPython) -> Result<String, PtcError> {
    let mut line = serde_json::to_string(message)
        .map_err(|err| PtcError::Protocol(format!("序列化宿主消息失败：{err}")))?;
    line.push('\n');
    Ok(line)
}

/// 解析 Python 子进程 stdout 的一行。
///
/// 非 JSON、或 JSON 但不是已知协议消息（例如用户自己 `print('{"a":1}')`）一律归为
/// [`PythonEvent::Stdout`]，不报错；只有声明了已知 `type` 但字段缺失或类型不符时才
/// 返回 [`PtcError::Protocol`]。
pub fn parse_event_line(line: &str) -> Result<PythonEvent, PtcError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(PythonEvent::Stdout(String::new()));
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        return Ok(PythonEvent::Stdout(trimmed.to_string()));
    };
    let Some(kind) = value.get("type").and_then(Value::as_str) else {
        return Ok(PythonEvent::Stdout(trimmed.to_string()));
    };
    match kind {
        "tool_call" => {
            let id = require_u32(&value, "id", kind)?;
            let tool = require_string(&value, "tool", kind)?;
            let params = match value.get("params") {
                None | Some(Value::Null) => Value::Object(serde_json::Map::new()),
                Some(Value::Object(map)) => Value::Object(map.clone()),
                Some(_) => return Err(protocol_error(kind, "字段 params 必须是对象")),
            };
            Ok(PythonEvent::ToolCall { id, tool, params })
        }
        "complete" => {
            let output = optional_string(&value, "output", kind)?.unwrap_or_default();
            Ok(PythonEvent::Complete { output })
        }
        "error" => {
            let message = require_string(&value, "message", kind)?;
            let traceback = optional_string(&value, "traceback", kind)?.unwrap_or_default();
            Ok(PythonEvent::Error { message, traceback })
        }
        "progress" => {
            let message = require_string(&value, "message", kind)?;
            Ok(PythonEvent::Progress { message })
        }
        "execution_progress" => {
            let line = require_u32(&value, "line", kind)?;
            Ok(PythonEvent::ExecutionProgress { line })
        }
        _ => Ok(PythonEvent::Stdout(trimmed.to_string())),
    }
}

fn protocol_error(kind: &str, detail: impl Into<String>) -> PtcError {
    PtcError::Protocol(format!("{kind}：{}", detail.into()))
}

fn require_u32(value: &Value, field: &str, kind: &str) -> Result<u32, PtcError> {
    value
        .get(field)
        .and_then(Value::as_u64)
        .and_then(|raw| u32::try_from(raw).ok())
        .ok_or_else(|| protocol_error(kind, format!("字段 {field} 缺失或不是无符号整数")))
}

fn require_string(value: &Value, field: &str, kind: &str) -> Result<String, PtcError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| protocol_error(kind, format!("字段 {field} 缺失或不是字符串")))
}

fn optional_string(value: &Value, field: &str, kind: &str) -> Result<Option<String>, PtcError> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(protocol_error(kind, format!("字段 {field} 不是字符串"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn protocol_should_encode_host_tool_result_line() {
        let line = encode_host_line(&HostToPython::ToolResult {
            id: 7,
            content: "hello".to_string(),
            is_error: true,
        })
        .expect("encode host message");
        assert!(line.ends_with('\n'));
        let parsed: Value = serde_json::from_str(line.trim()).expect("valid json line");
        assert_eq!(parsed["type"], "tool_result");
        assert_eq!(parsed["id"], 7);
        assert_eq!(parsed["content"], "hello");
        assert_eq!(parsed["is_error"], true);
    }

    #[test]
    fn protocol_should_encode_host_abort_line() {
        let line = encode_host_line(&HostToPython::Abort).expect("encode abort message");
        assert!(line.ends_with('\n'));
        let parsed: Value = serde_json::from_str(line.trim()).expect("valid json line");
        assert_eq!(parsed["type"], "abort");
    }

    #[test]
    fn protocol_should_parse_tool_call_event() {
        let line = json!({
            "type": "tool_call",
            "id": 3,
            "tool": "read",
            "params": {"path": "C:/a.txt"},
        })
        .to_string();
        assert_eq!(
            parse_event_line(&line).expect("parse tool_call"),
            PythonEvent::ToolCall {
                id: 3,
                tool: "read".to_string(),
                params: json!({"path": "C:/a.txt"}),
            }
        );
    }

    #[test]
    fn protocol_should_default_missing_params_to_empty_object() {
        let line = json!({"type": "tool_call", "id": 1, "tool": "recall"}).to_string();
        assert_eq!(
            parse_event_line(&line).expect("parse tool_call"),
            PythonEvent::ToolCall {
                id: 1,
                tool: "recall".to_string(),
                params: json!({}),
            }
        );
    }

    #[test]
    fn protocol_should_parse_complete_error_progress_and_trace_events() {
        assert_eq!(
            parse_event_line(r#"{"type":"complete","output":"结果"}"#).expect("complete"),
            PythonEvent::Complete {
                output: "结果".to_string()
            }
        );
        assert_eq!(
            parse_event_line(r#"{"type":"error","message":"boom","traceback":"Traceback ..."}"#)
                .expect("error"),
            PythonEvent::Error {
                message: "boom".to_string(),
                traceback: "Traceback ...".to_string(),
            }
        );
        assert_eq!(
            parse_event_line(r#"{"type":"progress","message":"step 1"}"#).expect("progress"),
            PythonEvent::Progress {
                message: "step 1".to_string()
            }
        );
        assert_eq!(
            parse_event_line(r#"{"type":"execution_progress","line":12,"total_lines":0}"#)
                .expect("execution_progress"),
            PythonEvent::ExecutionProgress { line: 12 }
        );
    }

    #[test]
    fn protocol_should_treat_plain_output_as_stdout_event() {
        assert_eq!(
            parse_event_line("hello from python\n").expect("plain line"),
            PythonEvent::Stdout("hello from python".to_string())
        );
        assert_eq!(
            parse_event_line(r#"{"type":"custom","text":"x"}"#).expect("unknown json"),
            PythonEvent::Stdout(r#"{"type":"custom","text":"x"}"#.to_string())
        );
        assert_eq!(
            parse_event_line("   \n").expect("blank line"),
            PythonEvent::Stdout(String::new())
        );
    }

    #[test]
    fn protocol_should_reject_malformed_known_event() {
        let invalid_id = r#"{"type":"tool_call","id":"abc","tool":"read","params":{}}"#;
        assert!(matches!(
            parse_event_line(invalid_id),
            Err(PtcError::Protocol(_))
        ));
        let invalid_params = r#"{"type":"tool_call","id":1,"tool":"read","params":[1,2]}"#;
        assert!(matches!(
            parse_event_line(invalid_params),
            Err(PtcError::Protocol(_))
        ));
        let missing_message = r#"{"type":"error","traceback":"x"}"#;
        assert!(matches!(
            parse_event_line(missing_message),
            Err(PtcError::Protocol(_))
        ));
    }
}
