// openmcp：复用现有 PAI MCP 端点进程与路由，对外提供无会话、无审查的工具集。
// 本文件同样由 `mcp.rs` 以 include! 拼进 main.rs 同一作用域。

const OPEN_MCP_SESSION_HEADER: &str = "mcp-session-id";
const OPEN_MCP_TOOL_SESSION_ID: &str = "openmcp";

/// openmcp 对外保留的内置工具名单：只收不依赖 PAI 会话、队伍、看板、联系人语义的工具。
///
/// 逐项依据（实现时按代码核对）：
/// - 文件/终端/网络/记忆/桌面：`fetch`、`websearch`、`remember`、`recall`、`operate`、
///   `windows`、`read`、`read_media`、`exec`、`config`、`write`、`delete`、`update`、`move`
/// - 图像生成：`image_generate`、`image_edit`、`image_to_video`
///
/// 明确排除：`code_execution`（需要 `PtcExecutorBuildInput` 的会话兄弟工具快照与
/// `LocalMainChatOnly` 作用域）、`browser_*`（按会话实例键取页面）、`team_*`/`kanban_*`/
/// `submit_discussion`、`plan`/`update_todo`/`wrap_up`/`mark_chapter`/`question`/
/// `create_goal`/`update_goal`/`get_session`/`inform_session`/`background`/`server`/
/// `automation`/`timer`/`delegate`/`deeprecall*`/`meme`/`contact_send_files`/`get_tool`/
/// `pai_prompt`。
const OPEN_MCP_BUILTIN_TOOL_NAMES: [&str; 17] = [
    "fetch",
    "websearch",
    "remember",
    "recall",
    "operate",
    "windows",
    "read",
    "read_media",
    "exec",
    "config",
    "write",
    "delete",
    "update",
    "move",
    "image_generate",
    "image_edit",
    "image_to_video",
];

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenMcpStatus {
    enabled: bool,
    url: String,
    status_kind: OpenMcpStatusKind,
    status_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum OpenMcpStatusKind {
    Running,
    Disabled,
    Unavailable,
}

/// openmcp 管理命令的失败分类（R6：结构化错误，不让上层解析文案）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum OpenMcpError {
    /// 读写 app_config.json 失败（内部缺陷）。
    Storage { message: String },
}

impl std::fmt::Display for OpenMcpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage { message } => write!(f, "读写 openmcp 配置失败：{message}"),
        }
    }
}

impl From<String> for OpenMcpError {
    fn from(message: String) -> Self {
        Self::Storage { message }
    }
}

fn open_mcp_build_status(
    enabled: bool,
    web_access_password: &str,
    endpoint_port: Option<u16>,
) -> OpenMcpStatus {
    if !enabled {
        return OpenMcpStatus {
            enabled: false,
            url: String::new(),
            status_kind: OpenMcpStatusKind::Disabled,
            status_text: "未开启".to_string(),
        };
    }
    let password = web_access_password.trim();
    if password.is_empty() {
        return OpenMcpStatus {
            enabled: true,
            url: String::new(),
            status_kind: OpenMcpStatusKind::Unavailable,
            status_text: "缺少访问密码".to_string(),
        };
    }
    let Some(port) = endpoint_port else {
        return OpenMcpStatus {
            enabled: true,
            url: String::new(),
            status_kind: OpenMcpStatusKind::Unavailable,
            status_text: "MCP 端点未就绪（启动失败或尚未完成）".to_string(),
        };
    };
    OpenMcpStatus {
        enabled: true,
        url: format!("http://127.0.0.1:{port}/mcp/{password}"),
        status_kind: OpenMcpStatusKind::Running,
        status_text: "运行中".to_string(),
    }
}

fn open_mcp_status_for_state(state: &AppState) -> Result<OpenMcpStatus, OpenMcpError> {
    let config = state_read_config_cached(state)?;
    Ok(open_mcp_build_status(
        config.open_mcp.enabled,
        &config.web_access_password,
        pai_mcp_endpoint().map(|endpoint| endpoint.port),
    ))
}

fn open_mcp_set_enabled_inner(
    state: &AppState,
    enabled: bool,
) -> Result<OpenMcpStatus, OpenMcpError> {
    let mut updated_config: Option<AppConfig> = None;
    let started_at = std::time::Instant::now();
    state_mutate_config_cached(state, |config| {
        config.open_mcp.enabled = enabled;
        updated_config = Some(config.clone());
        Ok(())
    })?;
    let config = updated_config.ok_or_else(|| OpenMcpError::Storage {
        message: "配置更新未返回结果".to_string(),
    })?;
    let elapsed_ms = started_at.elapsed().as_millis();
    let endpoint_port = pai_mcp_endpoint().map(|endpoint| endpoint.port);
    runtime_log_info(format!(
        "[开放MCP] 完成 任务=切换启用开关 状态={} 触发条件=设置页 端口={} 耗时毫秒={}",
        if enabled { "开启" } else { "关闭" },
        endpoint_port
            .map(|port| port.to_string())
            .unwrap_or_else(|| "未就绪".to_string()),
        elapsed_ms
    ));
    Ok(open_mcp_build_status(
        config.open_mcp.enabled,
        &config.web_access_password,
        endpoint_port,
    ))
}

