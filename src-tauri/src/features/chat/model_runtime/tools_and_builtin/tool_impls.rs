#[derive(Debug, Clone)]
struct BuiltinFetchTool {
    app_state: AppState,
}

impl RuntimeToolMetadata for BuiltinFetchTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "fetch",
            "静态网页抓取工具。抓取网页内容并提取正文。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "url": { "type": "string", "description": "要抓取的网页地址" },
                "max_length": { "type": "integer", "description": "返回内容的最大字符数", "default": 1800 }
              },
              "required": ["url"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinFetchTool {
    const NAME: &'static str = "fetch";
    type Args = FetchToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=fetch 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        let result = builtin_fetch(&self.app_state, &args.url, args.max_length.unwrap_or(1800))
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=fetch 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 fetch 执行失败 错误={err}")),
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinWebSearchTool {
    app_state: AppState,
    /// 会话标识：只用来记住「本会话上次成功的搜索引擎」，不落盘。
    session_id: String,
}

impl RuntimeToolMetadata for BuiltinWebSearchTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "websearch",
            "搜索互联网内容。已知具体网址、只要读某一页正文时用 fetch；需要按关键词找资料时用本工具。结果里会标明来源搜索引擎。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "query": { "type": "string", "description": "搜索关键词或问题" }
              },
              "required": ["query"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinWebSearchTool {
    const NAME: &'static str = "websearch";
    type Args = WebSearchToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=websearch 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        let result = builtin_search(&self.app_state, &args.query, &self.session_id)
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=websearch 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => {
                runtime_log_error(format!("[工具] 内置工具 websearch 执行失败 错误={err}"))
            }
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinRememberTool {
    app_state: AppState,
    memory_context: MemoryAgentContext,
}

impl RuntimeToolMetadata for BuiltinRememberTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "remember",
            "保存与用户相关、长期有价值的记忆。禁止保存密码、密钥等敏感信息。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": {
                  "type": "string",
                  "enum": ["create", "update", "merge"],
                  "description": "记忆动作。create=新增一条记忆；update=更新一条已有记忆；merge=把多条旧记忆合并为一条新记忆。"
                },
                "sourceMemoryIds": {
                  "type": "array",
                  "items": { "type": "string" },
                  "description": "源记忆 ID，使用 recall 记忆板里的短编号。create 必须传空数组或省略；update 必须正好 1 个；merge 至少 2 个。"
                },
                "memory": {
                  "type": "object",
                  "description": "目标记忆内容。create 时是新记忆；update 时是 sourceMemoryIds[0] 的新版本；merge 时是多条源记忆合并后的结果。",
                  "properties": {
                    "memoryType": {
                      "type": "string",
                      "enum": ["knowledge", "skill", "emotion", "event"],
                      "description": "记忆类型。knowledge=稳定认知或事实，skill=做事方法或能力，emotion=稳定情绪偏好或态度，event=发生过的事件。"
                    },
                    "judgment": {
                      "type": "string",
                      "description": "记忆本体。用一句独立、清楚、可检索的判断句写出真正要记住的内容。"
                    },
                    "reasoning": {
                      "type": "string",
                      "description": "支撑 judgment 的依据或背景，可为空。只写理由、证据、来源，不要写流程话术。"
                    },
                    "tags": {
                      "type": "array",
                      "items": { "type": "string" },
                      "description": "检索锚点列表，用于后续命中提示板。每一项都必须是独立、紧凑、稳定、可检索的词元；不要写整句，不要写短语拼接，不要把多个语义塞进同一个 tag。"
                    }
                  },
                  "required": ["memoryType", "judgment", "tags"]
                }
              },
              "required": ["action", "memory"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinRememberTool {
    const NAME: &'static str = "remember";
    type Args = MemorySaveToolArgs;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(3))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        let args_json = serde_json::json!({
            "action": args.action,
            "sourceMemoryIds": args.source_memory_ids,
            "memory": args.memory,
        });
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=remember 参数={}",
            debug_value_snippet(&args_json, 240)
        ));
        let result = builtin_memory_save(&self.app_state, &self.memory_context, args_json)
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=remember 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => {
                runtime_log_error(format!("[工具] 内置工具 remember 执行失败 错误={err}"))
            }
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinRecallTool {
    app_state: AppState,
    memory_context: MemoryAgentContext,
}

impl RuntimeToolMetadata for BuiltinRecallTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "recall",
            "回忆记忆，并返回可直接注入提示词的记忆板。query 和 time 可选；结果应用 offset/limit 分页。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "query": { "type": "string", "description": "可选的回忆查询文本；不传或为空时返回全部可见记忆。传入时先按 query 过滤相关记忆。" },
                "time": { "type": "string", "description": "可选的时间过滤。传 YYYY 表示该年，传 YYYY-MM 表示该月，传 YYYY-MM-DD 表示该日。" },
                "offset": { "type": "integer", "minimum": 0, "description": "跳过多少条结果。默认 0。" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 50, "description": "返回多少条结果。默认 7，最大 50。" }
              },
              "required": []
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinRecallTool {
    const NAME: &'static str = "recall";
    type Args = RecallToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        let args_json = serde_json::to_value(&args).unwrap_or(Value::Null);
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=recall 参数={}",
            debug_value_snippet(&args_json, 240)
        ));
        let result = builtin_recall(
            &self.app_state,
            &self.memory_context,
            args.query.as_deref().unwrap_or(""),
            args.time.as_deref(),
            args.offset,
            args.limit,
        )
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=recall 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 recall 执行失败 错误={err}")),
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinTerminalExecTool {
    app_state: AppState,
    session_id: String,
    executor_agent_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinConfigTool {
    app_state: AppState,
}

#[derive(Debug, Clone)]
enum ConfigToolRuntimeEffect {
    None,
    McpDeploy { server_id: String },
    McpUndeploy { server_id: String },
    McpRemove { server_id: String },
    McpRestartIfEnabled { server_id: String },
    WorkspaceReload { reason: &'static str },
}

fn invalidate_config_tool_runtime_caches(state: &AppState) -> Result<(), String> {
    *state
        .cached_config
        .lock()
        .map_err(|_| "Failed to lock cached config".to_string())? = None;
    *state
        .cached_config_mtime
        .lock()
        .map_err(|_| "Failed to lock cached config mtime".to_string())? = None;
    *state
        .cached_agents
        .lock()
        .map_err(|_| "Failed to lock cached agents".to_string())? = None;
    *state
        .cached_agents_mtime
        .lock()
        .map_err(|_| "Failed to lock cached agents mtime".to_string())? = None;
    *state
        .cached_app_data
        .lock()
        .map_err(|_| "Failed to lock cached app data".to_string())? = None;
    *state
        .cached_app_data_signature
        .lock()
        .map_err(|_| "Failed to lock cached app data signature".to_string())? = None;
    clear_terminal_config_allowed_workspaces_cache_for_state(state);
    clear_global_tool_schema_cache();
    if let Err(err) = clear_hidden_skill_snapshot_cache(state) {
        runtime_log_warn(format!("[工具] 清空技能快照缓存失败: {err}"));
    }
    refresh_global_tool_schema_cache(state);
    mark_prompt_cache_rebuild_for_all_final_system_sources(state);
    Ok(())
}

fn config_tool_split_command(command: &str) -> Vec<String> {
    pai_config_tool::split_command_line(command).unwrap_or_default()
}

/// 判断 config 命令是否只读查询命令（不产生配置改动副作用）。
/// 工具面只有 help / check / reload，其中 help 与 check 只读，reload 才是生效动作。
/// 空命令等同于 help。
fn config_tool_command_is_readonly(command: &str) -> bool {
    let parts = config_tool_split_command(command);
    match parts.first().map(String::as_str) {
        None => true,
        Some("help") | Some("--help") | Some("-h") | Some("check") => true,
        Some(_) => false,
    }
}

fn config_tool_resolve_mcp_server_id(state: &AppState, selector: &str) -> String {
    load_workspace_mcp_servers(state)
        .ok()
        .and_then(|servers| {
            servers.into_iter().find_map(|server| {
                if server.id == selector || server.name == selector {
                    Some(server.id)
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| selector.to_string())
}

fn config_tool_runtime_effect_for_command(
    state: &AppState,
    command: &str,
) -> ConfigToolRuntimeEffect {
    let parts = config_tool_split_command(command);
    match (
        parts.first().map(String::as_str),
        parts.get(1).map(String::as_str),
    ) {
        (Some("mcp"), Some("enable")) => parts
            .get(2)
            .map(|selector| ConfigToolRuntimeEffect::McpDeploy {
                server_id: config_tool_resolve_mcp_server_id(state, selector),
            })
            .unwrap_or(ConfigToolRuntimeEffect::None),
        (Some("mcp"), Some("disable")) => parts
            .get(2)
            .map(|selector| ConfigToolRuntimeEffect::McpUndeploy {
                server_id: config_tool_resolve_mcp_server_id(state, selector),
            })
            .unwrap_or(ConfigToolRuntimeEffect::None),
        (Some("mcp"), Some("delete")) => parts
            .get(2)
            .map(|selector| ConfigToolRuntimeEffect::McpRemove {
                server_id: config_tool_resolve_mcp_server_id(state, selector),
            })
            .unwrap_or(ConfigToolRuntimeEffect::None),
        (Some("mcp"), Some("update")) => parts
            .get(2)
            .map(|selector| ConfigToolRuntimeEffect::McpRestartIfEnabled {
                server_id: config_tool_resolve_mcp_server_id(state, selector),
            })
            .unwrap_or(ConfigToolRuntimeEffect::None),
        (Some("reload"), _) => ConfigToolRuntimeEffect::WorkspaceReload {
            reason: "config_reload",
        },
        _ => ConfigToolRuntimeEffect::None,
    }
}

/// config 工具写完人格后：`agent new` / `agent update` 的回执里没有头像，就给该人格排队生成。
/// `pai_config_tool` 是独立 lib 模块（只有路径、没有运行态），所以排队落在持有 AppState 的包装层。
/// config 工具改了人格表之后广播一次，让前端就地重拉列表。
/// 只读子命令（查、导出、校验、对比）不动人格表，直接跳过。
fn config_tool_personas_updated_notice(state: &AppState, command: &str) {
    let parts = config_tool_split_command(command);
    if parts.first().map(String::as_str) != Some("agent") {
        return;
    }
    let sub = parts.get(1).map(String::as_str).unwrap_or("help");
    if matches!(
        sub,
        "help" | "ls" | "get" | "tree" | "example" | "export" | "check" | "diff"
    ) {
        return;
    }
    broadcast_personas_updated(state, "config-tool");
}

fn config_tool_agent_avatar_schedule(state: &AppState, command: &str, result: &Value) {    let parts = config_tool_split_command(command);
    if parts.first().map(String::as_str) != Some("agent") {
        return;
    }
    if !matches!(parts.get(1).map(String::as_str), Some("new") | Some("update")) {
        return;
    }
    let agent_id = result
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if agent_id.is_empty() {
        return;
    }
    let has_avatar = result
        .get("avatarPath")
        .and_then(Value::as_str)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if has_avatar {
        return;
    }
    enqueue_agent_avatar_generation(state, agent_id, AgentAvatarGenerationOrigin::Chat);
}

fn config_tool_mcp_start_server(
    state: &AppState,
    server_id: &str,
    trigger: &'static str,
) -> Result<Value, String> {
    let server = load_server_by_id(state, server_id)?;
    set_workspace_mcp_policy_enabled(state, server_id, true)?;
    mcp_runtime_state_mark_starting(&server);
    mcp_start_supervisor_probe_for_server(state.clone(), server.clone(), trigger);
    refresh_global_tool_schema_cache(state);
    mark_prompt_cache_rebuild_for_all_final_system_sources(state);
    Ok(serde_json::json!({
        "type": "mcpDeploy",
        "serverId": server.id,
        "status": "starting"
    }))
}

async fn config_tool_mcp_stop_server(
    state: &AppState,
    server_id: &str,
) -> Result<Value, String> {
    let server = load_server_by_id(state, server_id)?;
    set_workspace_mcp_policy_enabled(state, server_id, false)?;
    mcp_disconnect_cached_client(server_id).await;
    mcp_runtime_state_set(server_id, false, "stopped", "", Vec::new());
    refresh_global_tool_schema_cache(state);
    mark_prompt_cache_rebuild_for_all_final_system_sources(state);
    Ok(serde_json::json!({
        "type": "mcpUndeploy",
        "serverId": server.id,
        "status": "stopped"
    }))
}

async fn config_tool_mcp_remove_runtime(
    state: &AppState,
    server_id: &str,
) -> Result<Value, String> {
    mcp_disconnect_cached_client(server_id).await;
    mcp_runtime_state_remove(server_id);
    refresh_global_tool_schema_cache(state);
    mark_prompt_cache_rebuild_for_all_final_system_sources(state);
    Ok(serde_json::json!({
        "type": "mcpRemove",
        "serverId": server_id,
        "status": "removed"
    }))
}

async fn config_tool_mcp_restart_if_enabled(
    state: &AppState,
    server_id: &str,
) -> Result<Value, String> {
    let server = load_server_by_id(state, server_id)?;
    mcp_disconnect_cached_client(server_id).await;
    if server.enabled {
        mcp_runtime_state_mark_starting(&server);
        mcp_start_supervisor_probe_for_server(state.clone(), server.clone(), "config_tool_update");
        refresh_global_tool_schema_cache(state);
        mark_prompt_cache_rebuild_for_all_final_system_sources(state);
        Ok(serde_json::json!({
            "type": "mcpRestart",
            "serverId": server.id,
            "status": "starting"
        }))
    } else {
        mcp_runtime_state_set(server_id, false, "disabled", "", Vec::new());
        refresh_global_tool_schema_cache(state);
        mark_prompt_cache_rebuild_for_all_final_system_sources(state);
        Ok(serde_json::json!({
            "type": "mcpRestart",
            "serverId": server.id,
            "status": "disabled"
        }))
    }
}

async fn apply_config_tool_runtime_effect(
    state: &AppState,
    effect: ConfigToolRuntimeEffect,
) -> Result<Option<Value>, String> {
    match effect {
        ConfigToolRuntimeEffect::None => Ok(None),
        ConfigToolRuntimeEffect::McpDeploy { server_id } => {
            config_tool_mcp_start_server(state, &server_id, "config_tool_enable").map(Some)
        }
        ConfigToolRuntimeEffect::McpUndeploy { server_id } => {
            config_tool_mcp_stop_server(state, &server_id).await.map(Some)
        }
        ConfigToolRuntimeEffect::McpRemove { server_id } => {
            config_tool_mcp_remove_runtime(state, &server_id)
                .await
                .map(Some)
        }
        ConfigToolRuntimeEffect::McpRestartIfEnabled { server_id } => {
            config_tool_mcp_restart_if_enabled(state, &server_id)
                .await
                .map(Some)
        }
        ConfigToolRuntimeEffect::WorkspaceReload { reason } => {
            let reload_result = reload_workspace(state).await?;
            log_workspace_load_result("配置工具重新加载", &reload_result);
            // 后端内存态已经换新，各窗口还渲染着旧值；请求它们统一刷新页面。
            broadcast_reload_requested(state, reason);
            Ok(Some(serde_json::json!({
                "type": "workspaceReload",
                "reason": reason,
                "ok": reload_result.ok,
                "status": reload_result.status,
                "mcpLoaded": reload_result.mcp_loaded,
                "mcpFailed": reload_result.mcp_failed,
                "skillsLoaded": reload_result.skills_loaded,
                "skillsFailed": reload_result.skills_failed,
                "loadedSummary": reload_result.loaded_summary,
                "failedSummary": reload_result.failed_summary,
                "repairSummary": reload_result.repair_summary,
                "repairItems": reload_result.repair_items,
                "needsRepair": reload_result.needs_repair
            })))
        }
    }
}

impl RuntimeToolMetadata for BuiltinTerminalExecTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "exec",
            terminal_exec_tool_description(&terminal_shell_for_state(&self.app_state)),
            serde_json::json!({
              "type": "object",
              "properties": {
                "command": { "type": "string", "description": "要执行的一次性 shell 命令。" },
                "description": { "type": "string", "description": "必填，本次命令的简短说明，用于向用户解释执行意图并在权限审批卡中呈现；后台任务也会用于列表展示与完成写回。" },
                "mode": { "type": "string", "enum": ["wait", "background"], "default": "wait", "description": "执行模式。耗时较长的命令用 background，立即返回后台任务 id，跑完通知；快速返回的、或必须串行执行的命令用 wait，当场拿结果。" },
                "timeout_ms": { "type": "integer", "minimum": 1, "default": 300000, "description": "命令超时时间，单位毫秒；未指定时默认 300000ms，超时后回收本次进程树。长耗时检查/构建应显式传入足够大的值。" },
                "commitment": { "type": "string", "description": "危险命令确认承诺。平时留空；仅当 exec 返回 blockedReason=local_rule_blocked 且 message 要求确认时，向用户说明危险性并取得明确许可后，填入返回中的 commitmentHint 文案再重新调用。" }
              },
              "required": ["command", "description"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinConfigTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "config",
            "这是 PAI 配置工具。它给出 PAI 配置文件的绝对路径与字段清单，校验你的改动，并让运行中的应用重新加载内存态。入参只有 command:string，命令有三个：`help`（目录地图；加 -app / -agent / -mcp / -skill 可看某个文件的字段名、类型与含义）、`check`（只验语法与字段类型、不验语义，不通过不能生效）、`reload`（同步重新加载 mcp / skills / agents，失败明细随同一次回执返回）。改配置的方式就是直接编辑 help 给出的文件，工具不再提供逐字段的读写命令。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "command": { "type": "string", "description": "要执行的一条 config 命令字符串。" }
              },
              "required": ["command"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinConfigTool {
    const NAME: &'static str = "config";
    type Args = ConfigToolArgs;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(30))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=config 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let runtime_effect =
                config_tool_runtime_effect_for_command(&self.app_state, &args.command);
            let output = pai_config_tool::run_command_with_paths(
                self.app_state.config_path.clone(),
                self.app_state.data_path.clone(),
                configured_workspace_root_path(&self.app_state)
                    .unwrap_or_else(|_| self.app_state.llm_workspace_path.clone()),
                &args.command,
            )
            .map_err(ToolInvokeError::from)?;
            if !config_tool_command_is_readonly(&args.command) {
                invalidate_config_tool_runtime_caches(&self.app_state).map_err(ToolInvokeError::from)?;
                // 人格表已经被这条命令改写，广播出去让各窗口就地重拉。
                config_tool_personas_updated_notice(&self.app_state, &args.command);
                // 失效只清不建：清完之后必须有人重新加载，否则工作区这份技能清单会一直空到下次 reload。
                // `config reload` 自己会整块重载工作区（含技能），这一支不必重复扫。
                if !matches!(runtime_effect, ConfigToolRuntimeEffect::WorkspaceReload { .. }) {
                    if let Err(err) = refresh_hidden_skill_snapshot(&self.app_state) {
                        runtime_log_warn(format!(
                            "[工具] 写命令后重扫技能工作区失败，技能清单可能暂缺全局部分：{err}"
                        ));
                    }
                }
            }
            let runtime_effect = apply_config_tool_runtime_effect(&self.app_state, runtime_effect)
                .await
                .map_err(ToolInvokeError::from)?;
            let parsed_output = serde_json::from_str::<Value>(output.trim()).ok();
            // 缓存已经失效，这里读到的是刚写完的人格；只入队，不阻塞工具返回。
            if let Some(parsed) = parsed_output.as_ref() {
                config_tool_agent_avatar_schedule(&self.app_state, &args.command, parsed);
            }
            let mut result = match parsed_output {
                Some(parsed) => serde_json::json!({
                    "ok": true,
                    "command": args.command,
                    "result": parsed
                }),
                None => serde_json::json!({
                    "ok": true,
                    "command": args.command,
                    "result": output
                }),
            };
            if let Some(runtime_effect) = runtime_effect {
                if let Some(object) = result.as_object_mut() {
                    object.insert("runtimeEffect".to_string(), runtime_effect);
                }
            }
            runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=config 结果={}",
                debug_value_snippet(&result, 240)
            ));
            Ok(result)
        })
    }
}

impl RuntimeValueTool for BuiltinTerminalExecTool {
    const NAME: &'static str = "exec";
    type Args = TerminalExecToolArgs;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        // `exec` may wait indefinitely for explicit user approval before the
        // command is allowed to start. The real process timeout is enforced
        // inside `builtin_shell_exec`; adding another runtime-level timeout
        // here would let approval wait expire and cause repeated re-prompts.
        None
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        let args_json = serde_json::to_value(&args).unwrap_or(Value::Null);
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=exec 参数={}",
            debug_value_snippet(&args_json, 240)
        ));
        let resolved_action = args
            .action
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("run");
        let resolved_mode = args
            .mode
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("wait");
        let resolved_command = args.command.as_deref().map(str::trim).unwrap_or("");
        if resolved_action == "run" && resolved_command.is_empty() {
            return Err(ToolInvokeError::from("exec.command is required".to_string()));
        }
        ensure_saddler_exec_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            resolved_command,
        )
        .map_err(ToolInvokeError::from)?;
        let resolved_description = args
            .description
            .as_deref()
            .map(str::trim)
            .unwrap_or("");
        let result = builtin_shell_exec(
            &self.app_state,
            &self.session_id,
            resolved_action,
            resolved_mode,
            resolved_command,
            resolved_description,
            args.timeout_ms,
            args.commitment.as_deref(),
        )
        .await
        .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => {
                runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=exec 结果={}",
                    debug_value_snippet(v, 240)
                ));
                runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=exec 摘要={}",
                    debug_exec_result_summary(v)
                ));
            }
            Err(err) => {
                runtime_log_error(format!("[工具] 内置工具 exec 执行失败 错误={err}"))
            }
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinWriteFileTool {
    app_state: AppState,
    session_id: String,
    executor_agent_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinDeleteFileTool {
    app_state: AppState,
    session_id: String,
    executor_agent_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinUpdateFileTool {
    app_state: AppState,
    session_id: String,
    executor_agent_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinMoveFileTool {
    app_state: AppState,
    session_id: String,
    executor_agent_id: String,
}

fn path_is_within_directory(path: &std::path::Path, directory: &std::path::Path) -> bool {
    let normalized_path = terminal_normalize_for_access_check(path);
    let normalized_directory = terminal_normalize_for_access_check(directory);
    normalized_path == normalized_directory || normalized_path.starts_with(normalized_directory)
}

fn ensure_saddler_file_target_allowed(
    state: &AppState,
    session_id: &str,
    executor_agent_id: &str,
    raw_path: &str,
) -> Result<(), String> {
    if executor_agent_id.trim() != SADDLER_AGENT_ID {
        return Ok(());
    }
    let normalized_session = normalize_terminal_tool_session_id(session_id);
    let cwd = resolve_terminal_cwd(state, &normalized_session, None)?;
    let target = apply_patch_resolve_path(&cwd, raw_path)?;
    let pai_dir = terminal_normalize_for_access_check(&cwd.join(".pai"));
    if path_is_within_directory(&target, &pai_dir) {
        Ok(())
    } else {
        Err("saddler 人格只能在当前项目 .pai/ 目录下写入或更新能力资产".to_string())
    }
}

fn ensure_saddler_exec_allowed(
    state: &AppState,
    session_id: &str,
    executor_agent_id: &str,
    command: &str,
) -> Result<(), String> {
    if executor_agent_id.trim() != SADDLER_AGENT_ID {
        return Ok(());
    }
    let normalized_session = normalize_terminal_tool_session_id(session_id);
    let cwd = resolve_terminal_cwd(state, &normalized_session, None)?;
    let runtime_shell = terminal_shell_for_state(state);
    let analysis = terminal_analyze_command(&cwd, command, &runtime_shell.kind);
    if terminal_command_is_read_whitelist(command, &runtime_shell.kind, &analysis) {
        return Ok(());
    }
    let pai_dir = terminal_normalize_for_access_check(&cwd.join(".pai"));
    let write_targets = analysis.write_target_paths();
    if write_targets.is_empty() {
        return Err("saddler 人格的 exec 只能执行只读命令，或写入目标明确位于当前项目 .pai/ 目录下的命令".to_string());
    }
    if write_targets
        .iter()
        .all(|path| path_is_within_directory(path, &pai_dir))
    {
        Ok(())
    } else {
        Err("saddler 人格的 exec 写入目标必须全部位于当前项目 .pai/ 目录下".to_string())
    }
}

impl RuntimeToolMetadata for BuiltinWriteFileTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "write",
            "新增文件或整写一个完整文件。\n何时不用：已有文件只需局部修改几行时不要整写，改用 update；只是移动或重命名路径时不要重写，改用 move；目标路径尚未确认时先用 read 或搜索查清再写。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "path": { "type": "string", "description": "目标文件的绝对路径。" },
                "content": { "type": "string", "description": "要写入文件的完整内容。" },
                "overwrite": { "type": "boolean", "description": "是否允许覆盖已有文件。默认 false；只有在你明确要整文件替换已有内容时才设为 true。" }
              },
              "required": ["path", "content"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinWriteFileTool {
    const NAME: &'static str = "write";
    type Args = WriteFileToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=write 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        ensure_saddler_file_target_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            &args.path,
        )
        .map_err(ToolInvokeError::from)?;
        let result = builtin_write_file(&self.app_state, &self.session_id, args)
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=write 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 write 执行失败 错误={err}")),
        }
        result
        })
    }
}

