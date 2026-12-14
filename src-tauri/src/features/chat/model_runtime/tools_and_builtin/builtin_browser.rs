// 内置浏览器工具面的 Tauri 侧薄壳：工具定义由 `browser-tools` crate 单源维护，
// 调用一律转发给 `browser-tools::execute_tool`；本文件不再实现任何浏览器操作。
//
// 最终工具面 9 条：`browser_operate`（脚本）+ snapshot / inspect / console_logs /
// network 四条观察工具 + set_device + pick_element + `browser_gif_start` /
// `browser_gif_stop` 两条演示录制（模型要自己产出演示动图，面板录制按钮它点不到）。
// 命令面（`features/browser.rs`）一条不删，前端面板、地址栏与录制按钮仍走
// `#[tauri::command]`。
//
// 可见性在 `tool_policy.rs` 的策略表里（本地会话档），本文件只管定义与转发。

// 全部 browser 工具名与定义由 `browser-tools` crate 单源维护。
use browser_tools::{browser_tool_spec, ToolContext, BROWSER_TOOL_NAMES};

fn browser_tool_definition(tool_name: &str) -> ProviderToolDefinition {
    let Some(spec) = browser_tool_spec(tool_name) else {
        return ProviderToolDefinition::new(
            tool_name,
            "",
            serde_json::json!({ "type": "object", "properties": {} }),
        );
    };
    ProviderToolDefinition::new(spec.name, spec.description, spec.parameters)
}

fn browser_tool_definitions() -> Vec<ProviderToolDefinition> {
    BROWSER_TOOL_NAMES
        .iter()
        .map(|name| browser_tool_definition(name))
        .collect()
}

/// 一个 browser 工具的执行体：定义按名查表，执行统一交给 `browser-tools`。
#[derive(Clone)]
struct BuiltinBrowserTool {
    app_state: AppState,
    tool_name: String,
    /// 当前会话 id：截图与 `.cpuprofile` 落在该会话自己的附件目录。
    conversation_id: Option<String>,
    /// 浏览器实例键（队长会话 id）：主会话取自身、队员会话取队长；缺失即工具层报错。
    browser_instance_key: Option<String>,
}

impl RuntimeToolMetadata for BuiltinBrowserTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        browser_tool_definition(&self.tool_name)
    }
}

impl RuntimeToolDyn for BuiltinBrowserTool {
    fn name(&self) -> String {
        self.tool_name.clone()
    }

    fn timeout_override(&self, _args_json: &str) -> Option<std::time::Duration> {
        // 脚本整段默认 120 秒、上限 600 秒，工具层超时要留在脚本预算之外。
        match self.tool_name.as_str() {
            "browser_operate" => Some(std::time::Duration::from_secs(660)),
            _ => None,
        }
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        let app_state = self.app_state.clone();
        let tool_name = self.tool_name.clone();
        let conversation_id = self.conversation_id.clone();
        let browser_instance_key = self.browser_instance_key.clone();
        Box::pin(async move {
            let args: Value = if args_json.trim().is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(&args_json).map_err(|err| {
                    format!("参数错误：参数不是合法 JSON（{err}）。\n下一步：按该工具的参数表重新给出参数。")
                })?
            };
            let screenshot_dir = browser_screenshot_dir(&app_state.data_path, conversation_id.as_deref());
            let value = dispatch_browser_tool(
                &tool_name,
                &args,
                screenshot_dir,
                conversation_id,
                browser_instance_key,
            )
            .await?;
            Ok(provider_tool_result_from_value(&tool_name, value))
        })
    }
}

/// 脚本截图的落盘目录：会话自己的附件目录下的 `browser-screenshots/`。
///
/// 会话附件目录是 `<app_root>/chat/conversations/<conversation_id>/downloads`
/// （`conversation_downloads_dir_from_data_path`，附件按会话隔离，压缩/删除时按会话清理），
/// 截图挂在它下面，和会话一起回收。会话 id 缺失或不合法（无主调用、测试）时返回 `None`，
/// 由工具层只回图不落盘。禁止落到 `app_data_dir()`——那是 Tauri 宿主给的目录，不属于 PAI 数据根。
fn browser_screenshot_dir(data_path: &PathBuf, conversation_id: Option<&str>) -> Option<PathBuf> {
    let conversation_id = conversation_id.map(str::trim).filter(|id| !id.is_empty())?;
    conversation_downloads_dir_from_data_path(data_path, conversation_id)
        .ok()
        .map(|dir| dir.join("browser-screenshots"))
}

async fn dispatch_browser_tool(
    tool_name: &str,
    args: &Value,
    screenshot_dir: Option<PathBuf>,
    conversation_id: Option<String>,
    browser_instance_key: Option<String>,
) -> Result<Value, String> {
    let ctx = ToolContext {
        screenshot_dir,
        conversation_id,
        browser_instance_key,
    };
    browser_tools::execute_tool(tool_name, args, &ctx).await
}

