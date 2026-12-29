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

/// 起服务工具：内部仍是后台 shell，但地址要登记到用户界面，所以独立成工具而不是 exec 的参数。
#[derive(Debug, Clone)]
struct BuiltinServerTool {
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

impl RuntimeToolMetadata for BuiltinServerTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "server",
            format!(
                "启动需要长期运行的本地服务（dev server、预览站、本地 API 等），并把服务暴露的地址登记到用户界面。运行时 shell：{}。\n\n\
                 一次性的构建、测试、git、装依赖等命令用 exec；只有要一直跑着、并且用户需要点开地址查看时才用 server。\
                 server 与 exec 的后台模式共用同一套审批与后台任务登记。\n\n\
                 参数：command 是服务启动命令；description 是给用户看的简短说明（后台任务卡与完成写回都用它）；\
                 urls 登记 1–4 条服务地址，每条 {{url, label}}，label 是用途标签（如「前端」「接口」），可省略，缺省空串。\
                 url 写 http(s)://host[:port][/path]，省略协议时按 http:// 处理；没有地址或超过 4 条会被直接拒绝，不会截断。\n\n\
                 回执：返回 backgroundId、logPath 与登记后的 urls；服务输出全部写日志文件，要看输出用 background status。\
                 用户在后台任务卡上点地址即可用内置浏览器打开。",
                terminal_shell_runtime_label(&terminal_shell_for_state(&self.app_state))
            ),
            serde_json::json!({
              "type": "object",
              "properties": {
                "command": { "type": "string", "description": "服务启动命令，会一直运行到被终止或自行退出。" },
                "description": { "type": "string", "description": "必填，服务的简短说明，用于后台任务卡展示以及完成写回时的任务名。" },
                "urls": {
                  "type": "array",
                  "minItems": 1,
                  "maxItems": 4,
                  "description": "服务暴露给用户的地址，1–4 条；超过 4 条直接拒绝，不会截断。",
                  "items": {
                    "type": "object",
                    "properties": {
                      "url": { "type": "string", "description": "服务地址，http(s)://host[:port][/path]；省略协议时按 http:// 处理。" },
                      "label": { "type": "string", "description": "可选的用途标签，如「前端」「接口」，显示在用户界面的地址按钮上。" }
                    },
                    "required": ["url"],
                    "additionalProperties": false
                  }
                }
              },
              "required": ["command", "description", "urls"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinServerTool {
    const NAME: &'static str = "server";
    type Args = ServerToolArgs;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        // 与 exec 相同：可能无限等待用户审批，真正的进程生命周期由后台任务自己管。
        None
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
        let args_json = serde_json::to_value(&args).unwrap_or(Value::Null);
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=server 参数={}",
            debug_value_snippet(&args_json, 240)
        ));
        let command = args.command.trim();
        if command.is_empty() {
            return Err(ToolInvokeError::from("server.command is required".to_string()));
        }
        let description = args.description.trim();
        if description.is_empty() {
            return Err(ToolInvokeError::from(
                "server.description is required".to_string(),
            ));
        }
        ensure_saddler_exec_allowed(
            &self.app_state,
            &self.session_id,
            &self.executor_agent_id,
            command,
        )
        .map_err(ToolInvokeError::from)?;
        let raw_urls = args
            .urls
            .iter()
            .map(|item| (item.url.clone(), item.label.clone()))
            .collect::<Vec<_>>();
        let urls =
            server_url_entries_from_args(&raw_urls).map_err(ToolInvokeError::from)?;
        let result = builtin_shell_exec_with_server_urls(
            &self.app_state,
            &self.session_id,
            "run",
            "background",
            command,
            description,
            None,
            None,
            urls,
        )
        .await
        .map_err(ToolInvokeError::from);
        match &result {
            Ok(v) => runtime_log_debug(format!(
                "[工具] 内置工具执行完成 工具=server 结果={}",
                debug_value_snippet(v, 240)
            )),
            Err(err) => {
                runtime_log_error(format!("[工具] 内置工具 server 执行失败 错误={err}"))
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
struct BuiltinTeamCandidatesTool {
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

#[derive(Debug, Clone)]
struct BuiltinSubmitDiscussionTool {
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
            "查看当前队伍名册与成员运行态（忙/闲/离）。对外显示名为「人格名 #全队编号」，编号从 1 起全队递增、请离后不复用。scope=active 只列在队成员；scope=history 含已请离成员（保留原编号，不会被后来者冒名）。state=busy 表示正在跑（stateDetail 写明在生成回复还是整理上下文），正忙的队员也能用 team_send 派活，消息会在他执行完当前工具后插入生效；先挑适合任务的队员，再看谁空闲。同一轮里刚查过名册、中间没派活也没请离，就不必重复查。新成员入队留痕的系统提醒仅作记录，不会唤醒你替用户说话，看到无需回复。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "scope": { "type": "string", "enum": ["active", "history"], "description": "查询范围：active=仅当前在队队员（默认）；history=含已请离的历史名册。正例：\"active\"；反例：\"all\"。" }
              },
              "required": [],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamCandidatesTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_candidates",
            "列出本会话可招募的候选：招募前先调用它拿候选名单，或想知道有哪些智能体（含外部智能体）能进队时调用。返回按「智能体 / 外部智能体」分组的候选名单，每个附智能体配置里的职责描述；外部智能体没有会话与摘要，只给名字和配置描述。同时列出当前已在队成员的显示名（形如 `worker #1`）。它列的是候选，不是当前名册——查在队成员请用 team_info。无参数。",
            serde_json::json!({
              "type": "object",
              "properties": {},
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
            "为需要持续跟进、多步推进的独立职责新建一个只属于它的队员会话并招募队员，会分配不可回收的全队编号但不会立即激活队员，之后需调用 team_send 派活；一次性、无需看过程的任务优先用 delegate；外部智能体不能作为委托目标，必须用本工具招募为队友再通过 team_send 派活。同一智能体可招募多名，编号全队递增永不复用，请离后保留原编号不被冒名。队长不能招自己（同一智能体会被拒；若需同一智能体多人协作，应由其他智能体担任队长）。新成员入队留痕不会自动叫醒你替用户回复。role 先按名字或 id 精确匹配：命中就直接招；没命中但名字相近时会返回相近候选名单（附职责首句），此时不会创建任何东西，确认准确名字后重发；连相近候选都没有时，才用 role 作新智能体名现场新建并招入队。新建时最终提示词统一为「You are {role}, {智能体内容}」：内容取 persona，没给 persona 则用预置的通用队员提示词；名字只由 role 提供，persona 不写「你叫什么」，也不做中英文切换。role 已存在时传 persona 会被拒绝，绝不覆盖已有智能体。招募前先调用 team_candidates 拿候选名单，再从名单里挑名字来招；不查名单直接猜名字是失败用法，只有明确要给队伍补一个名单里没有的全新能力时，才用新名字新建。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员智能体名或 id（优先取自 team_candidates 的候选名单）；精确命中直接招，名字相近会返回候选名单请确认，完全没有相近候选时按此名新建通用队员智能体。同一智能体可招多次，编号由系统自动分配。正例：\"worker\"；反例：\"\" 或队长自身智能体名。" },
                "duty": { "type": "string", "description": "派活触发场景（≤30 字），不写能力标签或具体议题号，可留空。正例：\"需要改前端组件、调界面样式时\"；反例：\"擅长全栈开发，负责 #42 议题\"。" },
                "persona": { "type": "string", "description": "可选，仅用于给队伍补一个现有名单里没有的全新能力：role 精确命中时会报错且不覆盖，名字与现有候选相近时也会报错；只有两者都不成立才以 role 为名新建一个智能体。这段文本只描述「这个人是什么样」，最终提示词为「You are {role}, {这段文本}」，不要自带「你叫什么」。不传则用预置的通用队员提示词。正例：\"擅长把设计稿还原成 Vue 组件，改完自测并附截图。\"；反例：role 已存在时传入，或传空串。" }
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
            "在队员不再需要、短期内可预见不会再用到，或目标队员会话损坏且推模型也无法救活时请离该队员；队员只是暂时忙、需换模型（用 team_model）或需改方向/清上下文（用 team_send）时不要请离。请离会终止其在队状态并清理会话，停止后续派活，但历史编号永久保留不复用，历史记录仍可查阅。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "displayName": { "type": "string", "description": "队员显示名（如 \"worker #2\"），也兼容智能体名或 id。正例：\"worker #2\"；反例：\"\"。" },
                "conversation_id": { "type": "string", "description": "可选，用 team_info 给出的 conversationId 精确定位。正例：\"conv-abc123\"；反例：\"\"。" }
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
            "向已在队里的队员发信派活、补背景或纠偏，可反复续发；任务完成、受阻或需要决定时会自动唤醒你，派完可继续其他独立任务或结束本轮等待唤醒。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员显示名（如 \"worker #2\"），兼容智能体名或 id；显示名精确命中，裸名仅在队内仅一名该智能体时生效，多名报歧义。正例：\"worker #2\"；反例：同名多人时的 \"worker\"。" },
                "title": { "type": "string", "description": "邮件标题，一句话写清要做什么（建议 ≤20 字）。正例：\"把登录鉴权改成 session 表\"；反例：\"关于 XX 的通知\"。" },
                "content": { "type": "string", "description": "邮件正文：写清要做什么、相关背景、负责范围与完成标准；纠偏或补充时接上最新变化。" },
                "issue": { "type": "integer", "minimum": 0, "description": "关联议题编号（看板 #N）；无看板场景填 0。正例：12 或 0；反例：-1。" },
                "conversation_id": { "type": "string", "description": "可选，用 team_info 给出的 conversationId 精确定位；同一智能体多名在队时最稳。正例：\"conv-abc123\"；反例：\"\"。" },
                "context": { "type": "string", "enum": ["keep", "fresh"], "default": "keep", "description": "发送上下文：keep=继承原有上下文；fresh=插入全新上下文分界并清空原有上下文、todo 与已加载 MCP 工具。fresh 仅用于按新计划或全新起点重做；队员名下仍有未收口议题（包括待审且用户未确认的）时会被直接拒绝，先收口或改派再用。正例：\"keep\"；反例：\"reset\"。" },
                "plan_path": { "type": "string", "description": "可选，仅 context=\"fresh\" 时允许传入；必须是目标工作区可读的现有 .md 文件且 ≤512 KiB，不读正文。正例：\".pai/plan/auth.md\"；反例：context=\"keep\" 时传入。" }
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
            "查看在队队员最近发言摘要，用于了解进展或排查卡住、无声原因；默认只读最近 1 条（上限 10 条），属于轻量摘要视图，不拉取完整长正文，队员不在队时不可读取。role 与 conversation_id 都不填会直接失败。尾部纯工具调用条目无正文时会标为「（工具调用，无正文）」，不会被当成空结果丢弃；摘要单行上限 200 字符。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "role": { "type": "string", "description": "队员显示名（如 \"worker #2\"），兼容智能体名或 id；多名同人格在队时裸名报歧义，与 conversation_id 至少填一个。正例：\"worker #2\"；反例：\"\"。" },
                "conversation_id": { "type": "string", "description": "可选，用 team_info 给出的 conversationId 精确定位；同一智能体多名在队时最稳，与 role 至少填一个。正例：\"conv-abc123\"；反例：\"\"。" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 10, "description": "读取有正文消息的条数，默认 1，上限 10；超上限会被截断并在回执说明。正例：1；反例：50。" }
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
            "队员向队长提交 Markdown 汇报（标题 + 正文），消息会立刻插入队长当前轮次并触发队长处理；尚无明确阶段结论时不要提前汇报（确实卡住需要队长定夺时改用 intent=question 提问，不要把提问包装成汇报）。title 位于界面折叠块表头、始终可见，需一行写清结论，不要写成笼统的「汇报」；content 默认收起可长写，放背景、现状、结论与下一步计划。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "title": { "type": "string", "description": "汇报标题，必填。界面折叠块始终可见的首行，一行写清结论（建议 ≤20 字）。正例：\"鉴权方案已定两份，等选\"；反例：\"汇报\"。" },
                "content": { "type": "string", "description": "汇报正文，必填，可长写。包含背景、现状、结论与下一步打算。正例：\"已完成调研，方案 A... 方案 B...\"；反例：\"\"。" },
                "intent": { "type": "string", "enum": ["report", "question"], "description": "可选：report=汇报（默认，活干完了或已有阶段结论，队长会据此更新议题状态）；question=提问（被卡住了、需要队长定夺）。不传按 report 处理；尚无明确阶段结论且也不是在提问时不要调用本工具。正例：\"question\"；反例：\"ask\"。" }
              },
              "required": ["title", "content"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinSubmitDiscussionTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "submit_discussion",
            "讨论结论的回程通道：讨论得出结论、且用户已同意提交时，用它把结论送回主会话并唤醒主会话处理；代价是主会话会立刻在当前轮次收到这条结论。何时不用：结论还没形成（还在讨论中）不要调用；用户还没同意提交时不要调用，先按讨论会话的规则在正文问一句；想改代码或改议题时不要在这里做，本工具只提交结论，执行与改议题都是主会话的事。用户在主会话能看到折叠消息（标题为结论首行），讨论会话这边只收到回执、不回显正文。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "conclusion": { "type": "string", "description": "结论正文，必填：结论句打头，后面放依据与未验证项。正例：\"建议保留普通队列，提醒消息只落历史不激活，因为全队只剩提醒时空转不起调度。未验证：空闲会话下解除挂起能否自启流程。\"；反例：\"\"（空结论会被拒）。" },
                "issue_numbers": { "type": "array", "items": { "type": "integer" }, "description": "可选：这次讨论实际围绕的议题编号，只填主会话看板上确实存在的编号；没有关联议题就留空，不要编造编号（不存在的编号会被整单拒绝）。正例：[5, 7]；反例：[\"#5\"]（字符串带 # 不是编号）。" }
              },
              "required": ["conclusion"],
              "additionalProperties": false
            }),
        )
    }
}