impl RuntimeToolMetadata for BuiltinDeleteFileTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "delete",
            "删除整个文件。删除不可恢复；能通过 update 局部删除内容或 move 归档时，不要用 delete。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "path": { "type": "string", "description": "要删除文件的绝对路径。" }
              },
              "required": ["path"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinDeleteFileTool {
    const NAME: &'static str = "delete";
    type Args = DeleteFileToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=delete 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        ensure_saddler_file_target_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            &args.path,
        )
        .map_err(ToolInvokeError::from)?;
        let result = builtin_delete_file(&self.app_state, &self.session_id, args)
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=delete 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 delete 执行失败 错误={err}")),
        }
        result
        })
    }
}

impl RuntimeToolMetadata for BuiltinUpdateFileTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "update",
            "修改已有文件中的局部内容，通过 oldString 做精确子串替换。\n何时不用：需要新建文件或几乎重写整份文件时不要用 update，改用 write；只是移动或重命名文件而不改内容时，改用 move；未读过目标文件且不确定精确原文时，先 read 再替换。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "path": { "type": "string", "description": "目标文件的绝对路径。" },
                "oldString": { "type": "string", "description": "原文件中要精确匹配的内容。" },
                "newString": { "type": "string", "description": "替换后的内容；传空字符串可删除旧内容。" },
                "replaceAll": { "type": "boolean", "description": "是否替换全部命中项；默认 false。" }
              },
              "required": ["path", "oldString", "newString"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinUpdateFileTool {
    const NAME: &'static str = "update";
    type Args = UpdateFileToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=update 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        ensure_saddler_file_target_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            &args.path,
        )
        .map_err(ToolInvokeError::from)?;
        let result = builtin_update_file(&self.app_state, &self.session_id, args)
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=update 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 update 执行失败 错误={err}")),
        }
        result
        })
    }
}