#[cfg(test)]
mod builtin_browser_tests {
    use super::*;

    #[test]
    fn definitions_cover_the_final_nine_names() {
        assert_eq!(BROWSER_TOOL_NAMES.len(), 9);
        let definitions = browser_tool_definitions();
        assert_eq!(definitions.len(), 9);
        let mut names: Vec<&str> = definitions
            .iter()
            .map(|definition| definition.name.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 9, "工具名必须不重复");
        for definition in &definitions {
            assert!(
                definition.description.contains("何时用")
                    && definition.description.contains("何时不用"),
                "{} 描述缺「何时用 / 何时不用」段",
                definition.name
            );
            assert_eq!(
                definition.parameters.get("type").and_then(Value::as_str),
                Some("object"),
                "{} 参数 schema 必须是 object",
                definition.name
            );
        }
    }

    #[test]
    fn schemas_should_expose_required_params() {
        let operate = browser_tool_definition("browser_operate");
        let required = operate
            .parameters
            .get("required")
            .and_then(Value::as_array)
            .expect("operate 必须有 required");
        assert!(required.iter().any(|value| value.as_str() == Some("script")));

        let inspect = browser_tool_definition("browser_inspect");
        assert!(
            inspect.parameters.get("anyOf").is_some(),
            "inspect 的 selector/uid 二选一必须写进 schema"
        );

        let network = browser_tool_definition("browser_network");
        let properties = network
            .parameters
            .get("properties")
            .and_then(Value::as_object)
            .expect("network 必须有 properties");
        assert!(properties.contains_key("requestId"));
        assert!(properties.contains_key("filter"));

        let set_device = browser_tool_definition("browser_set_device");
        let required = set_device
            .parameters
            .get("required")
            .and_then(Value::as_array)
            .expect("set_device 必须有 required");
        assert!(required.iter().any(|value| value.as_str() == Some("device")));

        let pick = browser_tool_definition("browser_pick_element");
        let required = pick
            .parameters
            .get("required")
            .and_then(Value::as_array)
            .expect("pick_element 必须有 required");
        assert!(required.iter().any(|value| value.as_str() == Some("x")));
        assert!(required.iter().any(|value| value.as_str() == Some("y")));
    }

    #[tokio::test]
    async fn dispatch_should_reject_missing_script_before_touching_browser() {
        let err = dispatch_browser_tool(
            "browser_operate",
            &serde_json::json!({}),
            None,
            None,
            None,
        )
        .await
        .expect_err("缺 script 必须报错");
        assert!(err.contains("script"), "原样：{err}");
        assert!(err.contains("下一步"), "原样：{err}");
    }

    #[tokio::test]
    async fn dispatch_should_reject_double_target_without_browser() {
        let err = dispatch_browser_tool(
            "browser_inspect",
            &serde_json::json!({ "selector": "#a", "uid": "n1" }),
            None,
            None,
            None,
        )
        .await
        .expect_err("selector 与 uid 同给必须报错");
        assert!(err.contains("二选一"), "原样：{err}");
    }

    #[test]
    fn screenshot_dir_should_live_in_conversation_attachment_dir() {
        let data_path = std::path::PathBuf::from("E:/pai-data/config");
        let dir = browser_screenshot_dir(&data_path, Some(" conv-1 "))
            .expect("有会话 id 就应该有截图目录");
        let normalized = dir.to_string_lossy().replace('\\', "/");
        assert!(
            normalized.ends_with("chat/conversations/conv-1/downloads/browser-screenshots"),
            "截图必须落在会话自己的附件目录下：{normalized}"
        );
        assert!(
            !normalized.contains("ai.easycall.app") && !normalized.contains("Roaming"),
            "不得落到 Tauri 宿主数据目录：{normalized}"
        );
        assert!(browser_screenshot_dir(&data_path, None).is_none(), "无会话时不落盘");
        assert!(browser_screenshot_dir(&data_path, Some("   ")).is_none(), "空会话 id 不落盘");
        assert!(
            browser_screenshot_dir(&data_path, Some("../evil")).is_none(),
            "带路径分隔或上跳的会话 id 必须被拒，不能拼进写盘路径"
        );
    }

    #[test]
    fn browser_tools_should_be_hidden_from_remote_sessions() {
        for name in BROWSER_TOOL_NAMES {
            assert!(
                builtin_tool_runtime_unavailable_reason(
                    name,
                    RuntimeToolOriginScope::RemotePrivate,
                    true,
                    false,
                    false,
                    false,
                    false,
                    false,
                )
                .is_some(),
                "{name} 在远程私聊会话必须不可见"
            );
            assert!(
                builtin_tool_runtime_unavailable_reason(
                    name,
                    RuntimeToolOriginScope::Local,
                    true,
                    true,
                    false,
                    false,
                    false,
                    false,
                )
                .is_none(),
                "{name} 在本地会话必须可见"
            );
        }
    }
}