#[tauri::command]
async fn open_mcp_get_status(
    state: State<'_, AppState>,
) -> Result<OpenMcpStatus, OpenMcpError> {
    let app_state = state.inner().clone();
    offload_blocking_with_error("open_mcp_get_status", move || {
        open_mcp_status_for_state(&app_state)
    })
    .await
}

#[tauri::command]
async fn open_mcp_set_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<OpenMcpStatus, OpenMcpError> {
    let app_state = state.inner().clone();
    offload_blocking_with_error("open_mcp_set_enabled", move || {
        open_mcp_set_enabled_inner(&app_state, enabled)
    })
    .await
}

fn open_mcp_constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let max_len = left.len().max(right.len());
    let mut diff = left.len() ^ right.len();
    for index in 0..max_len {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        diff |= usize::from(a ^ b);
    }
    diff == 0
}

fn open_mcp_bearer_token(headers: &axum::http::HeaderMap) -> Option<String> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .trim();
    let (scheme, rest) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = rest.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn open_mcp_authenticate(
    state: &AppState,
    path_token: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> bool {
    let Ok(config) = state_read_config_cached(state) else {
        return false;
    };
    if !config.open_mcp.enabled {
        return false;
    }
    let expected = config.web_access_password.trim();
    if expected.is_empty() {
        return false;
    }
    let supplied = match path_token {
        Some(token) => token.trim().to_string(),
        None => match open_mcp_bearer_token(headers) {
            Some(token) => token,
            None => return false,
        },
    };
    open_mcp_constant_time_eq(&supplied, expected)
}

fn open_mcp_session_header(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get(OPEN_MCP_SESSION_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn open_mcp_sessions_lock(
    server_state: &PaiMcpServerState,
) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
    server_state
        .open_mcp_sessions
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn open_mcp_session_exists(server_state: &PaiMcpServerState, session_id: &str) -> bool {
    open_mcp_sessions_lock(server_state).contains(session_id)
}

fn open_mcp_create_session(server_state: &PaiMcpServerState) -> String {
    let session_id = Uuid::new_v4().to_string();
    open_mcp_sessions_lock(server_state).insert(session_id.clone());
    session_id
}

fn open_mcp_remove_session(server_state: &PaiMcpServerState, session_id: &str) -> bool {
    open_mcp_sessions_lock(server_state).remove(session_id)
}

fn open_mcp_memory_context() -> MemoryAgentContext {
    MemoryAgentContext {
        owner_agent_id: None,
        effective_agent_id: OPEN_MCP_TOOL_SESSION_ID.to_string(),
        private_memory_enabled: false,
        recall_enabled: true,
    }
}

fn open_mcp_builtin_config_allows(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    tool_name: &str,
) -> bool {
    match tool_name {
        "operate" | "windows" => app_config.desktop_operate_enabled,
        "image_generate" | "image_edit" => app_config
            .image_generation_model_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some(),
        "image_to_video" => app_config
            .image_to_video_model_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some(),
        "read_media" => {
            selected_api.enable_image
                || app_config
                    .vision_api_config_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_some()
        }
        _ => true,
    }
}

fn open_mcp_filter_tool_schemas(
    schemas: Vec<CachedRuntimeToolSchema>,
    app_config: &AppConfig,
    selected_api: &ApiConfig,
) -> Vec<CachedRuntimeToolSchema> {
    let mut seen_names = std::collections::HashSet::<String>::new();
    schemas
        .into_iter()
        .filter(|schema| {
            if schema.compatibility_error.is_some() {
                return false;
            }
            let name = schema.definition.name.trim();
            if name.is_empty() {
                return false;
            }
            match &schema.source {
                CachedRuntimeToolSource::Builtin => {
                    OPEN_MCP_BUILTIN_TOOL_NAMES
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(name))
                        && open_mcp_builtin_config_allows(app_config, selected_api, name)
                }
                CachedRuntimeToolSource::Mcp { .. } => true,
            }
        })
        .filter(|schema| seen_names.insert(schema.definition.name.trim().to_ascii_lowercase()))
        .collect()
}

fn open_mcp_available_tools(state: &AppState) -> Vec<CachedRuntimeToolSchema> {
    let mut schemas = read_global_tool_schema_cache(Some(state));
    if schemas.is_empty() {
        schemas = refresh_global_tool_schema_cache(state);
    }
    let app_config = state_read_config_cached(state).unwrap_or_default();
    let selected_api = resolve_selected_api_config(&app_config, None).unwrap_or_default();
    open_mcp_filter_tool_schemas(schemas, &app_config, &selected_api)
}

fn open_mcp_tools_list_result(state: &AppState) -> serde_json::Value {
    let definitions: Vec<ProviderToolDefinition> = open_mcp_available_tools(state)
        .into_iter()
        .map(|schema| schema.definition)
        .collect();
    pai_mcp_tools_list_result(&definitions)
}

fn open_mcp_log_call(tool_name: &str, outcome: &str, elapsed_ms: u128) {
    runtime_log_info(format!(
        "[开放MCP] 完成 任务=tools/call 工具={tool_name} 结果={outcome} 耗时毫秒={elapsed_ms}"
    ));
}

async fn open_mcp_tools_call(
    state: &AppState,
    params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let tool_name = params
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "tools/call 缺少工具名".to_string())?
        .to_string();
    let available = open_mcp_available_tools(state);
    let Some(schema) = available
        .into_iter()
        .find(|schema| schema.definition.name.trim() == tool_name)
    else {
        return Ok(pai_mcp_tool_error_result(&format!(
            "工具不存在: {tool_name}"
        )));
    };
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let args_json =
        serde_json::to_string(&arguments).map_err(|err| format!("工具参数序列化失败: {err}"))?;
    let app_config =
        state_read_config_cached(state).map_err(|err| format!("读取配置失败: {err}"))?;
    let selected_api = resolve_selected_api_config(&app_config, None).unwrap_or_default();
    let tool: Arc<dyn RuntimeToolDyn> = match &schema.source {
        CachedRuntimeToolSource::Builtin => {
            let memory_context = open_mcp_memory_context();
            build_openmcp_builtin_runtime_tool_executor(
                state,
                &selected_api,
                &memory_context,
                OPEN_MCP_TOOL_SESSION_ID,
                &tool_name,
            )?
        }
        CachedRuntimeToolSource::Mcp {
            server_id,
            runtime_tool_name,
            ..
        } => build_openmcp_mcp_runtime_tool_executor(
            state,
            server_id,
            runtime_tool_name,
            &schema.definition,
        )?,
    };
    let started_at = std::time::Instant::now();
    match tool.call_json(args_json).await {
        Ok(result) => {
            open_mcp_log_call(&tool_name, "成功", started_at.elapsed().as_millis());
            Ok(pai_mcp_tool_result(&result))
        }
        Err(err) => {
            let detail: String = err.chars().take(200).collect();
            open_mcp_log_call(
                &tool_name,
                &format!("失败 错误={detail}"),
                started_at.elapsed().as_millis(),
            );
            Ok(pai_mcp_tool_error_result(&err))
        }
    }
}

fn open_mcp_response_should_use_sse(headers: &axum::http::HeaderMap) -> bool {
    let Some(accept) = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let mut has_json = false;
    let mut has_sse = false;
    for part in accept.split(',') {
        let media = part
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if media == "text/event-stream" {
            has_sse = true;
        } else if media == "application/json"
            || media == "application/*"
            || media == "*/*"
            || media.ends_with("+json")
        {
            has_json = true;
        }
    }
    has_sse && !has_json
}

fn open_mcp_rpc_response(
    headers: &axum::http::HeaderMap,
    payload: serde_json::Value,
    session_id: Option<&str>,
) -> axum::response::Response {
    use axum::response::IntoResponse as _;

    if open_mcp_response_should_use_sse(headers) {
        let data = serde_json::to_string(&payload).unwrap_or_else(|err| {
            runtime_log_error(format!(
                "[开放MCP] 失败 任务=序列化SSE应答 错误={err}"
            ));
            "{}".to_string()
        });
        let mut builder = axum::response::Response::builder()
            .status(axum::http::StatusCode::OK)
            .header(axum::http::header::CONTENT_TYPE, "text/event-stream")
            .header(axum::http::header::CACHE_CONTROL, "no-cache");
        if let Some(session_id) = session_id {
            builder = builder.header(OPEN_MCP_SESSION_HEADER, session_id);
        }
        return builder
            .body(axum::body::Body::from(format!(
                "event: message\ndata: {data}\n\n"
            )))
            .expect("SSE 响应头与状态均为静态值，必然能构造");
    }
    let body = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
    let mut builder = axum::response::Response::builder()
        .status(axum::http::StatusCode::OK)
        .header(axum::http::header::CONTENT_TYPE, "application/json");
    if let Some(session_id) = session_id {
        builder = builder.header(OPEN_MCP_SESSION_HEADER, session_id);
    }
    let response = builder
        .body(axum::body::Body::from(body))
        .expect("JSON 响应头与状态均为静态值，必然能构造");
    response.into_response()
}

fn open_mcp_empty_response(status: axum::http::StatusCode) -> axum::response::Response {
    axum::response::Response::builder()
        .status(status)
        .body(axum::body::Body::empty())
        .expect("空响应状态码为常量，必然能构造")
}

async fn open_mcp_post_core(
    path_token: Option<String>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
    server_state: PaiMcpServerState,
) -> axum::response::Response {
    if !open_mcp_authenticate(
        &server_state.app_state,
        path_token.as_deref(),
        &headers,
    ) {
        return open_mcp_empty_response(axum::http::StatusCode::NOT_FOUND);
    }
    let request: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(err) => {
            let payload = pai_mcp_error_response(
                serde_json::Value::Null,
                -32700,
                format!("请求不是合法 JSON: {err}"),
            )
            .0;
            return open_mcp_rpc_response(&headers, payload, None);
        }
    };
    let id = request.get("id").cloned();
    let method = request
        .get("method")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if method != "initialize" {
        if let Some(session_id) = open_mcp_session_header(&headers) {
            if !open_mcp_session_exists(&server_state, &session_id) {
                return open_mcp_empty_response(axum::http::StatusCode::NOT_FOUND);
            }
        }
    }
    let Some(id) = id else {
        return open_mcp_empty_response(axum::http::StatusCode::ACCEPTED);
    };
    let params = request
        .get("params")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let mut session_id: Option<String> = None;
    let payload = match method.as_str() {
        "initialize" => {
            session_id = Some(open_mcp_create_session(&server_state));
            pai_mcp_ok_response(id, pai_mcp_initialize_result(&params)).0
        }
        "ping" => pai_mcp_ok_response(id, serde_json::json!({})).0,
        "tools/list" => {
            let result = open_mcp_tools_list_result(&server_state.app_state);
            pai_mcp_ok_response(id, result).0
        }
        "tools/call" => {
            match open_mcp_tools_call(&server_state.app_state, &params).await {
                Ok(result) => pai_mcp_ok_response(id, result).0,
                Err(message) => pai_mcp_error_response(id, -32602, message).0,
            }
        }
        other => {
            pai_mcp_error_response(id, -32601, format!("Method not found: {other}")).0
        }
    };
    open_mcp_rpc_response(&headers, payload, session_id.as_deref())
}