impl RuntimeToolMetadata for BuiltinMoveFileTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "move",
            "移动或重命名整个文件。\n何时不用：只需修改文件内容而不改路径时，改用 update 或 write；需要删除文件而非归档迁移时，改用 delete；未确认源路径与目标路径是否冲突前，先检查目录结构再移动。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "path": { "type": "string", "description": "原文件的绝对路径。" },
                "to": { "type": "string", "description": "目标文件的绝对路径。" }
              },
              "required": ["path", "to"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinMoveFileTool {
    const NAME: &'static str = "move";
    type Args = MoveFileToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=move 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        ensure_saddler_file_target_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            &args.path,
        )
        .map_err(ToolInvokeError::from)?;
        ensure_saddler_file_target_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            &args.to,
        )
        .map_err(ToolInvokeError::from)?;
        let result = builtin_move_file(&self.app_state, &self.session_id, args)
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=move 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 move 执行失败 错误={err}")),
        }
        result
        })
    }
}




#[derive(Debug, Clone)]
struct BuiltinPlanTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTimerTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTodoTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinKanbanListTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinKanbanUpsertTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinKanbanSetPlanTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinQuestionTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinWrapUpTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinMarkChapterTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinCreateGoalTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinUpdateGoalTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinGetSessionTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinBackgroundTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinInformSessionTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamInfoTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamRecruitTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamSendTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamDismissMemberTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamReadTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamModelTool {
    app_state: AppState,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinTeamReportTool {
    app_state: AppState,
    session_id: String,
}

impl RuntimeToolMetadata for BuiltinTodoTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        todo_provider_tool_definition()
    }
}

