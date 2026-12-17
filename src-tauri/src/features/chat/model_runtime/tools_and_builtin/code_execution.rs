// `code_execution` 内置工具：模型写 Python 协程体，子进程里运行，
// 需要调用本会话已装配工具时经 NDJSON RPC 回宿主执行。

use pai_ptc::interpreter::PythonInterpreter;
use pai_ptc::session::{
    PtcExecutionControl, PtcRequest, PtcSession, ToolCallOutcome, ToolDispatcher,
};
use pai_ptc::PtcTool;

const CODE_EXECUTION_TOOL_NAME: &str = "code_execution";
const CODE_EXECUTION_DEFAULT_SUMMARY: &str = "执行 Python 脚本";
const CODE_EXECUTION_TIMEOUT: std::time::Duration = pai_ptc::session::PTC_DEFAULT_TIMEOUT;
const CODE_EXECUTION_NESTED_TOOL_TIMEOUT: std::time::Duration = CODE_EXECUTION_TIMEOUT;

/// 禁止在 Python 脚本里嵌套调用的工具名：会话控制/交互、独占桌面、多模态与外发。
const PTC_EXCLUDED_TOOL_NAMES: &[&str] = &[
    "code_execution",
    "question",
    "wrap_up",
    "mark_chapter",
    "plan",
    "update_todo",
    "timer",
    "progress",
    "delegate",
    "operate",
    "windows",
    "read_media",
    "image_generate",
    "image_edit",
    "image_to_video",
    "submit_discussion",
    "remote_im_send",
    "contact_send_files",
];

fn ptc_nested_tool_allowed(tool_name: &str) -> bool {
    let normalized = tool_name.trim().to_ascii_lowercase();
    if normalized.is_empty() || PTC_EXCLUDED_TOOL_NAMES.contains(&normalized.as_str()) {
        return false;
    }
    !(normalized.starts_with("browser_")
        || normalized.starts_with("team_")
        || normalized.starts_with("kanban_"))
}

fn code_execution_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        CODE_EXECUTION_TOOL_NAME,
        "用 Python 协程执行脚本来批量或组合调用工具。\n\
脚本体是 async Python；当前会话允许在脚本里调用的已装配工具会自动生成同名 async 函数，例如 result = await read(path=\"...\")，也可用 await call_tool(\"工具原名\", {...})。\n\
print() 会被收集并拼进输出；没有可用工具时也能当计算器。\n\
description 用一句话说明这段脚本要干什么，用于界面工具行摘要；不填时按默认摘要展示。\n\
失败会返回异常与 traceback；单次执行超时由宿主限制，不能自行延长。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "code": {
                    "type": "string",
                    "description": "要执行的 Python 协程体源码，例如：print(\"hi\")"
                },
                "description": {
                    "type": "string",
                    "description": "一句话说明这段脚本要干什么（用于界面工具行摘要）"
                }
            },
            "required": ["code"],
            "additionalProperties": false
        }),
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CodeExecutionArgs {
    code: String,
    #[serde(default)]
    description: Option<String>,
}

fn normalize_code_execution_summary(raw: &str) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        CODE_EXECUTION_DEFAULT_SUMMARY.to_string()
    } else {
        compact
    }
}

pub(crate) fn code_execution_tool_summary_from_args(args_json: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(args_json) else {
        return CODE_EXECUTION_DEFAULT_SUMMARY.to_string();
    };
    let raw = value
        .get("description")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    normalize_code_execution_summary(raw)
}

/// 本会话成功装配、且允许在 Python 里调用的兄弟工具快照。
struct PtcSiblingTable {
    tools: Vec<Arc<dyn RuntimeToolDyn>>,
    ptc_tools: Vec<PtcTool>,
    allowed_names: std::collections::HashSet<String>,
}

impl PtcSiblingTable {
    fn from_entries(entries: Vec<(ProviderToolDefinition, Arc<dyn RuntimeToolDyn>)>) -> Self {
        let mut tools = Vec::with_capacity(entries.len());
        let mut ptc_tools = Vec::with_capacity(entries.len());
        let mut allowed_names = std::collections::HashSet::with_capacity(entries.len());
        for (definition, executor) in entries {
            allowed_names.insert(definition.name.clone());
            ptc_tools.push(PtcTool::new(
                definition.name.clone(),
                definition.description.clone(),
                definition.parameters.clone(),
            ));
            tools.push(executor);
        }
        Self {
            tools,
            ptc_tools,
            allowed_names,
        }
    }
}

/// 装配层为 `code_execution` 构造执行器时传入的解释器探测结果与兄弟工具快照。
struct PtcExecutorBuildInput {
    interpreter: Result<PythonInterpreter, String>,
    siblings: Arc<PtcSiblingTable>,
}

struct PtcNestedToolDispatcher {
    app_state: AppState,
    siblings: Arc<PtcSiblingTable>,
}