async fn open_mcp_root_post_handler(
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    open_mcp_post_core(None, headers, body, server_state).await
}

async fn open_mcp_path_post_handler(
    axum::extract::Path(token): axum::extract::Path<String>,
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    open_mcp_post_core(Some(token), headers, body, server_state).await
}

async fn open_mcp_get_core(
    path_token: Option<&str>,
    headers: &axum::http::HeaderMap,
    server_state: &PaiMcpServerState,
) -> axum::response::Response {
    if !open_mcp_authenticate(&server_state.app_state, path_token, headers) {
        return open_mcp_empty_response(axum::http::StatusCode::NOT_FOUND);
    }
    open_mcp_empty_response(axum::http::StatusCode::METHOD_NOT_ALLOWED)
}

async fn open_mcp_root_get_handler(
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    open_mcp_get_core(None, &headers, &server_state).await
}

async fn open_mcp_path_get_handler(
    axum::extract::Path(token): axum::extract::Path<String>,
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    open_mcp_get_core(Some(&token), &headers, &server_state).await
}

async fn open_mcp_delete_core(
    path_token: Option<&str>,
    headers: &axum::http::HeaderMap,
    server_state: &PaiMcpServerState,
) -> axum::response::Response {
    if !open_mcp_authenticate(&server_state.app_state, path_token, headers) {
        return open_mcp_empty_response(axum::http::StatusCode::NOT_FOUND);
    }
    let Some(session_id) = open_mcp_session_header(headers) else {
        return open_mcp_empty_response(axum::http::StatusCode::NO_CONTENT);
    };
    if !open_mcp_remove_session(server_state, &session_id) {
        return open_mcp_empty_response(axum::http::StatusCode::NOT_FOUND);
    }
    runtime_log_info("[开放MCP] 完成 任务=结束会话 状态=完成".to_string());
    open_mcp_empty_response(axum::http::StatusCode::NO_CONTENT)
}