impl RuntimeToolMetadata for BuiltinTeamModelTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "team_model",
            "队长专属模型工具，支持查询模型成功率统计（action=\"list\"）与向指定队员推送模型配置（action=\"share\"）；非队长角色不可调用，仅需派活或清上下文时请用 team_send。list 里供应商名与模型名和界面一致；思考等级不在 list 列出（各协议可选档位一致），用户没有明确要求思考等级时不要传 reasoning_effort；share 直接传 provider + model（界面那串字）或 model_short_id，用户要求指定思考等级时才带 reasoning_effort（不传落 medium，非法档位报错并列出可用档位，不静默降档），名字匹配到多条时会报错并列出候选，不会默默选中一条。模型与短 ID 都不传则推送队长当前生效模型（不传 reasoning_effort 保持队长当前档位，传了就换该档）。list 统计中鉴权、参数与上下文超长失败单列不计入模型成功率。模型在调度准备阶段快照，队员正在跑时于 after_current_round 生效，空闲时于 next_dispatch 生效。",
            serde_json::json!({
              "type": "object",
              "properties": {
                "action": { "type": "string", "enum": ["list", "share"], "description": "必填：list=查模型统计与短 ID；share=把模型推给队员。正例：\"list\"；反例：\"switch\"。" },
                "role": { "type": "string", "description": "action=\"share\" 时必填：目标队员显示名（如 \"worker #2\"），兼容智能体名或 id。正例：\"worker #2\"；反例：\"\"。" },
                "model_short_id": { "type": ["integer", "string"], "description": "可选：list 里模型条目的短 ID（备选寻址，优先于名字）；留空则继续看 provider + model，再留空才推队长当前生效模型。正例：3；反例：\"nonexistent-id\"。" },
                "provider": { "type": "string", "description": "可选：要推的供应商名，与 model 必须同给；也接受供应商短 ID 写法（\"#12\"）。前后空格忽略。不要传内部配置 id。正例：\"某某供应商\"; \"#12\"；反例：\"api-provider-1770725684535\"。" },
                "model": { "type": "string", "description": "可选：要推的模型名，与 provider 必须同给；界面上那串字，前后空格忽略，大小写不敏感。正例：\"deepseek-v4.1-flash\"；反例：\"\"。" },
                "conversation_id": { "type": "string", "description": "action=\"share\" 时可选，用 team_info 给出的 conversationId 精确定位。正例：\"conv-abc123\"；反例：\"\"。" },
                "reasoning_effort": { "type": "string", "description": "可选：思考等级，支持 none / low / medium / high / xhigh / max（codex 协议为 low / medium / high / xhigh / max）；前后空格忽略，大小写不敏感。除非用户明确要求思考等级，否则不要传这个参数：推指定模型不传落 medium，推队长当前模型不传保持队长当前档位；传了就换成该档。非法档位会报错并列出可用档位。正例：\"high\"；反例：\"ultra\"。" }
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

impl RuntimeValueTool for BuiltinTeamCandidatesTool {
    const NAME: &'static str = "team_candidates";
    type Args = TeamCandidatesToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, _args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_team_candidates(&self.app_state, &self.session_id)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 team_candidates 执行失败 错误={err}"
                ));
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
                .await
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
                .await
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

impl RuntimeValueTool for BuiltinSubmitDiscussionTool {
    const NAME: &'static str = "submit_discussion";
    type Args = SubmitDiscussionToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let result = builtin_submit_discussion(&self.app_state, &self.session_id, args)
                .map_err(ToolInvokeError::from);
            if let Err(err) = &result {
                runtime_log_error(format!(
                    "[工具] 内置工具 submit_discussion 执行失败 错误={err}"
                ));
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
            r#"一次性委托：把一份活交给子智能体，在它自己的上下文里跑完并把结论交回即结束；它看不到你这个会话的对话，中途也补不了话、改不了方向，所以需要的一切都必须在这一次调用里写全。

**何时用**（`targetAgent` 必填，照抄「当前可用智能体」名单里的名字或 id）：

- `explore`（子智能体）—— 只读探索代码库：找文件、搜代码、梳理模块结构与调用链。不了解代码时，按模块或层次拆出 1~3 个 `explore`（`mode: background`）并发摸清地图，每个只查一块区域；定位具体故障与改代码由当前会话或队员在拿到地图后接手。调用时写明详略程度：quick 只做基本搜索，medium 一般探索，very thorough 跨多处全面排查；结论带绝对路径。
- `reviewer`（子智能体）—— 审查一次改动，给出问题清单。对象是工作区改动（含未跟踪文件）、当前分支相对基线的差异、某次提交或一段说明。只报这次改动引入的、具体可修的问题；不报旧账，不报"可能影响别处"这种没有实据的。宁缺勿滥，没查出问题也要明说。一条问题一条，标题带 [P0]–[P3]，文件:行号要给，行范围尽量短。
- `worker`（子智能体）—— 有标准流程、有多个被处理对象、需要并行走流程时用。调用时写明三样：标准流程（每一步做什么）、交付格式、这次带哪几个对象（例：一批图片的路径、一批模块名、一批待改文件）。一个 worker 只处理 1~3 个对象，对象多就一条消息发多个调用，各带各的对象并行走流程。

**何时不用**：

- 边界和改法已经明确的小改动，或直接能答的问题 → 自己直接做。
- 需要定位复杂故障、持续修改代码或来回确认方向 → 用 `team_recruit` 招募队友并通过 `team_send` 派活。"#,
            serde_json::json!({
              "type": "object",
              "properties": {
                "mode": {
                  "type": "string",
                  "enum": ["wait", "background"],
                  "default": "background",
                  "description": "wait = 当前回合阻塞等待结果；background = 后台跑完自动把结果写回并唤醒当前会话。探索摸底与并发子任务一律发 background；只有单步且必须同步拿到结果的调用才用 wait。"
                },
                "targetAgent": {
                  "type": "string",
                  "description": "必填。只能是子智能体（worker / reviewer / explore），取值填「当前可用智能体」名单里对应行的名字；重名时用该行跟在名字后面的 id。"
                },
                "model": {
                  "type": "string",
                  "description": "可选，强制指定模型：与 team_model(action=list) 同一套寻址——传「供应商名/模型名」（界面那串字，模型名自身可含 /），同名供应商时传「#供应商短ID/模型名」；也接受裸模型名（唯一命中时）。同一模型的多思考档位不算多义，档位用 reasoning_effort 指定，不传落 medium。传了就置顶覆盖目标模型，wait 与 background 都生效。"
                },
                "reasoning_effort": {
                  "type": "string",
                  "description": "可选，思考等级，需要与 model 一起传；支持 none / low / medium / high / xhigh / max（codex 协议为 low / medium / high / xhigh / max）；前后空格忽略，大小写不敏感。不传落 medium；非法档位会报错并列出可用档位，不会静默降档。"
                },
                "prompt": {
                  "type": "string",
                  "description": "交给子智能体完成的内容。它看不到你的对话、跑完会话就销毁，所以这一段必须写全：要做什么、为什么、已知事实与已排除的方向、交付要求与范围边界。查事实就给问题，别给死步骤。要改东西就写清文件路径、行号、具体改什么，不要写「你根据结果看着改」。说明这次是要它改代码还是只做调研；要短回复就写清上限（例：200 字以内）。"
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