impl ToolDispatcher for PtcNestedToolDispatcher {
    fn dispatch(
        &self,
        tool: &str,
        params: serde_json::Value,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = ToolCallOutcome> + Send + '_>,
    > {
        let tool_name = tool.trim().to_string();
        let app_state = self.app_state.clone();
        let siblings = self.siblings.clone();
        Box::pin(async move {
            if !siblings.allowed_names.contains(&tool_name) {
                return ToolCallOutcome::error(format!(
                    "工具 `{tool_name}` 不在本会话 PTC 可调用范围"
                ));
            }
            let args_json = if params.is_null() {
                "{}".to_string()
            } else {
                params.to_string()
            };
            match call_runtime_tool_by_name_with_default_timeout(
                &siblings.tools,
                &tool_name,
                &args_json,
                CODE_EXECUTION_NESTED_TOOL_TIMEOUT,
            )
            .await
            {
                Ok(result) => {
                    let projected =
                        project_provider_tool_result(Some(&app_state), &tool_name, &result);
                    if result.is_error {
                        ToolCallOutcome::error(projected.text)
                    } else {
                        ToolCallOutcome::text(projected.text)
                    }
                }
                Err(err) => ToolCallOutcome::error(err),
            }
        })
    }
}

struct BuiltinCodeExecutionTool {
    app_state: AppState,
    session_id: String,
    interpreter: PythonInterpreter,
    siblings: Arc<PtcSiblingTable>,
}

impl RuntimeToolMetadata for BuiltinCodeExecutionTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        code_execution_provider_tool_definition()
    }
}

impl RuntimeValueTool for BuiltinCodeExecutionTool {
    const NAME: &'static str = CODE_EXECUTION_TOOL_NAME;
    type Args = CodeExecutionArgs;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        Some(CODE_EXECUTION_TIMEOUT)
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let args_payload = serde_json::to_string(&args).unwrap_or_default();
            let summary = code_execution_tool_summary_from_args(&args_payload);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具={} 摘要={} 代码长度={}",
                CODE_EXECUTION_TOOL_NAME,
                summary,
                args.code.chars().count()
            ));
            let normalized_session = normalize_terminal_tool_session_id(&self.session_id);
            let cwd = resolve_terminal_cwd(&self.app_state, &normalized_session, None)
                .map_err(ToolInvokeError::from)?;
            let dispatcher = PtcNestedToolDispatcher {
                app_state: self.app_state.clone(),
                siblings: self.siblings.clone(),
            };
            let request = PtcRequest {
                code: args.code,
                tools: self.siblings.ptc_tools.clone(),
            };
            let killer = current_exec_tool_killer();
            let control = PtcExecutionControl {
                timeout: CODE_EXECUTION_TIMEOUT,
                cancellation: current_exec_cancellation_token(),
            };
            let result = PtcSession::run_with_control(
                &self.interpreter,
                &request,
                Some(cwd.as_path()),
                &dispatcher,
                killer,
                control,
            )
            .await
            .map(|output| serde_json::Value::String(output.text))
            .map_err(|err| ToolInvokeError::from(err.to_string()));
            match &result {
                Ok(value) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具={} 结果={}",
                    CODE_EXECUTION_TOOL_NAME,
                    debug_value_snippet(value, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 {} 执行失败 错误={err}",
                    CODE_EXECUTION_TOOL_NAME
                )),
            }
            result
        })
    }
}

#[cfg(test)]
mod code_execution_tests {
    use super::*;

    #[test]
    fn code_execution_schema_should_keep_description_optional() {
        let definition = code_execution_provider_tool_definition();
        assert_eq!(definition.name, "code_execution");
        let properties = definition
            .parameters
            .get("properties")
            .and_then(serde_json::Value::as_object)
            .expect("schema 应有 properties");
        assert!(properties.contains_key("code"));
        assert!(properties.contains_key("description"));
        let required = definition
            .parameters
            .get("required")
            .and_then(serde_json::Value::as_array)
            .expect("schema 应有 required");
        assert!(required.iter().any(|value| value == "code"));
        assert!(!required.iter().any(|value| value == "description"));
    }

    #[test]
    fn code_execution_summary_should_fallback_without_error() {
        for args in [
            "{}",
            r#"{"code":"print(1)"}"#,
            r#"{"code":"print(1)","description":"   "}"#,
            r#"{"code":"print(1)","description":123}"#,
            "not-json",
            "",
        ] {
            assert_eq!(
                code_execution_tool_summary_from_args(args),
                CODE_EXECUTION_DEFAULT_SUMMARY,
                "args={args}"
            );
        }
        assert_eq!(
            code_execution_tool_summary_from_args(
                r#"{"code":"print(1)","description":" 读取配置\n并汇总 "}"#
            ),
            "读取配置 并汇总"
        );
    }

    #[test]
    fn ptc_nested_allow_list_should_exclude_session_and_device_tools() {
        for denied in [
            "code_execution",
            "question",
            "update_todo",
            "operate",
            "windows",
            "read_media",
            "image_generate",
            "submit_discussion",
            "remote_im_send",
            "contact_send_files",
            "browser_operate",
            "team_report",
            "kanban_upsert",
        ] {
            assert!(!ptc_nested_tool_allowed(denied), "{denied} 不应允许嵌套调用");
        }
        for allowed in ["read", "write", "exec", "server", "fetch", "recall", "remember", "config"] {
            assert!(ptc_nested_tool_allowed(allowed), "{allowed} 应允许嵌套调用");
        }
    }