async fn open_mcp_root_delete_handler(
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    open_mcp_delete_core(None, &headers, &server_state).await
}

async fn open_mcp_path_delete_handler(
    axum::extract::Path(token): axum::extract::Path<String>,
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    open_mcp_delete_core(Some(&token), &headers, &server_state).await
}

#[cfg(test)]
mod open_mcp_tests {
    use super::*;

    fn open_mcp_test_fixture(enabled: bool, web_access_password: &str) -> AppState {
        let state = crate::tests::test_chat_runtime_state();
        let mut selected_api = ApiConfig::default();
        selected_api.id = api_endpoint_id(
            "openmcp-provider",
            "gpt-4o-mini",
            &default_reasoning_effort(),
        );
        selected_api.name = "OpenMCP 测试模型".to_string();
        selected_api.enable_tools = true;

        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "openmcp-provider".to_string(),
            name: "OpenMCP 测试供应商".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_keys: vec!["k".to_string()],
            models: vec![ApiModelConfig {
                model: "gpt-4o-mini".to_string(),
                ..ApiModelConfig::default()
            }],
            ..ApiProviderConfig::default()
        }];
        config.expert_api_config_id = selected_api.id.clone();
        config.web_access_password = web_access_password.to_string();
        config.open_mcp = OpenMcpConfig {
            enabled,
            ..Default::default()
        };
        write_config(&state.config_path, &config).expect("write config");

        let mut agent = default_agent();
        agent.id = "openmcp-agent".to_string();
        agent.name = "OpenMCP 测试人格".to_string();
        agent.child_agent_ids = Vec::new();
        state_write_agents_cached(&state, &[agent, default_user_persona()])
            .expect("write agents");
        refresh_global_tool_schema_cache(&state);
        state
    }

    async fn spawn_open_mcp_test_server(
        state: AppState,
        internal_token: &str,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let router = pai_mcp_router(state, internal_token.to_string());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("绑定测试端口");
        let port = listener.local_addr().expect("监听地址").port();
        let handle = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("测试服务");
        });
        (port, handle)
    }

    async fn open_mcp_send(
        port: u16,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
        headers: &[(&str, &str)],
    ) -> reqwest::Response {
        let mut request = reqwest::Client::new().request(
            method,
            format!("http://127.0.0.1:{port}{path}"),
        );
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        request.send().await.expect("开放MCP 请求")
    }

    fn open_mcp_init_body() -> serde_json::Value {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-06-18" },
        })
    }

    fn open_mcp_session_id_of(response: &reqwest::Response) -> String {
        response
            .headers()
            .get(OPEN_MCP_SESSION_HEADER)
            .and_then(|value| value.to_str().ok())
            .expect("initialize 必须回 Mcp-Session-Id")
            .to_string()
    }

    async fn open_mcp_json_body(response: reqwest::Response) -> serde_json::Value {
        let text = response.text().await.unwrap_or_default();
        serde_json::from_str(&text)
            .unwrap_or_else(|err| panic!("预期 JSON 应答，实际内容: {text}; 错误: {err}"))
    }

    #[test]
    fn open_mcp_config_and_status_should_keep_password_when_toggling() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(false, "web-pass-keep");
        let disabled = open_mcp_status_for_state(&state).expect("读取状态");
        assert_eq!(disabled.status_kind, OpenMcpStatusKind::Disabled);
        assert!(disabled.url.is_empty());

        let enabled = open_mcp_set_enabled_inner(&state, true).expect("开启");
        assert!(enabled.enabled);
        assert_eq!(enabled.status_kind, OpenMcpStatusKind::Unavailable);
        assert!(enabled.url.is_empty());
        assert!(enabled.status_text.contains("端点未就绪"));
        let persisted = state_read_config_cached(&state).expect("读回配置");
        assert_eq!(persisted.web_access_password, "web-pass-keep");

        let disabled_again = open_mcp_set_enabled_inner(&state, false).expect("关闭");
        assert!(!disabled_again.enabled);
        assert!(disabled_again.url.is_empty());
        let persisted = state_read_config_cached(&state).expect("读回配置");
        assert_eq!(persisted.web_access_password, "web-pass-keep");

        let enabled_again = open_mcp_set_enabled_inner(&state, true).expect("再次开启");
        assert!(enabled_again.enabled);
        let persisted = state_read_config_cached(&state).expect("读回配置");
        assert_eq!(
            persisted.web_access_password, "web-pass-keep",
            "开关切换不得改动访问密码"
        );

        let running = open_mcp_build_status(true, " web_running_pass ", Some(43210));
        assert_eq!(running.status_kind, OpenMcpStatusKind::Running);
        assert_eq!(
            running.url,
            "http://127.0.0.1:43210/mcp/web_running_pass"
        );
        assert_eq!(running.status_text, "运行中");

        let missing_password = open_mcp_build_status(true, " ", Some(43210));
        assert_eq!(missing_password.status_kind, OpenMcpStatusKind::Unavailable);
        assert!(missing_password.url.is_empty());
        assert_eq!(missing_password.status_text, "缺少访问密码");
    }

    #[test]
    fn open_mcp_memory_context_should_match_contract() {
        let context = open_mcp_memory_context();
        assert_eq!(context.owner_agent_id, None);
        assert_eq!(context.effective_agent_id, "openmcp");
        assert!(!context.private_memory_enabled);
        assert!(context.recall_enabled);
        assert_eq!(delegate_session_conversation_id(OPEN_MCP_TOOL_SESSION_ID), None);
    }

    #[test]
    fn open_mcp_filter_should_apply_allowlist_config_gates_and_mcp() {
        let definition = |name: &str| ProviderToolDefinition {
            name: name.to_string(),
            description: format!("{name} 说明"),
            parameters: serde_json::json!({ "type": "object" }),
        };
        let mut config = AppConfig::default();
        config.desktop_operate_enabled = false;
        config.image_generation_model_id = None;
        config.image_to_video_model_id = None;
        config.vision_api_config_id = None;
        let mut selected = ApiConfig::default();
        selected.enable_image = false;

        let schemas = vec![
            CachedRuntimeToolSchema::builtin(definition("read")),
            CachedRuntimeToolSchema::builtin(definition("READ")),
            CachedRuntimeToolSchema::builtin(definition("code_execution")),
            CachedRuntimeToolSchema::builtin(definition("operate")),
            CachedRuntimeToolSchema::builtin(definition("windows")),
            CachedRuntimeToolSchema::builtin(definition("read_media")),
            CachedRuntimeToolSchema::builtin(definition("image_generate")),
            CachedRuntimeToolSchema::mcp("srv", "Srv", "remote_tool", None, definition("mcp_remote")),
            CachedRuntimeToolSchema::mcp(
                "srv",
                "Srv",
                "bad_tool",
                Some("不兼容".to_string()),
                definition("mcp_bad"),
            ),
        ];
        let names: Vec<String> = open_mcp_filter_tool_schemas(schemas, &config, &selected)
            .into_iter()
            .map(|schema| schema.definition.name)
            .collect();
        assert_eq!(names, vec!["read".to_string(), "mcp_remote".to_string()]);

        config.desktop_operate_enabled = true;
        config.image_generation_model_id = Some("img".to_string());
        config.image_to_video_model_id = Some("vid".to_string());
        config.vision_api_config_id = Some("vision".to_string());
        selected.enable_image = true;
        let gated = vec![
            CachedRuntimeToolSchema::builtin(definition("operate")),
            CachedRuntimeToolSchema::builtin(definition("windows")),
            CachedRuntimeToolSchema::builtin(definition("read_media")),
            CachedRuntimeToolSchema::builtin(definition("image_generate")),
            CachedRuntimeToolSchema::builtin(definition("image_edit")),
            CachedRuntimeToolSchema::builtin(definition("image_to_video")),
        ];
        let names: Vec<String> = open_mcp_filter_tool_schemas(gated, &config, &selected)
            .into_iter()
            .map(|schema| schema.definition.name)
            .collect();
        assert_eq!(
            names,
            vec![
                "operate".to_string(),
                "windows".to_string(),
                "read_media".to_string(),
                "image_generate".to_string(),
                "image_edit".to_string(),
                "image_to_video".to_string(),
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn open_mcp_http_should_negotiate_session_auth_and_transport() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(true, "web_path_pass");
        let (port, handle) = spawn_open_mcp_test_server(state, "test-token-123").await;

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/wrong-key",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
        assert!(
            response.text().await.unwrap_or_default().is_empty(),
            "鉴权失败必须是空 404"
        );

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp",
            Some(open_mcp_init_body()),
            &[
                ("accept", "application/json"),
                ("authorization", "Bearer wrong-key"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(open_mcp_init_body()),
            &[],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json")
        );
        let session = open_mcp_session_id_of(&response);
        assert!(!session.is_empty());
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["id"], serde_json::json!(1));
        assert_eq!(
            body["result"]["protocolVersion"],
            serde_json::json!("2025-06-18")
        );
        assert_eq!(body["result"]["serverInfo"]["name"], serde_json::json!("pai"));

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(open_mcp_init_body()),
            &[("accept", "text/event-stream")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("text/event-stream")
        );
        let sse_session = open_mcp_session_id_of(&response);
        assert!(!sse_session.is_empty());
        let sse_text = response.text().await.unwrap_or_default();
        assert!(sse_text.starts_with("event: message\ndata: "), "SSE 格式: {sse_text}");
        let data = sse_text
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .expect("SSE 必须带 data 行");
        let sse_body: serde_json::Value =
            serde_json::from_str(data).expect("SSE data 必须是 JSON");
        assert_eq!(sse_body["result"]["serverInfo"]["name"], serde_json::json!("pai"));

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })),
            &[
                ("accept", "application/json, text/event-stream"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json"),
            "同时接受 JSON 与 SSE 时必须回 JSON"
        );
        let ping = open_mcp_json_body(response).await;
        assert_eq!(ping["result"], serde_json::json!({}));

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", "missing-session"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 4, "method": "ping" })),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK, "缺 session 头必须容忍");
        let ping = open_mcp_json_body(response).await;
        assert_eq!(ping["result"], serde_json::json!({}));

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::ACCEPTED);
        assert!(response.text().await.unwrap_or_default().is_empty());

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let tools = open_mcp_json_body(response).await;
        assert!(tools["result"]["tools"].is_array(), "tools/list 必须含 tools 数组: {tools}");

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 6, "method": "unknown/method" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let unknown = open_mcp_json_body(response).await;
        assert_eq!(unknown["error"]["code"], serde_json::json!(-32601));

        let response = open_mcp_send(
            port,
            reqwest::Method::GET,
            "/mcp/web_path_pass",
            None,
            &[],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::METHOD_NOT_ALLOWED);

        let response = open_mcp_send(
            port,
            reqwest::Method::GET,
            "/mcp/wrong-key",
            None,
            &[],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::GET,
            "/mcp",
            None,
            &[],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::DELETE,
            "/mcp/web_path_pass",
            None,
            &[("mcp-session-id", &session)],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NO_CONTENT);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_path_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 7, "method": "ping" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::DELETE,
            "/mcp/web_path_pass",
            None,
            &[("mcp-session-id", &session)],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp",
            Some(open_mcp_init_body()),
            &[
                ("accept", "application/json"),
                ("authorization", "Bearer web_path_pass"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let bearer_session = open_mcp_session_id_of(&response);

        let response = open_mcp_send(
            port,
            reqwest::Method::GET,
            "/mcp",
            None,
            &[("authorization", "Bearer web_path_pass")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::METHOD_NOT_ALLOWED);

        let response = open_mcp_send(
            port,
            reqwest::Method::DELETE,
            "/mcp",
            None,
            &[
                ("authorization", "Bearer web_path_pass"),
                ("mcp-session-id", &bearer_session),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NO_CONTENT);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/test-token-123/conv-1",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(
            response.status(),
            reqwest::StatusCode::OK,
            "既有会话路由必须与 openmcp 路由共存且行为不变"
        );
        let existing = open_mcp_json_body(response).await;
        assert_eq!(existing["result"]["serverInfo"]["name"], serde_json::json!("pai"));

        handle.abort();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn open_mcp_http_disabled_should_return_404_but_keep_existing_route() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(false, "web_disabled_pass");
        let (port, handle) = spawn_open_mcp_test_server(state, "test-token-123").await;

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_disabled_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp",
            Some(open_mcp_init_body()),
            &[
                ("accept", "application/json"),
                ("authorization", "Bearer web_disabled_pass"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::GET,
            "/mcp/web_disabled_pass",
            None,
            &[],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::DELETE,
            "/mcp/web_disabled_pass",
            None,
            &[("mcp-session-id", "whatever")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/test-token-123/conv-1",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);

        handle.abort();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn open_mcp_password_change_should_invalidate_old_token_immediately() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(true, "web_old_pass");
        let (port, handle) = spawn_open_mcp_test_server(state.clone(), "test-token-123").await;

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_old_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);

        state_mutate_config_cached(&state, |config| {
            config.web_access_password = "web_new_pass".to_string();
            Ok(())
        })
        .expect("修改访问密码");
        let persisted = state_read_config_cached(&state).expect("读回配置");
        assert_eq!(persisted.web_access_password, "web_new_pass");

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_old_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_new_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp",
            Some(open_mcp_init_body()),
            &[
                ("accept", "application/json"),
                ("authorization", "Bearer web_old_pass"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp",
            Some(open_mcp_init_body()),
            &[
                ("accept", "application/json"),
                ("authorization", "Bearer web_new_pass"),
            ],
        )
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);

        handle.abort();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn open_mcp_tools_list_should_keep_allowed_and_exclude_others() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(true, "web_tools_pass");
        let (port, handle) = spawn_open_mcp_test_server(state, "test-token-123").await;

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_tools_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        let session = open_mcp_session_id_of(&response);

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_tools_pass",
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        let names: Vec<String> = body["result"]["tools"]
            .as_array()
            .expect("tools 数组")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect();

        for expected in [
            "fetch", "websearch", "remember", "recall", "windows", "read", "exec", "config",
            "write", "delete", "update", "move",
        ] {
            assert!(
                names.iter().any(|name| name == expected),
                "保留工具缺少 {expected}: {names:?}"
            );
        }
        for excluded in [
            "code_execution",
            "background",
            "server",
            "automation",
            "timer",
            "plan",
            "update_todo",
            "wrap_up",
            "mark_chapter",
            "question",
            "create_goal",
            "update_goal",
            "get_session",
            "inform_session",
            "team_info",
            "team_candidates",
            "team_recruit",
            "team_send",
            "team_dismiss_member",
            "team_read",
            "team_model",
            "team_report",
            "submit_discussion",
            "delegate",
            "deeprecall",
            "deeprecall_search",
            "deeprecall_context",
            "meme",
            "contact_send_files",
            "get_tool",
            "pai_prompt",
        ] {
            assert!(
                names.iter().all(|name| name != excluded),
                "排除工具泄露到 tools/list: {excluded}; 名单={names:?}"
            );
        }
        for browser_tool in BROWSER_TOOL_NAMES {
            assert!(
                names.iter().all(|name| name != browser_tool),
                "浏览器工具必须排除: {browser_tool}; 名单={names:?}"
            );
        }

        handle.abort();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn open_mcp_tools_call_should_execute_real_tools_and_report_errors() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = open_mcp_test_fixture(true, "web_call_pass");
        let temp_root = std::env::temp_dir().join(format!(
            "eca-openmcp-test-{}",
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&temp_root).expect("创建临时目录");
        let marker = "openmcp-read-ok-测试";
        let read_path = temp_root.join("read_ok.txt");
        std::fs::write(&read_path, marker).expect("写测试文件");
        let missing_path = temp_root.join("missing.txt");

        let (port, handle) = spawn_open_mcp_test_server(state, "test-token-123").await;
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(open_mcp_init_body()),
            &[("accept", "application/json")],
        )
        .await;
        let session = open_mcp_session_id_of(&response);

        let call_tool = |name: &str, arguments: serde_json::Value| {
            let body = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments },
            });
            (body, session.clone())
        };

        let (body, session_id) = call_tool(
            "read",
            serde_json::json!({ "path": read_path.to_string_lossy() }),
        );
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert!(
            body["result"]["isError"] != serde_json::json!(true),
            "read 正常路径不应 isError: {body}"
        );
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains(marker), "read 必须读到临时文件内容: {text}");

        let (body, session_id) = call_tool(
            "exec",
            serde_json::json!({
                "command": "echo openmcp-echo-ok",
                "description": "回显 openmcp 测试文本",
            }),
        );
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert!(
            body["result"]["isError"] != serde_json::json!(true),
            "exec 正常路径不应 isError: {body}"
        );
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("openmcp-echo-ok"), "exec 必须回显输出: {text}");

        let (body, session_id) = call_tool(
            "read",
            serde_json::json!({ "path": missing_path.to_string_lossy() }),
        );
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("文件不存在"), "错误文案必须沿用内置 read 文案: {text}");

        let (body, session_id) = call_tool("code_execution", serde_json::json!({}));
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("工具不存在: code_execution"), "{text}");

        // 离线错误路径：参数缺失/非法在发网络请求前就返回错误，不触碰真实网络。
        let (body, session_id) = call_tool("fetch", serde_json::json!({}));
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(!text.is_empty(), "fetch 参数错误必须回非空文案");

        let (body, session_id) = call_tool("websearch", serde_json::json!({ "query": "" }));
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("搜索关键词为空"), "{text}");

        let (body, session_id) = call_tool("no_such_tool", serde_json::json!({}));
        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(body),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session_id),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("工具不存在: no_such_tool"), "{text}");

        let response = open_mcp_send(
            port,
            reqwest::Method::POST,
            "/mcp/web_call_pass",
            Some(serde_json::json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": { "arguments": {} },
            })),
            &[
                ("accept", "application/json"),
                ("mcp-session-id", &session),
            ],
        )
        .await;
        let body = open_mcp_json_body(response).await;
        assert_eq!(body["error"]["code"], serde_json::json!(-32602));
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("tools/call 缺少工具名")),
            "{body}"
        );

        handle.abort();
        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