impl RuntimeToolMetadata for BuiltinQuestionTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        question_provider_tool_definition()
    }
}

impl RuntimeToolMetadata for BuiltinWrapUpTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        wrap_up_provider_tool_definition()
    }
}

impl RuntimeToolMetadata for BuiltinMarkChapterTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        mark_chapter_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinMarkChapterTool {
    fn name(&self) -> String {
        MARK_CHAPTER_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<MarkChapterRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=mark_chapter 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_mark_chapter(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=mark_chapter 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 mark_chapter 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolDyn for BuiltinWrapUpTool {
    fn name(&self) -> String {
        WRAP_UP_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<WrapUpRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=wrap_up 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_wrap_up(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=wrap_up 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 wrap_up 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolDyn for BuiltinQuestionTool {
    fn name(&self) -> String {
        QUESTION_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<QuestionToolRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=question 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_question(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=question 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 question 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinKanbanListTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        kanban::kanban_list_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinKanbanListTool {
    fn name(&self) -> String {
        kanban::KANBAN_LIST_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<kanban::KanbanListRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=kanban_list 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = kanban::builtin_kanban_list(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=kanban_list 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 kanban_list 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinKanbanUpsertTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        kanban::kanban_upsert_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinKanbanUpsertTool {
    fn name(&self) -> String {
        kanban::KANBAN_UPSERT_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<kanban::KanbanUpsertRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=kanban_upsert 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = kanban::builtin_kanban_upsert(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=kanban_upsert 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 kanban_upsert 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinKanbanSetPlanTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        kanban::kanban_set_plan_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinKanbanSetPlanTool {
    fn name(&self) -> String {
        kanban::KANBAN_SET_PLAN_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<kanban::KanbanSetPlanToolRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=kanban_set_plan 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = kanban::builtin_kanban_set_plan(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=kanban_set_plan 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 kanban_set_plan 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

impl RuntimeToolDyn for BuiltinTodoTool {
    fn name(&self) -> String {
        TODO_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<TodoWriteRequest>(&args_json)?;
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=todo 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_todo(&self.app_state, &self.session_id, args)
                .map(ProviderToolResult::text);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=todo 结果={}",
                    debug_text_snippet(&v.output, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 todo 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinPlanTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "plan",
            plan_tool_description(),
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": {
                  "type": "string",
                  "enum": ["present", "complete"],
                  "description": "present 表示提交计划；complete 表示标记该计划已完成"
                },
                "path": {
                  "type": "string",
                  "description": "计划 Markdown 文件路径"
                }
              },
              "required": ["action", "path"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinPlanTool {
    const NAME: &'static str = "plan";
    type Args = PlanToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=plan 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        let result = builtin_plan(&self.app_state, &self.session_id, args)
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=plan 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 plan 执行失败 错误={err}")),
        }
        result
        })
    }
}

impl RuntimeToolMetadata for BuiltinTimerTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "timer",
            "创建和管理轻量定时器：到点把一句话递回某个会话（直接激活该会话跑一轮），或者在那个会话名下起一场委托。不指定会话就是全局定时器，只能在系统通知会话里起委托。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": { "type": "string", "enum": ["list", "create", "update", "delete"], "description": "要执行的动作。" },
                "timer_id": { "type": "string", "description": "定时器 ID。update、delete 时必填。" },
                "message": { "type": "string", "description": "到点时要递进去的那一句话。create 时必填。" },
                "conversation_id": { "type": "string", "description": "目标会话。省略时用当前会话；传空串表示全局定时器。" },
                "dispatch_mode": { "type": "string", "enum": ["direct", "delegate"], "description": "direct＝直接激活目标会话；delegate＝在那个会话名下起一场委托。全局定时器只允许 delegate。" },
                "enabled": { "type": "boolean", "description": "update 时用：暂停或恢复这个定时器。" },
                "run_at": { "type": "string", "description": "起始时间。RFC3339，保留时区和秒，例如 2026-05-07T20:00:00+08:00；省略表示立刻排一次。" },
                "cron": { "type": "string", "description": "可选。标准 Linux/Unix 5 段 cron；留空表示只触发一次，例如 * * * * * 表示每分钟一次。" },
                "end_at": { "type": "string", "description": "可选。截止时间。RFC3339，保留时区和秒；过了它就不再调度。" }
              },
              "required": ["action"]
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinCreateGoalTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "create_goal",
            "在当前会话启动一个长期持续执行的 goal，用于用户希望勿打扰、少询问、自动续跑到完成或阻塞的目标。已有 active goal 时会失败。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "objective": { "type": "string", "description": "用户提供的完整目标内容。" }
              },
              "required": ["objective"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinCreateGoalTool {
    const NAME: &'static str = "create_goal";
    type Args = CreateGoalToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=create_goal 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = goal_create_for_session(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=create_goal 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 create_goal 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinUpdateGoalTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "update_goal",
            "将当前会话 active goal 标记为终态。只允许 complete 或 blocked；不要用它记录普通进度。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "status": { "type": "string", "enum": ["complete", "blocked"], "description": "goal 终态。" },
                "evidence": { "type": "string", "description": "status=complete 时必填，说明证明目标已完成的证据。" },
                "blocking_condition": { "type": "string", "description": "status=blocked 时必填，说明连续阻塞的同一条件。" }
              },
              "required": ["status"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinUpdateGoalTool {
    const NAME: &'static str = "update_goal";
    type Args = UpdateGoalToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=update_goal 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = goal_update_for_session(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=update_goal 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 update_goal 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinGetSessionTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "get_session",
            "查询可投递的会话。默认返回本地普通未归档会话和远程联系人会话；可用 keyword 按标题、联系人、智能体筛选。每条结果含 shortId（数字短 ID，可直接作为 inform_session 的 session_id）、类型和标题。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "keyword": { "type": "string", "description": "可选，会话检索关键字。" }
              },
              "required": [],
              "additionalProperties": false
            }),
        )
    }
}

#[derive(Debug, Clone)]
struct BuiltinAutomationTool {
    app_state: AppState,
    session_id: String,
}

impl RuntimeToolMetadata for BuiltinAutomationTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "automation",
            "PAI 会话自动化工具。在后台托管周期轮询或常驻运行的脚本与命令，充当本会话的事件哨兵，满足条件时主动向本会话投递消息。`get` 获取专属脚本目录、当前清单与执行指南；`reload` 在修改清单后重载起停任务。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "command": {
                  "type": "string",
                  "enum": ["get", "reload"],
                  "description": "get = 拿脚本目录、当前清单、状态与指南；reload = 修改 automations.json 后重载起停。"
                }
              },
              "required": ["command"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinAutomationTool {
    const NAME: &'static str = "automation";
    type Args = AutomationToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=automation 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = builtin_automation(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            // 回执里有令牌明文，不往日志里打结果，只记命令。
            match &result {
                Ok(_) => runtime_log_debug("[工具] 内置工具执行完成 工具=automation".to_string()),
                Err(err) => {
                    runtime_log_error(format!("[工具] 内置工具 automation 执行失败 错误={err}"))
                }
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinBackgroundTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "background",
            "统一查询和治理后台工作。当前支持查看本会话 shell 后台运行态与委托状态、查看详情和终止。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": { "type": "string", "enum": ["list", "status", "kill"], "description": "后台动作。list=列当前会话运行中的 shell 后台和委托；status=查看某项状态；kill=终止某项后台工作。" },
                "id": { "type": "string", "description": "后台工作 ID。status/kill 时必填。" },
                "limit": { "type": "integer", "description": "可选。返回内容的最大字符数提示。" }
              },
              "required": ["action"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinGetSessionTool {
    const NAME: &'static str = "get_session";
    type Args = GetSessionToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=get_session 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result =
                builtin_get_session(&self.app_state, &self.session_id, args).map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=get_session 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 get_session 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinBackgroundTool {
    const NAME: &'static str = "background";
    type Args = BackgroundToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=background 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = builtin_background(&self.app_state, &self.session_id, args)
                .await
                .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=background 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 background 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinInformSessionTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "inform_session",
            "向指定会话投递一条系统助理通知。目标为远程联系人时，会同时写入联系人会话并外发到远端。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "session_id": { "type": "string", "description": "目标会话的数字短 ID（如 0、1 或 #0，取自 get_session）。" },
                "content": { "type": "string", "description": "要通知的正文。" }
              },
              "required": ["session_id", "content"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinInformSessionTool {
    const NAME: &'static str = "inform_session";
    type Args = InformSessionToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=inform_session 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = builtin_inform_session(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=inform_session 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 inform_session 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinTeamInfoTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_info",
            "查看当前队伍名册：每个队员是哪个智能体、职责、对外显示名（displayName，如 `莫娜 #2`，命名规则是「人格名 #全队编号」：编号从第一名起就有、全队递增、请离后不复用），以及此刻的状态——state=busy 表示正在跑（stateDetail 写明在生成回复还是整理上下文），state=error 表示上一轮失败（stateDetail 是失败原因），state=idle 表示空着手。scope=active 只列在队队员，scope=history 连已请离的也列出来——已请离的队员同样带着原来的编号，不会被后来的人冒名。派活前先看状态，别把新活塞给正在跑的队员。同一个智能体可以在队里有多名队员，靠 displayName（如 `莫娜 #1`、`莫娜 #2`）与编号区分；批量发信时直接用全队编号简写也很稳（`#2`，编号不重复也不回收，没有歧义）。拿不准就把 conversationId 记下来。新成员加入时队长会话里会留一条系统提醒，说明谁入队了——它只是留痕，不会让你立刻被叫醒说一句话，更不会替你决策，看到不用回。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "scope": { "type": "string", "enum": ["active", "history"], "description": "active=当前在队队员（默认）；history=含已请离的历史名册。" }
              },
              "required": [],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamRecruitTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_recruit",
            "招募一名队员：新建一个属于本会话的追问会话，并指定它的智能体。任何智能体都可以在队里有多名队员，从第一名起就带全队编号：第一名招进来就已经是 `#1`，编号全队递增、永不回收，请离后原样保留在名册里，不会被后来的人冒名。回执的 displayName 就是之后寻址用的名字。队长不能招自己（队长和队员是两类角色，同人格会被拒绝）——想让同一个人格多名在队，用另一个智能体当队长。招募不会激活队员，之后要用 team_send 发指示。适合把一整块需要持续跟进的活交给一个人；一次性、不需要看过程的活更适合用 delegate。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员的智能体名，也兼容智能体 id。同一智能体可招多次，编号由系统分配，不用自己写。" },
                "duty": { "type": "string", "description": "什么时候该把活派给这名队员：写触发条件或场景，例如「需要改前端组件、调界面样式时」。不写能力标签，不写具体议题或任务，可留空。" }
              },
              "required": ["role"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamDismissMemberTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_dismiss_member",
            "当目标队员的会话损坏，推模型也无法救活的时候，请离目标队员。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "displayName": { "type": "string", "description": "队员的显示名（如 `莫娜 #2`，按 team_info 的 displayName 填），也兼容智能体名或 id。" },
                "conversation_id": { "type": "string", "description": "可选。用 team_info 给出的 conversationId 精确定位。" }
              },
              "required": ["displayName"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamSendTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_send",
            "给指定智能体的队员发一封邮件：标题 + 正文。整封邮件写成 markdown：标题是折叠块的表头、始终露在外面，也是对方扫历史时最先看到的那句，要写清这封信要他做什么；正文在折叠块里、默认收起，点开读得到全文，细节放这里。这封信会在对方执行完一个工具后立刻插入、当场改道。招募后第一件事通常就是用它把活交代清楚；队员中途需要改方向、补背景也靠它。\n\ncontext 决定这封信是否附带断代：\n- context=keep（默认）：只发信，目标会话继承此前上下文。用于日常派活、追问进度、补背景。\n- context=fresh：发信的同时在目标会话插入「全新上下文」分界，摘要就是这封邮件的标题与正文（带 plan_path 时再加计划文件路径），不调用 LLM；目标不再继承此前的任何对话，第一眼看到的就是这封信。带 plan_path 用于让队员从干净上下文开始执行一份已经写好的计划；不带 plan_path 就是单纯清空上下文、只留这封信当任务说明。\n\n何时不用 fresh：只想沟通或补背景；目标队员是外部 CLI 智能体（外部执行者自管上下文，该模式不适用，调用会直接报错）。\n\n代价：fresh 会清空目标会话的 todo 与已加载 MCP 工具名单，队员看不到此前的对话；同一批引导里，这封 fresh 邮件之后的消息会被推到下一轮执行。plan_path 只校验文件存在、扩展名与大小（≤512 KiB），不读正文；计划内容放进文件，不要用 content 代替文件。context=keep 时传 plan_path 会直接报错。\n\n失败处理：路径不存在或文件不合规会直接报错，不会半途发信；修正路径后重试；外部 CLI 目标请改用 context=keep。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员的显示名（如 `莫娜 #2`，按 team_info 的 displayName 填），也兼容智能体名或 id；显示名精确命中，智能体名/裸名仅在队内该智能体只有一名在队队员时生效，多名时报歧义。" },
                "title": { "type": "string", "description": "邮件标题，必填。它在界面上是折叠块的那一行、始终露在外面，也是对方扫历史时最先看到的那句。要短到一行能读完，并写清这封信要他做什么。例如「把登录鉴权改成 session 表」。不要写成「关于 XX 的通知」这种没有信息量的标题。" },
                "content": { "type": "string", "description": "邮件正文，可以长。界面上在折叠块里、默认收起，点开即全文；对方模型读得到全文，细节放这里，别靠标题承载。" },
                "issue": { "type": "integer", "minimum": 0, "description": "这封信对应的议题编号（议题看板上的 #N）。派活建议在看板上挂议题：还没有对应议题就先调 kanban 新建一条，拿到编号再发这封信。不挂也能发，回执里会提一句；只是沟通不必挂。本会话没有议题看板的场景（例如远程私聊）填 0。" },
                "conversation_id": { "type": "string", "description": "可选。用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。" },
                "context": { "type": "string", "enum": ["keep", "fresh"], "default": "keep", "description": "发送上下文。keep = 普通邮件，目标继承上下文（例：补充登录模块的背景）。fresh = 发信同时在目标会话插入全新上下文分界，目标从干净上下文开始（例：按 .pai/plan/auth.md 重做鉴权，或不带路径直接清空上下文只留这封信）。" },
                "plan_path": { "type": "string", "description": "可选，只有 context=fresh 能传；context=keep 传了会报错。计划 Markdown 文件路径：绝对路径，或相对目标队员工作区的路径；只接受 .md、≤512 KiB 的现有文件，不读正文。该文件必须让目标会话的工作区可读；计划正文不要塞进 content。context=fresh 不传它就是只清上下文、不带计划文件。" }
              },
              "required": ["role", "title", "content", "issue"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamReadTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_read",
            "读队员最近的发言（按显示名认人，如 `莫娜 #2`，也兼容智能体名/id 与 team_info 给出的 conversationId）。只能读你自己名册里的在队队员。默认只读最近 1 条，最多 10 条——它是摘要视图，不是把对方会话翻一遍的入口。队员会话尾部常是工具调用，没有正文的那些会标注「（工具调用，无正文）」，不会被当成空结果丢掉。想知道队员在干什么、为什么不吭声时用它。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员的显示名（如 `莫娜 #2`），也兼容智能体名或 id；智能体名/裸名在队内该智能体有多名在队队员时报歧义。与 conversation_id 二选一。" },
                "conversation_id": { "type": "string", "description": "可选。用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 10, "description": "想读几条有正文的消息，默认 1，上限 10。超过上限按上限返回，返回值里会说明。" }
              },
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamReportTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_report",
            "队员向队长发一封邮件汇报：标题 + 正文。整封邮件写成 markdown：标题是折叠块的表头、始终露在外面，也是队长扫历史时最先看到的那句，要写清结论；正文在折叠块里、默认收起，点开读得到全文，背景与细节放这里。这条汇报会立刻插入队长当前轮次。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "title": { "type": "string", "description": "邮件标题，必填。它在界面上是折叠块的那一行、始终露在外面，也是队长扫历史时最先看到的那句。要短到一行能读完，写清这条汇报的结论，例如「鉴权方案已定两份，等选」。不要写「汇报」两个字。" },
                "content": { "type": "string", "description": "邮件正文，可以长：背景、现状、结论、接下来打算怎么走。界面上在折叠块里、默认收起，点开即全文；队长读得到全文，细节放这里。" }
              },
              "required": ["title", "content"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamModelTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_model",
            "队长专属的模型工具，两个动作。action=list：按最近成功率返回模型推荐列表（带短 ID、成功率、请求次数、token 量）；成功率只算真正属于模型的失败，鉴权/参数/上下文超长单列、不进评分。action=share：把某个模型推给指定队员；给了 model_short_id 就按短 ID 推那个，留空就推你自己此刻在用的模型。模型在调度准备阶段一次性快照，队员正在跑时改的是下一轮——返回值里的 effectiveTiming 说明生效时机。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": { "type": "string", "enum": ["list", "share"], "description": "必填。list 查推荐列表；share 把模型推给队员。" },
                "role": { "type": "string", "description": "action=share 时必填：队员的显示名（如 `莫娜 #2`），也兼容智能体名或 id；智能体名/裸名在队内该智能体有多名在队队员时报歧义。" },
                "model_short_id": { "type": ["integer", "string"], "description": "action=share 时可选：要推给这名队员的模型短 ID（就是 list 返回的 shortId）。留空就推你自己当前生效的模型。" },
                "conversation_id": { "type": "string", "description": "action=share 时可选：用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。" }
              },
              "required": ["action"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinTeamModelTool {
    const NAME: &'static str = "team_model";
    type Args = TeamModelToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_model(&self.app_state, &self.session_id, args)
                .await
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 team_model 执行失败 错误={err}"
                ));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamInfoTool {
    const NAME: &'static str = "team_info";
    type Args = TeamInfoToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_info(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!("[工具] 内置工具 team_info 执行失败 错误={err}"));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamRecruitTool {
    const NAME: &'static str = "team_recruit";
    type Args = TeamRecruitToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_recruit(&self.app_state, &self.session_id, args)
                .await
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!("[工具] 内置工具 team_recruit 执行失败 错误={err}"));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamDismissMemberTool {
    const NAME: &'static str = "team_dismiss_member";
    type Args = TeamDismissMemberToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_dismiss_member(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 team_dismiss_member 执行失败 错误={err}"
                ));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamSendTool {
    const NAME: &'static str = "team_send";
    type Args = TeamSendToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_send(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!("[工具] 内置工具 team_send 执行失败 错误={err}"));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamReadTool {
    const NAME: &'static str = "team_read";
    type Args = TeamReadToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_read(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!("[工具] 内置工具 team_read 执行失败 错误={err}"));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTeamReportTool {
    const NAME: &'static str = "team_report";
    type Args = TeamReportToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_report(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!("[工具] 内置工具 team_report 执行失败 错误={err}"));
            }
            result
        })
    }
}

impl RuntimeValueTool for BuiltinTimerTool {
    const NAME: &'static str = "timer";
    type Args = TimerToolArgs;
    type Error = ToolInvokeError;
    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=timer 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        let result = builtin_timer(
            &self.app_state,
            &self.session_id,
            args,
        )
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=timer 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 timer 执行失败 错误={err}")),
        }
        result
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinDelegateTool {
    app_state: AppState,
    session_id: String,
    source_agent_id: String,
}

impl RuntimeToolMetadata for BuiltinDelegateTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "delegate",
            r#"把一份活交给子智能体或外部智能体，在它自己的上下文里跑完，把结果交回来。它看不到你这个会话的对话。
委托是一次性的：跑完会话就销毁，回来问不了、中途改不了方向，所以它需要的一切都得写在这一次调用里。

**何时用**（`targetAgent` 必填，照抄「当前可用智能体」名单里的名字或 id）：

- `explore`（子智能体）—— 只读探索代码库：按模式找文件、用正则搜代码、读文件分析。要改文件不要用它（它被固定提示词禁止编辑）。需要按模式找文件（例：src/components/**/*.tsx）、按关键词搜代码（例："API endpoints"）或回答代码库问题时用它；调用时写明详略程度：quick 只做基本搜索，medium 一般探索，very thorough 跨多处、多种命名约定全面查。结论带绝对路径。
- `reviewer`（子智能体）—— 审查一次改动，给出问题清单。对象是工作区改动（含未跟踪文件）、当前分支相对基线的差异、某次提交或一段说明。只报这次改动引入的、具体可修的问题；不报旧账，不报"可能影响别处"这种没有实据的。宁缺勿滥，没查出问题也要明说。一条问题一条，标题带 [P0]–[P3]，文件:行号要给，行范围尽量短。
- `worker`（子智能体）—— 有标准流程、有多个被处理对象、需要并行走流程时用。调用时写明三样：标准流程（每一步做什么）、交付格式、这次带哪几个对象（例：一批图片的路径、一批模块名、一批待改文件）。一个 worker 只处理 1~3 个对象，对象多就一条消息发多个调用，各带各的对象并行走流程。
- 外部执行者（CLI 人格）—— 名单里「外部执行者」那一行的人格：只收到 `prompt` 原文，子智能体的固定提示词不会附带给它，所以委派给它时要把要求全写进 `prompt`。同名时用名单里跟在名字后面的 id。

**何时不用**：

- 活在几分钟内能自己做完、且不需要独立上下文 → 直接做，不要委托（多一轮等待与结果转述）。
- 目标是普通人格（support、自定义人格等）→ 会被拒绝；只能委托子智能体（worker / reviewer / explore）或外部智能体，先照名单改 `targetAgent` 再调用。
- 只是要一句答案或确认 → 自己答，不要为此起一个子会话。

**参数**：

- `targetAgent`（必填）：子智能体或外部智能体的名字或 id（例：`"targetAgent": "Qoder CLI"`）。重名时用该行跟在名字后面的 id；指向普通人格会被拒绝。
- `mode`：wait = 等它跑完拿结果；background = 后台跑完把结果写回来源会话。不需要立刻用结果时一律 background；委托线程内只能 wait。
- `model`（可选，强制模型）：先按 apiConfigId 精确匹配，不中再按「供应商/模型」或裸模型名唯一匹配；传了就置顶覆盖目标模型，wait 与 background 都生效。匹配不到或同名多义直接报错并列出候选，多义时改用 apiConfigId 精确指定。外部智能体不接受 `model`，传了会报错，先去掉再调。
- `prompt`（必填）：交给对方的全部内容，自带上下文一次说全。

**任务书怎么给**：
- 说清要什么、为什么，把已知事实和已经排除的方向写进去。它读不到你之前说过的话。
- 说明这次是要它改代码还是只做调研，它不知道你的意图。
- 要短回复就写清上限（例：200 字以内）。
- 查事实给问题，别给死步骤；前提错了的时候步骤是累赘。
- 写清文件路径、行号、具体要改什么，别把「理解」推给它。"#,
            serde_json::json!({
              "type": "object",
              "properties": {
                "mode": {
                  "type": "string",
                  "enum": ["wait", "background"],
                  "default": "background",
                  "description": "wait = 你在这里等它跑完；background = 后台跑完把结果写回当前来源会话。除非明确要求串行、顺序执行，或者必须拿到结果才能往下走，否则一律用 background；拿不准也用 background。要并发就发多个 background。"
                },
                "targetAgent": {
                  "type": "string",
                  "description": "必填。只能是子智能体（worker / reviewer / explore）或外部智能体，取值填「当前可用智能体」名单里对应行的名字；重名时用该行跟在名字后面的 id。指向普通人格会被拒绝。"
                },
                "model": {
                  "type": "string",
                  "description": "可选，强制指定模型：先按 apiConfigId 精确匹配，不中再按「供应商/模型」或裸模型名唯一匹配，多义直接报错并列出候选，请改用 apiConfigId。传了就置顶覆盖目标模型，wait 与 background 都生效。外部智能体不接受 model，传了会报错。"
                },
                "prompt": {
                  "type": "string",
                  "description": "交给子智能体完成的内容。它看不到你的对话、跑完会话就销毁，所以这一段必须写全：要做什么、为什么、已知事实与已排除的方向、交付要求与范围边界。查事实就给问题，别给死步骤；要改东西就写清文件路径、行号、具体改什么，不要写「你根据结果看着改」。"
                }
              },
              "required": ["targetAgent", "prompt"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinDelegateTool {
    const NAME: &'static str = "delegate";
    type Args = DelegateToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=delegate 参数={}",
            debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
        ));
        let result = builtin_delegate(
            &self.app_state,
            &self.session_id,
            Some(self.source_agent_id.as_str()),
            args,
        )
            .await
            .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=delegate 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => runtime_log_error(format!("[工具] 内置工具 delegate 执行失败 错误={err}")),
        }
        result
        })
    }
}

// ==================== deeprecall 深度回忆工具 ====================

/// deeprecall 主入口：对主对话可见，效果是发起一次同步委托，让发起者自己去回忆。
#[derive(Debug, Clone)]
struct BuiltinDeepRecallTool {
    app_state: AppState,
    session_id: String,
    source_agent_id: String,
}

impl RuntimeToolMetadata for BuiltinDeepRecallTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "deeprecall",
            "深度回忆：从你自己过去全部聊天记录中找回某个话题的来龙去脉。它会委托你自己的分身，在只读的历史记忆里多轮检索、核对上下文，最后交回一份带来源坐标的回忆报告。适合「当初是怎么定下来的」「那段讨论的前因后果」这类需要串联多次对话、跨越较长时间的问题；当前上下文里已经说清楚的事情不要用它。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "query": { "type": "string", "description": "要回忆什么，用一句自然语言说清楚。时间、人物、话题范围等约束都写进这句话里，例如「上个月我们讨论过的部署方案是怎么定下来的」。" }
              },
              "required": ["query"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinDeepRecallTool {
    const NAME: &'static str = "deeprecall";
    type Args = DeepRecallToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=deeprecall 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = builtin_deep_recall(
                &self.app_state,
                &self.session_id,
                &self.source_agent_id,
                args,
            )
            .await
            .map_err(ToolInvokeError::from);
            match &result {
                Ok(value) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=deeprecall 结果={}",
                    debug_value_snippet(value, 240)
                )),
                Err(err) => runtime_log_error(format!(
                    "[工具] 内置工具 deeprecall 执行失败 错误={err}"
                )),
            }
            result
        })
    }
}

/// deeprecall_search：仅委托会话可见，供回忆分身做多轮定位检索。
#[derive(Debug, Clone)]
struct BuiltinDeepRecallSearchTool {
    app_state: AppState,
    session_id: String,
    agent_id: String,
}

impl RuntimeToolMetadata for BuiltinDeepRecallSearchTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "deeprecall_search",
            "在发起者全部历史聊天正文里做关键词检索，只返回命中位置，不返回上下文。每个命中给出「会话序号 / 消息序号」坐标，用 deeprecall_context 展开那段真实对话。检索工具已自动跳过工具调用等非正文内容。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "query": { "type": "string", "description": "检索关键词或短语。可换不同说法、同义词、时间线索多次检索。" },
                "limit": { "type": "integer", "description": "返回命中数量上限，默认 10，最大 50。", "minimum": 1, "maximum": 50 }
              },
              "required": ["query"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinDeepRecallSearchTool {
    const NAME: &'static str = "deeprecall_search";
    type Args = DeepRecallSearchToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = deep_recall_search(
                &self.app_state,
                &self.session_id,
                &self.agent_id,
                &args.query,
                args.limit,
            )
            .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 deeprecall_search 执行失败 错误={err}"
                ));
            }
            result
        })
    }
}