    #[derive(serde::Deserialize)]
    struct SiblingReadArgs {
        path: String,
    }

    struct SiblingReadTool;

    impl RuntimeToolMetadata for SiblingReadTool {
        fn provider_tool_definition(&self) -> ProviderToolDefinition {
            ProviderToolDefinition::new(
                "read",
                "读取文件",
                serde_json::json!({
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }),
            )
        }
    }

    impl RuntimeValueTool for SiblingReadTool {
        const NAME: &'static str = "read";
        type Args = SiblingReadArgs;
        type Error = String;

        fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, String> {
            Box::pin(async move {
                Ok(serde_json::Value::String(format!("read:{}", args.path)))
            })
        }
    }

    #[test]
    fn code_execution_timeout_override_should_be_300_seconds() {
        assert_eq!(CODE_EXECUTION_TIMEOUT.as_secs(), 300);
        assert_eq!(CODE_EXECUTION_NESTED_TOOL_TIMEOUT, CODE_EXECUTION_TIMEOUT);
        assert_eq!(
            <BuiltinCodeExecutionTool as RuntimeValueTool>::timeout_override("{}"),
            Some(CODE_EXECUTION_TIMEOUT)
        );
    }

    #[tokio::test]
    async fn builtin_code_execution_should_run_python_call_sibling_tool() {
        let Ok(interpreter) = pai_ptc::interpreter::detect_system_python_interpreter() else {
            return;
        };
        let state = crate::tests::test_chat_runtime_state();
        let siblings = Arc::new(PtcSiblingTable::from_entries(vec![(
            SiblingReadTool.provider_tool_definition(),
            Arc::new(SiblingReadTool) as Arc<dyn RuntimeToolDyn>,
        )]));
        let tool = BuiltinCodeExecutionTool {
            app_state: state,
            session_id: "code-execution-test-session".to_string(),
            interpreter,
            siblings,
        };
        let value = tool
            .call_typed(CodeExecutionArgs {
                code: "print(\"hi\")\nres = await read(path=\"C:/a.txt\")\nreturn res"
                    .to_string(),
                description: Some("读取文件".to_string()),
            })
            .await
            .expect("code_execution 最小闭环应成功");
        let text = value.as_str().expect("输出应为字符串");
        assert!(text.contains("hi"), "text={text}");
        assert!(text.contains("read:C:/a.txt"), "text={text}");
    }

    #[tokio::test]
    async fn builtin_code_execution_large_output_should_be_projected_to_file() {
        let Ok(interpreter) = pai_ptc::interpreter::detect_system_python_interpreter() else {
            return;
        };
        let state = crate::tests::test_chat_runtime_state();
        let workspace_path = state.llm_workspace_path.clone();
        let tool = BuiltinCodeExecutionTool {
            app_state: state.clone(),
            session_id: "code-execution-test-session".to_string(),
            interpreter,
            siblings: Arc::new(PtcSiblingTable::from_entries(Vec::new())),
        };
        let value = tool
            .call_typed(CodeExecutionArgs {
                code: "print(\"x\" * 60000)".to_string(),
                description: None,
            })
            .await
            .expect("大输出脚本应成功返回");
        let output = value.as_str().expect("输出应为字符串");
        assert!(output.len() > 48_000, "output_len={}", output.len());

        let result = ProviderToolResult::text(output.to_string());
        let projected =
            project_provider_tool_result(Some(&state), CODE_EXECUTION_TOOL_NAME, &result);
        assert!(projected.metadata.truncated, "超过投影预算应标记截断");
        assert!(
            projected.text.contains("Full output saved to:"),
            "投影结果应带完整输出落盘提示"
        );
        let output_dir = workspace_path.join("tool-output");
        let entries = std::fs::read_dir(&output_dir)
            .expect("应生成 tool-output 目录")
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1, "应落盘一个完整输出文件");
        let full_text = std::fs::read_to_string(entries[0].path()).expect("读取完整输出");
        assert!(full_text.contains(&"x".repeat(1000)), "落盘文件应保存完整输出");
        let _ = std::fs::remove_dir_all(&workspace_path);
    }

    #[tokio::test]
    async fn builtin_code_execution_should_return_utf8_chinese_output() {
        let Ok(interpreter) = pai_ptc::interpreter::detect_system_python_interpreter() else {
            return;
        };
        let state = crate::tests::test_chat_runtime_state();
        let tool = BuiltinCodeExecutionTool {
            app_state: state.clone(),
            session_id: "code-execution-test-session".to_string(),
            interpreter,
            siblings: Arc::new(PtcSiblingTable::from_entries(Vec::new())),
        };
        let value = tool
            .call_typed(CodeExecutionArgs {
                code: "print(\"你好\")".to_string(),
                description: None,
            })
            .await
            .expect("中文输出脚本应成功返回");
        let output = value.as_str().expect("输出应为字符串");
        assert!(output.contains("你好"), "中文输出应保持 UTF-8 不乱码：{output}");
        let _ = std::fs::remove_dir_all(&state.llm_workspace_path);
    }
}