/// deeprecall_context：仅委托会话可见，按坐标展开真实上下文。
#[derive(Debug, Clone)]
struct BuiltinDeepRecallContextTool {
    app_state: AppState,
    session_id: String,
    agent_id: String,
}

impl RuntimeToolMetadata for BuiltinDeepRecallContextTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "deeprecall_context",
            "按「会话序号 + 起止消息序号」展开那段真实对话，用于核对命中消息的来龙去脉。消息序号来自 deeprecall_search 的命中结果，从 1 开始，闭区间。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "conversation_index": { "type": "integer", "description": "会话序号，来自 deeprecall_search 命中结果，从 1 开始。", "minimum": 1 },
                "start_index": { "type": "integer", "description": "起始消息序号（含），从 1 开始。想看命中的前因就把起点往前放。", "minimum": 1 },
                "end_index": { "type": "integer", "description": "结束消息序号（含）。必须不小于 start_index；超出会话末尾会自动截断。单次最多返回 100 条消息。", "minimum": 1 }
              },
              "required": ["conversation_index", "start_index", "end_index"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinDeepRecallContextTool {
    const NAME: &'static str = "deeprecall_context";
    type Args = DeepRecallContextToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = deep_recall_context(
                &self.app_state,
                &self.session_id,
                &self.agent_id,
                args.conversation_index,
                args.start_index,
                args.end_index,
            )
            .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 deeprecall_context 执行失败 错误={err}"
                ));
            }
            result
        })
    }
}

#[cfg(test)]
mod tool_impls_tests {
    use super::config_tool_command_is_readonly;
    #[test]
    fn config_tool_readonly_command_detection() {
        assert!(config_tool_command_is_readonly(""));
        assert!(config_tool_command_is_readonly("   "));
        assert!(config_tool_command_is_readonly("help"));
        assert!(config_tool_command_is_readonly("--help"));
        assert!(config_tool_command_is_readonly("-h"));
        assert!(config_tool_command_is_readonly("help -agent"));
        assert!(config_tool_command_is_readonly("check"));
        assert!(config_tool_command_is_readonly("check -app"));
        // reload 是生效动作，必须走缓存失效那一支。
        assert!(!config_tool_command_is_readonly("reload"));
        // 已废除的命令仍然进不了只读路径，报错前先清一次缓存不会有副作用。
        assert!(!config_tool_command_is_readonly("agent ls"));
        assert!(!config_tool_command_is_readonly("store search playwright"));
    }
}
