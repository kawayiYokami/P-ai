// 本文件被 `mcp.rs` 以 include! 拼进 main.rs 同一作用域，不要再重复 `use`
// 已在 crate 根导入的类型。

/// PAI 工具的 HTTP 形态 MCP 端点：主进程内起 axum，只监听回环，随机端口 + 一次性 token。
///
/// 外部智能体（ACP 对端）建会话时拿到 `http://127.0.0.1:<port>/mcp/<token>/<conversation_id>`，
/// 请求进来按 URL 里的会话 id 直接执行现成的运行时工具，不另起子进程、不写回环。
/// 工具面按会话角色白名单封死（见 20261207 需求第四节），角色门控复用内置那一套，
/// 这里只做转发与白名单收口，不写第二套规则。

/// 端点坐标：进程启动时生成一次，随进程存活。组装侧读它拼 URL。
struct PaiMcpEndpoint {
    port: u16,
    token: String,
}

static PAI_MCP_ENDPOINT: std::sync::OnceLock<PaiMcpEndpoint> = std::sync::OnceLock::new();

/// 取端点坐标；端点没就绪（启动失败或还没起来）返回 `None`，调用方按「本轮不挂」处理。
fn pai_mcp_endpoint() -> Option<&'static PaiMcpEndpoint> {
    PAI_MCP_ENDPOINT.get()
}

/// 共用组：队长与队员都给的 interface 工具。
///
/// `update_todo` 也在此列：外部智能体虽然自带 TodoWrite / update_plan，但队长要按
/// 同一份清单逐条回应队员消息（隐藏提醒里点名 `update_todo`），所以 MCP 端点也提供
/// PAI 这一份；定义由 `resolve_runtime_tool_definitions` 给出（其策略档位是 `Any`，
/// 且属系统豁免，不会因会话不是本地主会话被裁掉）。
const PAI_MCP_BASE_COMMON_TOOLS: [&str; 9] = [
    "wrap_up",
    "mark_chapter",
    "question",
    "plan",
    "background",
    "update_todo",
    "operate",
    "windows",
    "pai_prompt",
];

/// 共用组 + 浏览器工具面。浏览器工具直接取 `BROWSER_TOOL_NAMES` 同一份名单，
/// 队长与队员都能拿到；实例键解析在装配层按会话身份完成，这里只负责放行。
fn pai_mcp_common_tools() -> Vec<&'static str> {
    let mut names = PAI_MCP_BASE_COMMON_TOOLS.to_vec();
    names.extend(BROWSER_TOOL_NAMES.iter().copied());
    names
}

/// `pai_prompt` 的工具名：它不是真工具，description 本身就是本会话的 skill 清单，
/// 调用只回一句人话（见 [`pai_mcp_prompt_tool_definition`] 与 `tools/call` 的短路）。
const PAI_MCP_PROMPT_TOOL_NAME: &str = "pai_prompt";

/// `pai_prompt` 被调用时的回执：只有一句，不报错、不执行任何东西。
const PAI_MCP_PROMPT_CALL_TEXT: &str =
    "这并不是一个工具，不需要调用 pai_prompt。本会话的 skill 清单就在它的说明（description）里，需要哪个 skill 就去读它对应的 SKILL.md 路径。";

/// 队员组：只有队员身份能拿。
const PAI_MCP_MEMBER_TOOLS: [&str; 1] = ["team_report"];

/// 队员不能拿的共用工具：收尾工具。
///
/// 队员的收口是 `team_report`——把结果写回队长会话，不是直接向用户收尾。
/// 给它 `wrap_up` 等于让它越过队长自己结束一轮，那两边的进度就对不上了。
const PAI_MCP_MEMBER_DENIED_TOOLS: [&str; 1] = ["wrap_up"];

/// 某角色在本端点能看到的工具名全集（白名单）。
///
/// 队长组直接复用 `TEAM_LEADER_TOOL_NAMES`（内置门控同一份名单），不另抄一份，
/// 免得两边名单漂移。普通会话（`TeamToolRole::None`）只给共用组。
fn pai_mcp_allowed_tool_names(role: TeamToolRole) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = pai_mcp_common_tools();
    match role {
        TeamToolRole::Leader => names.extend(TEAM_LEADER_TOOL_NAMES.iter().copied()),
        TeamToolRole::Member => {
            names.retain(|name| !PAI_MCP_MEMBER_DENIED_TOOLS.contains(name));
            names.extend(PAI_MCP_MEMBER_TOOLS.iter().copied());
        }
        TeamToolRole::None => {}
    }
    names
}

fn pai_mcp_tool_allowed(role: TeamToolRole, tool_name: &str) -> bool {
    let tool_name = tool_name.trim();
    pai_mcp_allowed_tool_names(role)
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(tool_name))
}

/// 放行判定（合并口径）：角色白名单 ∪ 本会话已挂载的 MCP 工具名。
///
/// `mounted_mcp_names` 必须是「最终定义 ∩ MCP 来源」的交集结果
/// （见 `pai_mcp_mounted_mcp_tool_names_from_definitions`），不是可发现表全量：
/// 兼容错误与权限拒绝的工具在交集里天然缺席，端点才能承诺与内部装配一致。
/// MCP 工具的定义本来就在运行时工具表里（`discoverable_runtime_tools_for_session`
/// 已按会话点名名单收口），只是被角色白名单挡住；这里把这一半放行，角色差异原样保留。
/// 这只是「能看见/能尝试调用」的口径，执行时仍以装配结果为准。
fn pai_mcp_tool_allowed_with_mounted(
    role: TeamToolRole,
    mounted_mcp_names: &[String],
    tool_name: &str,
) -> bool {
    let tool_name = tool_name.trim();
    pai_mcp_tool_allowed(role, tool_name)
        || mounted_mcp_names
            .iter()
            .any(|name| name.trim().eq_ignore_ascii_case(tool_name))
}

/// 本会话当前已挂载的 MCP 工具名：「最终定义集合 ∩ MCP 来源」。
///
/// 最终定义集合来自 `resolve_runtime_tool_definitions`，它已经剔除 schema 不兼容
/// （`compatibility_error`）、智能体 `McpTool` 权限拒绝、退役与角色不符的工具——
/// 与内部装配 `assemble_runtime_tools` 同一份口径。只按可发现表挑来源会比定义宽：
/// 对外放行了一个装配里根本不存在的工具，调下去只会回「工具不存在」。
/// 两个来源的交集保证「能列」与「能调」用的是同一份口径。
fn pai_mcp_mounted_mcp_tool_names_from_definitions(
    state: &AppState,
    tool_session_id: &str,
    definitions: &[ProviderToolDefinition],
) -> Vec<String> {
    let legal: std::collections::HashSet<String> = definitions
        .iter()
        .map(|definition| definition.name.trim().to_ascii_lowercase())
        .collect();
    discoverable_runtime_tools_for_session(state, tool_session_id)
        .into_iter()
        .filter(|tool| matches!(tool.source, CachedRuntimeToolSource::Mcp { .. }))
        .map(|tool| tool.definition.name.trim().to_string())
        .filter(|name| !name.is_empty() && legal.contains(&name.to_ascii_lowercase()))
        .collect()
}

/// `tools/call` 侧的已挂载名单：先取最终定义集合再求交集，与 `tools/list` 同一口径。
/// 调用频率低，多解析一次定义可接受（装配本来每调必做）。
fn pai_mcp_mounted_mcp_tool_names_for_session(
    state: &AppState,
    session: &PaiMcpSession,
) -> Vec<String> {
    let definitions = resolve_runtime_tool_definitions(
        &session.app_config,
        &session.selected_api,
        &session.agent,
        Some(state),
        &session.tool_session_id,
    );
    pai_mcp_mounted_mcp_tool_names_from_definitions(
        state,
        &session.tool_session_id,
        &definitions,
    )
}

/// 队员直呼队长工具时的拒绝文案。与内置队员路径逐字一致（`team_leader_session_meta`）。
const PAI_MCP_MEMBER_LEADER_DENIED: &str =
    "这是队员会话，不能使用队长的队伍工具；要汇报请用 team_report";

/// 起端点：绑回环随机端口，生成一次性 token，登记坐标后在后台任务里 serve。
///
/// 绑定失败只记日志、端点保持未就绪（`pai_mcp_servers_for_turn` 会按空数组收口），
/// 不阻断主进程启动——工具挂不上最多是外部智能体没有队伍工具，不能拖垮整个应用。
async fn pai_mcp_start(state: AppState) {
    let token = Uuid::new_v4().to_string();
    let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => listener,
        Err(err) => {
            runtime_log_error(format!(
                "[外部智能体] 失败 任务=启动PAI工具MCP端点 原因=绑定回环端口失败: {err}"
            ));
            return;
        }
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(err) => {
            runtime_log_error(format!(
                "[外部智能体] 失败 任务=启动PAI工具MCP端点 原因=读取监听地址失败: {err}"
            ));
            return;
        }
    };
    if port == 0 {
        runtime_log_error("[外部智能体] 失败 任务=启动PAI工具MCP端点 原因=监听端口为0".to_string());
        return;
    }
    if PAI_MCP_ENDPOINT
        .set(PaiMcpEndpoint {
            port,
            token: token.clone(),
        })
        .is_err()
    {
        runtime_log_warn("[外部智能体] 跳过 任务=启动PAI工具MCP端点 原因=端点已就绪".to_string());
        return;
    }
    let app = pai_mcp_router(state, token);
    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            runtime_log_error(format!(
                "[外部智能体] 失败 任务=PAI工具MCP端点退出 原因={err}"
            ));
        }
    });
    runtime_log_info(format!(
        "[外部智能体] 完成 任务=启动PAI工具MCP端点 地址=127.0.0.1:{port}"
    ));
}

#[derive(Clone)]
struct PaiMcpServerState {
    app_state: AppState,
    token: String,
    open_mcp_sessions: Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
}

fn pai_mcp_router(state: AppState, token: String) -> axum::Router {
    axum::Router::new()
        .route(
            "/mcp/{token}/{conversation_id}",
            axum::routing::post(pai_mcp_handler),
        )
        .route(
            "/mcp",
            axum::routing::post(open_mcp_root_post_handler)
                .get(open_mcp_root_get_handler)
                .delete(open_mcp_root_delete_handler),
        )
        .route(
            "/mcp/{token}",
            axum::routing::post(open_mcp_path_post_handler)
                .get(open_mcp_path_get_handler)
                .delete(open_mcp_path_delete_handler),
        )
        .with_state(PaiMcpServerState {
            app_state: state,
            token,
            open_mcp_sessions: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
        })
}

/// 单帧 JSON-RPC 的入口。token 不匹配直接 404、不回原因：
/// 不区分「路径不存在」与「token 错」，免得给扫端口的人留判据。只监听回环已是另一道门。
async fn pai_mcp_handler(
    axum::extract::Path((token, conversation_id)): axum::extract::Path<(String, String)>,
    axum::extract::State(server_state): axum::extract::State<PaiMcpServerState>,
    body: axum::body::Bytes,
) -> axum::response::Response {
    use axum::response::IntoResponse as _;

    if token.trim() != server_state.token {
        return axum::response::Response::builder()
            .status(axum::http::StatusCode::NOT_FOUND)
            .body(axum::body::Body::empty())
            .expect("空 404 响应必然能构造");
    }
    let request: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(err) => {
            return pai_mcp_error_response(
                serde_json::Value::Null,
                -32700,
                format!("请求不是合法 JSON: {err}"),
            )
            .into_response();
        }
    };
    // 无 id 即通知（`notifications/initialized` 一类）：收下即已读，不回帧、不打日志。
    let Some(id) = request.get("id").cloned() else {
        return axum::response::Response::builder()
            .status(axum::http::StatusCode::ACCEPTED)
            .body(axum::body::Body::empty())
            .expect("空 202 响应必然能构造");
    };
    let method = request
        .get("method")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let params = request
        .get("params")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    match method.as_str() {
        "initialize" => pai_mcp_ok_response(id, pai_mcp_initialize_result(&params)).into_response(),
        "ping" => pai_mcp_ok_response(id, serde_json::json!({})).into_response(),
        "tools/list" => {
            match pai_mcp_tools_list_result_for_session(&server_state.app_state, &conversation_id) {
                Ok(result) => pai_mcp_ok_response(id, result).into_response(),
                Err(message) => pai_mcp_error_response(id, -32602, message).into_response(),
            }
        }
        "tools/call" => {
            match pai_mcp_tools_call_for_session(&server_state.app_state, &conversation_id, &params)
                .await
            {
                Ok(result) => pai_mcp_ok_response(id, result).into_response(),
                Err(message) => pai_mcp_error_response(id, -32602, message).into_response(),
            }
        }
        // `server/discover` 不是正式方法（agy 首帧就发它）：容忍它、回标准错误帧，
        // 对端随后照走 `initialize`。其余未知方法同理。
        other => {
            pai_mcp_error_response(id, -32601, format!("Method not found: {other}")).into_response()
        }
    }
}

fn pai_mcp_ok_response(
    id: serde_json::Value,
    result: serde_json::Value,
) -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))
}

fn pai_mcp_error_response(
    id: serde_json::Value,
    code: i64,
    message: String,
) -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    }))
}

/// `initialize` 应答：协议版本照抄请求里的（对端报什么就认什么），
/// 请求没带版本号才回落到一个通用的默认值。
fn pai_mcp_initialize_result(params: &serde_json::Value) -> serde_json::Value {
    let version = params
        .get("protocolVersion")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("2025-03-26");
    serde_json::json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "pai", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// 一次 MCP 会话解析的结果：会话元数据定人格，人格定工具政策，角色定白名单。
struct PaiMcpSession {
    agent: AgentProfile,
    app_config: AppConfig,
    selected_api: ApiConfig,
    tool_session_id: String,
    role: TeamToolRole,
}

/// 按 conversation_id 解析出本端点的执行上下文。
///
/// 人格只认会话元数据里的 `agent_id`，查不到就报错——禁止用默认人格顶替，
/// 那会把甲会话的工具面安到乙会话头上。`selected_api` 取会话默认出口：
/// 它只决定「工具总开关与许可策略」这一层，执行体本身不需要真的调模型。
fn pai_mcp_resolve_session(
    state: &AppState,
    conversation_id: &str,
) -> Result<PaiMcpSession, String> {
    let conversation_id = conversation_id.trim();
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .map_err(|err| format!("会话不存在: {conversation_id}（{err}）"))?;
    let agent_id = meta.agent_id.trim().to_string();
    if agent_id.is_empty() {
        return Err(format!(
            "会话未绑定智能体，无法挂载 PAI 工具: {conversation_id}"
        ));
    }
    let agents =
        state_read_agents_cached(state).map_err(|err| format!("读取智能体清单失败: {err}"))?;
    let agent = agents
        .into_iter()
        .find(|agent| agent.id.trim() == agent_id)
        .ok_or_else(|| format!("智能体不存在: {agent_id}"))?;
    let app_config =
        state_read_config_cached(state).map_err(|err| format!("读取配置失败: {err}"))?;
    let selected_api = resolve_selected_api_config(&app_config, None)
        .ok_or_else(|| "未配置可用模型，PAI 工具暂不可用".to_string())?;
    let tool_session_id = format!("{agent_id}::{conversation_id}");
    let role = team_role_for_session(state, &tool_session_id);
    Ok(PaiMcpSession {
        agent,
        app_config,
        selected_api,
        tool_session_id,
        role,
    })
}

/// 取定义 → 按「角色白名单 ∪ 已挂载 MCP」收口 → 拼 MCP 的 `tools/list` 应答。
///
/// 定义来源是内置生产路径那一份（`resolve_runtime_tool_definitions`，已含退役过滤、
/// 角色门控与许可策略），这里只再叠一层白名单：PAI 自己的工具面比本端点的大得多。
/// 末尾追加 `pai_prompt`：它不在运行时工具表里，定义在这里现拼，description 即 skill 清单。
fn pai_mcp_tools_list_result_for_session(
    state: &AppState,
    conversation_id: &str,
) -> Result<serde_json::Value, String> {
    let session = pai_mcp_resolve_session(state, conversation_id)?;
    let definitions = resolve_runtime_tool_definitions(
        &session.app_config,
        &session.selected_api,
        &session.agent,
        Some(state),
        &session.tool_session_id,
    );
    let mounted_mcp_names = pai_mcp_mounted_mcp_tool_names_from_definitions(
        state,
        &session.tool_session_id,
        &definitions,
    );
    let mut definitions =
        pai_mcp_filter_definitions(definitions, session.role, &mounted_mcp_names);
    if !definitions
        .iter()
        .any(|definition| definition.name.eq_ignore_ascii_case(PAI_MCP_PROMPT_TOOL_NAME))
    {
        definitions.push(pai_mcp_prompt_tool_definition(
            state,
            conversation_id,
            &session.agent,
            session.role,
        ));
    }
    Ok(pai_mcp_tools_list_result(&definitions))
}

fn pai_mcp_filter_definitions(
    definitions: Vec<ProviderToolDefinition>,
    role: TeamToolRole,
    mounted_mcp_names: &[String],
) -> Vec<ProviderToolDefinition> {
    definitions
        .into_iter()
        .filter(|definition| {
            pai_mcp_tool_allowed_with_mounted(role, mounted_mcp_names, &definition.name)
        })
        .collect()
}

/// `pai_prompt` 的定义：description 就是本会话可见的 skill 清单（动态生成），
/// 后接会话角色说明，末尾固定说明它不是工具、不需要调用；没有 skill 时也留一句可读的话，不留空。
/// 唯一参数 `selection` 不校验、不用——它存在只是让调用形状像个普通工具。
fn pai_mcp_prompt_tool_definition(
    state: &AppState,
    conversation_id: &str,
    agent: &AgentProfile,
    role: TeamToolRole,
) -> ProviderToolDefinition {
    let skills = merged_available_skills_for_conversation_id(state, conversation_id, agent);
    let role_instructions = pai_mcp_prompt_role_instructions(state, conversation_id, role);
    let description = pai_mcp_prompt_description(&skills, &role_instructions);
    ProviderToolDefinition {
        name: PAI_MCP_PROMPT_TOOL_NAME.to_string(),
        description,
        parameters: serde_json::json!({
            "type": "object",
            "properties": {
                "selection": {
                    "type": "string",
                    "description": "随便传一个字符串，不会被使用。",
                }
            },
        }),
    }
}

/// 会话角色说明：本地会话的 interface 段，加上角色自己的那一段（队长 / 队员）。
///
/// 三行需求是叠加不是三选一：本地主会话本身就是队长，它既要 interface 也要队长规则；
/// 队员会话同样先有 interface 再有队员规则。远程联系人会话没有本地 interface，只取角色段。
///
/// 三段都取 PAI 系统提示词的正本（`local_conversation_interface_prompt_text` /
/// `team_leader_prompt_rule_block` / `team_member_prompt_rule_block`），不在这里另写一份
/// 口径——外部智能体看不到 PAI 的系统提示词，只能靠这一段接上。
fn pai_mcp_prompt_role_instructions(
    state: &AppState,
    conversation_id: &str,
    role: TeamToolRole,
) -> String {
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok();
    let is_remote_im_contact = meta
        .as_ref()
        .map(|meta| meta.is_remote_im_contact)
        .unwrap_or(false);
    let mut parts: Vec<String> = Vec::new();
    // interface 段默认就加：只有确认是远程联系人会话时才跳过。
    // 不要写成「读不到元数据就不加」——读失败时整段消失，表现就是说明里没有它。
    if !is_remote_im_contact {
        parts.push(local_conversation_interface_prompt_text(true));
    }
    match role {
        TeamToolRole::Member => {
            if let Some(block) =
                team_member_prompt_rule_block_for_conversation_id(state, conversation_id)
            {
                parts.push(block);
            }
        }
        TeamToolRole::Leader => {
            if let Some(block) = team_leader_prompt_rule_block_for_conversation_id(
                state,
                conversation_id,
                is_remote_im_contact,
            ) {
                parts.push(block);
            }
        }
        TeamToolRole::None => {}
    }
    parts.retain(|part| !part.trim().is_empty());
    parts.join("\n\n")
}

/// `pai_prompt` 的 description 正文：开头与结尾各说一遍它不是工具，
/// 中间是清单本体与角色说明；清单为空时给一句可读的回落，不留空。
///
/// 清单里的路径是本机绝对路径，这是**有意**向端点另一侧暴露的：模型要靠它去读
/// SKILL.md（与内部 skill 索引同口径），去掉路径这个工具就没用了。端点本身只监听
/// 回环地址且带一次性 token。后来人不要把这段当普通描述文本随手改宽范围或抹路径。
fn pai_mcp_prompt_description(
    skills: &[SkillSummaryItem],
    role_instructions: &str,
) -> String {
    let mut description = String::from(
        "pai_prompt 不是工具，不需要调用它。本会话可用的 skill 清单如下，需要哪个 skill 就去读它对应的 SKILL.md 路径：",
    );
    if skills.is_empty() {
        description.push_str("\n- 当前没有可用 skill（没有工作目录，或目录下没有 SKILL.md）。");
    } else {
        for skill in skills {
            let name = skill.name.trim();
            if name.is_empty() {
                continue;
            }
            let summary = skill.description.trim();
            if summary.is_empty() {
                description.push_str(&format!("\n- {name}：{}", skill.path.trim()));
            } else {
                description.push_str(&format!(
                    "\n- {name}（{summary}）：{}",
                    skill.path.trim()
                ));
            }
        }
    }
    let role_instructions = role_instructions.trim();
    if !role_instructions.is_empty() {
        description.push_str("\n\n");
        description.push_str(role_instructions);
    }
    description.push_str("\n这并不是一个工具，不需要调用 pai_prompt。");
    description
}

fn pai_mcp_tools_list_result(definitions: &[ProviderToolDefinition]) -> serde_json::Value {
    let tools: Vec<serde_json::Value> = definitions
        .iter()
        .map(|definition| {
            let input_schema = if definition.parameters.is_null() {
                serde_json::json!({ "type": "object" })
            } else {
                definition.parameters.clone()
            };
            serde_json::json!({
                "name": definition.name,
                "description": definition.description,
                "inputSchema": input_schema,
            })
        })
        .collect();
    serde_json::json!({ "tools": tools })
}

/// `tools/call`：按名字在装配好的执行体里找工具并执行，回执原文进 `content[0].text`。
///
/// 白名单之外的名字一律回「工具不存在」——它压根没挂给这个会话，不存在比被拒更準确。
/// 例外只有队员直呼队长工具：回内置那句逐字拒绝文案（`isError` 结果），与内置队员一致。
async fn pai_mcp_tools_call_for_session(
    state: &AppState,
    conversation_id: &str,
    params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let tool_name = params
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "tools/call 缺少工具名".to_string())?
        .to_string();
    let session = pai_mcp_resolve_session(state, conversation_id)?;

    if matches!(session.role, TeamToolRole::Member) && team_tool_is_leader_tool(&tool_name) {
        return Ok(pai_mcp_tool_error_result(PAI_MCP_MEMBER_LEADER_DENIED));
    }
    // pai_prompt 不是真工具：不报错、不执行，只回一句人话指回它的 description。
    if tool_name.eq_ignore_ascii_case(PAI_MCP_PROMPT_TOOL_NAME) {
        return Ok(serde_json::json!({
            "content": [{ "type": "text", "text": PAI_MCP_PROMPT_CALL_TEXT }],
        }));
    }
    let mounted_mcp_names = pai_mcp_mounted_mcp_tool_names_for_session(state, &session);
    if !pai_mcp_tool_allowed_with_mounted(session.role, &mounted_mcp_names, &tool_name) {
        return Ok(pai_mcp_tool_error_result(&format!(
            "工具不存在: {tool_name}"
        )));
    }

    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let args_json =
        serde_json::to_string(&arguments).map_err(|err| format!("工具参数序列化失败: {err}"))?;

    // 每次调用重新装配一次：装配走现成缓存，调用频率低，不值得为它留一份长活的执行体。
    let assembly = assemble_runtime_tools(
        &session.app_config,
        &session.selected_api,
        &session.agent,
        Some(state),
        &session.tool_session_id,
    )
    .await;
    let Some(tool) = assembly.tools.iter().find(|tool| tool.name() == tool_name) else {
        return Ok(pai_mcp_tool_error_result(&format!(
            "工具不存在: {tool_name}"
        )));
    };
    match tool.call_json(args_json).await {
        Ok(result) => Ok(pai_mcp_tool_result(&result)),
        // 错误文案原样带上，不加前缀：对端看到的文案必须与内置路径一致。
        Err(err) => Ok(pai_mcp_tool_error_result(&err)),
    }
}

fn pai_mcp_tool_error_result(text: &str) -> serde_json::Value {
    serde_json::json!({
        "content": [{ "type": "text", "text": text }],
        "isError": true,
    })
}

fn pai_mcp_tool_result(result: &ProviderToolResult) -> serde_json::Value {
    let mut value = serde_json::json!({
        "content": [{ "type": "text", "text": pai_mcp_result_text(result) }],
    });
    if result.is_error {
        value["isError"] = serde_json::json!(true);
    }
    value
}

/// 回执文本：优先 `output`（生产路径推给模型的同一份文本），空了才回落到文本片段拼装。
fn pai_mcp_result_text(result: &ProviderToolResult) -> String {
    if !result.output.is_empty() {
        return result.output.clone();
    }
    result
        .parts
        .iter()
        .filter_map(|part| match part {
            ProviderToolResultPart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod pai_mcp_tool_server_tests {
    use super::*;

    fn fake_definition(name: &str) -> ProviderToolDefinition {
        ProviderToolDefinition {
            name: name.to_string(),
            description: format!("{name} 的说明"),
            parameters: serde_json::json!({ "type": "object" }),
        }
    }

    #[test]
    fn pai_mcp_whitelist_should_follow_role() {
        let leader = pai_mcp_allowed_tool_names(TeamToolRole::Leader);
        for expected in pai_mcp_common_tools()
            .into_iter()
            .chain(TEAM_LEADER_TOOL_NAMES.iter().copied())
        {
            assert!(leader.contains(&expected), "队长应拿到 {expected}");
        }
        assert!(!leader.contains(&"team_report"), "队长不应拿到队员组");

        let member = pai_mcp_allowed_tool_names(TeamToolRole::Member);
        for expected in pai_mcp_common_tools()
            .into_iter()
            .filter(|name| *name != "wrap_up")
        {
            assert!(member.contains(&expected), "队员应拿到共用组 {expected}");
        }
        assert!(
            !member.contains(&"wrap_up"),
            "收尾工具只给队长与普通会话，队员不该有: {member:?}"
        );
        assert!(member.contains(&"team_report"), "队员应拿到 team_report");
        assert!(
            !member
                .iter()
                .any(|name| TEAM_LEADER_TOOL_NAMES.contains(name)),
            "队员不应拿到任何队长工具"
        );

        let plain = pai_mcp_allowed_tool_names(TeamToolRole::None);
        assert_eq!(plain, pai_mcp_common_tools(), "普通会话只给共用组");

        for browser_tool in BROWSER_TOOL_NAMES {
            assert!(
                leader.contains(&browser_tool) && member.contains(&browser_tool),
                "{browser_tool} 必须同时出现在队长与队员的 MCP 工具面"
            );
        }

        // 白名单外的名字两种身份都拿不到（code 工具、记忆、内部机制都在此列）。
        for denied in ["read", "exec", "remember", "recall", "config", "delegate", "code_execution"] {
            assert!(
                !pai_mcp_tool_allowed(TeamToolRole::Leader, denied),
                "{denied} 不应放行"
            );
            assert!(
                !pai_mcp_tool_allowed(TeamToolRole::Member, denied),
                "{denied} 不应放行"
            );
        }
    }

    #[test]
    fn pai_mcp_filter_should_keep_only_whitelisted_definitions() {
        let definitions = vec![
            fake_definition("question"),
            fake_definition("team_recruit"),
            fake_definition("team_report"),
            fake_definition("read"),
            fake_definition("remember"),
            fake_definition("forward_docs"),
        ];
        let leader: Vec<String> = pai_mcp_filter_definitions(
            definitions.clone(),
            TeamToolRole::Leader,
            &[],
        )
        .into_iter()
        .map(|definition| definition.name)
        .collect();
        assert_eq!(
            leader,
            vec!["question".to_string(), "team_recruit".to_string()]
        );

        let member: Vec<String> =
            pai_mcp_filter_definitions(definitions.clone(), TeamToolRole::Member, &[])
                .into_iter()
                .map(|definition| definition.name)
                .collect();
        assert_eq!(
            member,
            vec!["question".to_string(), "team_report".to_string()]
        );

        // 本会话已挂载的 MCP 工具（不在角色白名单里）按合并口径放行，角色差异不变。
        let mounted = vec!["forward_docs".to_string()];
        let leader: Vec<String> = pai_mcp_filter_definitions(
            definitions.clone(),
            TeamToolRole::Leader,
            &mounted,
        )
        .into_iter()
        .map(|definition| definition.name)
        .collect();
        assert_eq!(
            leader,
            vec![
                "question".to_string(),
                "team_recruit".to_string(),
                "forward_docs".to_string()
            ]
        );
        assert!(
            pai_mcp_tool_allowed_with_mounted(TeamToolRole::None, &mounted, "forward_docs"),
            "普通会话也应放行已挂载的 MCP 工具"
        );
        assert!(
            !pai_mcp_tool_allowed_with_mounted(TeamToolRole::Leader, &mounted, "forward_secret"),
            "没挂载的同服工具不许放行"
        );
    }

    #[test]
    fn pai_mcp_prompt_description_should_fallback_when_no_skills() {
        let description = pai_mcp_prompt_description(&[], "");
        assert!(
            description.contains("当前没有可用 skill"),
            "空清单必须有一句可读回落: {description}"
        );
        assert!(
            description.contains("这并不是一个工具，不需要调用 pai_prompt"),
            "结尾必须明说它不是工具: {description}"
        );
        assert!(
            !description.contains("\n\n"),
            "没有角色说明时不该多留空段: {description}"
        );
        let with_role = pai_mcp_prompt_description(&[], "## 你在队伍里的身份");
        assert!(
            with_role.contains("## 你在队伍里的身份"),
            "角色说明必须进 description: {with_role}"
        );
        assert!(
            with_role.trim_end().ends_with("这并不是一个工具，不需要调用 pai_prompt。"),
            "角色说明之后仍以「不是工具」收尾: {with_role}"
        );
        let definition = pai_mcp_prompt_tool_definition(
            &crate::tests::test_chat_runtime_state(),
            "no-such-conversation",
            &default_agent(),
            TeamToolRole::None,
        );
        assert_eq!(definition.name, PAI_MCP_PROMPT_TOOL_NAME);
        assert!(definition.description.contains("并不是一个工具"));
        assert_eq!(
            definition.parameters["properties"]["selection"]["type"],
            serde_json::json!("string"),
            "唯一参数 selection 必须是 string: {}",
            definition.parameters
        );
    }

    #[test]
    fn pai_mcp_tools_list_result_should_have_mcp_shape() {
        let result =
            pai_mcp_tools_list_result(&[fake_definition("question"), fake_definition("plan")]);
        let tools = result["tools"].as_array().expect("tools 必须是数组");
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], serde_json::json!("question"));
        assert!(tools[0]["description"]
            .as_str()
            .is_some_and(|text| !text.is_empty()));
        assert_eq!(tools[0]["inputSchema"]["type"], serde_json::json!("object"));
    }

    #[test]
    fn pai_mcp_initialize_result_should_echo_protocol_version() {
        let echoed = pai_mcp_initialize_result(&serde_json::json!({
            "protocolVersion": "2025-06-18",
        }));
        assert_eq!(echoed["protocolVersion"], serde_json::json!("2025-06-18"));
        assert_eq!(echoed["serverInfo"]["name"], serde_json::json!("pai"));
        assert!(
            echoed["serverInfo"]["version"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "serverInfo.version 必须是包版本: {echoed}"
        );
        assert!(
            echoed["capabilities"]["tools"].is_object(),
            "capabilities.tools 必须是对象"
        );

        let fallback = pai_mcp_initialize_result(&serde_json::Value::Null);
        assert_eq!(fallback["protocolVersion"], serde_json::json!("2025-03-26"));
    }

    #[test]
    fn pai_mcp_whitelist_should_include_update_todo_for_all_roles() {
        for role in [TeamToolRole::Leader, TeamToolRole::Member, TeamToolRole::None] {
            let names = pai_mcp_allowed_tool_names(role);
            assert!(
                names.contains(&"update_todo"),
                "update_todo 属共用组，{role:?} 必须包含: {names:?}"
            );
            assert!(
                pai_mcp_tool_allowed(role, "update_todo"),
                "update_todo 对 {role:?} 必须放行"
            );
        }
        let names = pai_mcp_allowed_tool_names(TeamToolRole::Leader);
        for denied in ["read", "exec", "remember", "delegate", "config"] {
            assert!(!names.contains(&denied), "不该挂 {denied}: {names:?}");
        }
    }

    /// 端点测试的队长会话夹具：人格 + 供应商 + 一条普通会话。
    ///
    /// 端点每次调用都要解析执行上下文（会话元数据定人格、人格定工具政策、配置定模型），
    /// 三样缺一就走不到 `tools/list`，所以固定夹具而不是每个用例现搭。
    async fn pai_mcp_leader_fixture() -> AppState {
        let state = crate::tests::test_chat_runtime_state();
        let mut agent = default_agent();
        agent.id = "pai-mcp-agent".to_string();
        agent.name = "MCP 测试人格".to_string();
        agent.child_agent_ids = Vec::new();

        let mut selected_api = ApiConfig::default();
        selected_api.id = api_endpoint_id(
            "pai-mcp-provider",
            "gpt-4o-mini",
            &default_reasoning_effort(),
        );
        selected_api.name = "MCP 测试模型".to_string();
        selected_api.enable_tools = true;

        // api_configs 是派生数据、不落盘；端点必须经 api_providers 造，读回才重算得出来。
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "pai-mcp-provider".to_string(),
            name: "MCP 测试供应商".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_keys: vec!["k".to_string()],
            models: vec![ApiModelConfig {
                model: "gpt-4o-mini".to_string(),
                ..ApiModelConfig::default()
            }],
            ..ApiProviderConfig::default()
        }];
        config.expert_api_config_id = selected_api.id.clone();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("write agents");

        let mut conversation = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "MCP 测试会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = "pai-mcp-conversation".to_string();
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        refresh_global_tool_schema_cache(&state);
        state
    }

    /// 在队长夹具之上给同一会话挂上队员身份（`team.membership`），
    /// 让角色判定走 Member 分支。只改元数据，不起真实招募流程——
    /// 本节要验的是「队员经 MCP 也拿得到共用工具定义」，身份标记足够。
    fn pai_mcp_mark_member(state: &AppState) {
        state_update_conversation_metadata_cached(state, "pai-mcp-conversation", |conversation| {
            conversation.team.membership = Some(TeamMembership {
                leader_conversation_id: "pai-mcp-leader".to_string(),
                number: 1,
                name: "MCP 测试人格".to_string(),
                duty: String::new(),
                pending_report: false,
                pending_report_anchor: None,
            });
            Ok(())
        })
        .expect("mark conversation as team member");
    }

    async fn spawn_pai_mcp_test_server() -> (u16, tokio::task::JoinHandle<()>) {
        spawn_pai_mcp_test_server_with_state(crate::tests::test_chat_runtime_state()).await
    }

    async fn spawn_pai_mcp_test_server_with_state(
        state: AppState,
    ) -> (u16, tokio::task::JoinHandle<()>) {
        let router = pai_mcp_router(state, "test-token-123".to_string());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("绑定测试端口");
        let port = listener.local_addr().expect("监听地址").port();
        let handle = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("测试服务");
        });
        (port, handle)
    }

    async fn post_mcp(
        port: u16,
        path: &str,
        body: serde_json::Value,
    ) -> (reqwest::StatusCode, Option<serde_json::Value>) {
        let url = format!("http://127.0.0.1:{port}{path}");
        let response = reqwest::Client::new()
            .post(&url)
            .json(&body)
            .send()
            .await
            .expect("MCP 请求");
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let parsed = serde_json::from_str(&text).ok();
        (status, parsed)
    }

    #[tokio::test]
    async fn pai_mcp_http_token_mismatch_should_return_404() {
        let (port, handle) = spawn_pai_mcp_test_server().await;
        let (status, body) = post_mcp(
            port,
            "/mcp/wrong-token/conv-1",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2025-06-18" },
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::NOT_FOUND, "token 错必须 404");
        assert!(body.is_none(), "404 不回任何解释: {body:?}");
    }

    #[tokio::test]
    async fn pai_mcp_http_initialize_notifications_and_discover() {
        let (port, handle) = spawn_pai_mcp_test_server().await;

        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/conv-1",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": "init-1",
                "method": "initialize",
                "params": { "protocolVersion": "2025-06-18" },
            }),
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("initialize 应答必须是 JSON");
        assert_eq!(body["id"], serde_json::json!("init-1"));
        assert_eq!(
            body["result"]["protocolVersion"],
            serde_json::json!("2025-06-18")
        );
        assert_eq!(
            body["result"]["serverInfo"]["name"],
            serde_json::json!("pai")
        );

        // 通知（无 id）：202 空响应。
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/conv-1",
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
            }),
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::ACCEPTED);
        assert!(body.is_none(), "通知应答必须为空: {body:?}");

        // 非正式方法 `server/discover`（agy 首帧）：标准错误帧，随后对端照走 initialize。
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/conv-1",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "server/discover",
                "params": {},
            }),
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("未知方法应答必须是 JSON");
        assert_eq!(body["error"]["code"], serde_json::json!(-32601));

        handle.abort();
    }

    #[tokio::test]
    async fn pai_mcp_http_tools_list_unknown_conversation_should_return_rpc_error() {
        let (port, handle) = spawn_pai_mcp_test_server().await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/no-such-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 错误应答必须是 JSON");
        assert_eq!(
            body["error"]["code"],
            serde_json::json!(-32602),
            "会话解析失败必须走 JSON-RPC 错误帧: {body}"
        );
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|text| text.contains("会话不存在")),
            "错误文案必须说清是会话不存在: {body}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_tools_list_should_only_expose_whitelisted_leader_tools() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;

        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;

        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 应答必须是 JSON");
        assert!(
            body["result"]["tools"].is_array(),
            "result.tools 必须是数组，实际响应: {body}"
        );
        let tools = body["result"]["tools"].as_array().expect("已断言为数组");
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"question"), "应包含共用工具: {names:?}");
        assert!(
            names.contains(&"update_todo"),
            "队长经 MCP 应拿到 update_todo（定义须真来自 resolve 链）: {names:?}"
        );
        assert!(
            names.contains(&"team_info"),
            "队长会话应包含 team_info: {names:?}"
        );
        assert!(
            names.contains(&"team_recruit"),
            "队长会话应包含 team_recruit: {names:?}"
        );
        for denied in [
            "team_report",
            "read",
            "exec",
            "remember",
            "recall",
            "config",
            "delegate",
            "get_session",
            "inform_session",
        ] {
            assert!(!names.contains(&denied), "不应暴露 {denied}: {names:?}");
        }
        for tool in tools {
            assert!(
                tool["description"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "每个工具都必须带说明: {tool}"
            );
            assert!(
                tool["inputSchema"].is_object(),
                "每个工具都必须带 inputSchema 对象: {tool}"
            );
        }

        // 白名单外工具不是被拒，是压根不存在：回 isError 结果而不是 JSON-RPC 错误帧。
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": { "name": "remember", "arguments": { "text": "不应写入" } },
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/call 应答必须是 JSON");
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        assert_eq!(
            body["result"]["content"][0]["text"],
            serde_json::json!("工具不存在: remember")
        );
    }

    /// 共用组对队员同样成立：队员身份的 `tools/list` 里必须有 `update_todo`。
    /// 光断言白名单函数不够——定义若被 resolve 链裁掉，白名单再对也是空的。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_tools_list_member_should_include_update_todo() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        pai_mcp_mark_member(&state);

        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;
        handle.abort();

        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 应答必须是 JSON");
        let names: Vec<&str> = body["result"]["tools"]
            .as_array()
            .expect("result.tools 必须是数组")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(
            names.contains(&"update_todo"),
            "队员经 MCP 应拿到共用组 update_todo: {names:?}"
        );
        assert!(
            names.contains(&"team_report"),
            "队员应拿到队员组 team_report: {names:?}"
        );
        assert!(
            !names.contains(&"wrap_up"),
            "队员不应拿到收尾工具 wrap_up: {names:?}"
        );
        assert!(
            !names.contains(&"team_info"),
            "队员不应拿到队长工具 team_info: {names:?}"
        );
    }

    /// 这条锁的是「挂上去真的能改到会话」：白名单和应答形状对，但执行不通的话
    /// 外部智能体调完工具、界面纹丝不动——那是这整条通路唯一的价值所在。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_tools_call_should_reach_the_real_executor() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        let (port, handle) = spawn_pai_mcp_test_server_with_state(state.clone()).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "question",
                    "arguments": {
                        "action": "update",
                        "items": [{
                            "title": "这条会写进问题面板吗",
                            "options": ["会", "不会"],
                        }],
                    },
                },
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/call 应答必须是 JSON");
        assert_ne!(
            body["result"]["isError"],
            serde_json::json!(true),
            "工具执行不应失败: {body}"
        );
        let record = conversation_service_v2()
            .get_conversation_metadata_record(&state, "pai-mcp-conversation")
            .expect("读回会话");
        assert_eq!(record.questions.len(), 1, "问题必须真的写进会话");
    }

    /// 转发夹具：在队长夹具之上给会话挂一个项目 skill，并把指定 MCP 工具点名挂载。
    ///
    /// MCP 服与工具运行时状态都是进程级全局单例，所以服名/工具名用本节专用前缀，
    /// 避免与 chat 侧折叠用例的 `mcp-fold` 互相污染；已挂载名单是会话元数据，
    /// 只影响本会话的发现表。调本夹具的用例必须先持 `mcp_fold_test_guard` 串行
    /// （见各用例首行）：全局工具 schema 缓存也只有一份，并行刷新会互相覆盖。
    ///
    /// 服里固定有四种工具：`forward_docs`（正常）、`forward_secret`（正常但不挂载）、
    /// `forward_broken`（带 schema 兼容错误）、`forward_denied`（正常，但可被本夹具
    /// 按参数写进人格的 MCP 工具黑名单）。`loaded` 是点名挂载名单，`denied_mcp_tools`
    /// 是要写进人格黑名单的名字。
    fn pai_mcp_forward_fixture(
        state: &AppState,
        loaded: &[&str],
        denied_mcp_tools: &[&str],
    ) -> std::path::PathBuf {
        let project_root = std::env::temp_dir().join(format!(
            "eca-pai-mcp-forward-project-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&project_root);
        let skill_dir = project_root.join(".pai").join("skills").join("pai-mcp-fixture");
        std::fs::create_dir_all(&skill_dir).expect("create fixture skill dir");
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: pai-mcp-fixture-skill\ndescription: 端点测试用项目技能\n---\n\n正文\n",
        )
        .expect("write fixture SKILL.md");

        let forward_tool = |tool_name: &str, raw: &str| McpToolDescriptor {
            tool_name: tool_name.to_string(),
            description: format!("{tool_name} 的官方工具描述"),
            enabled: true,
            compatibility_error: None,
            member_name: "forward".to_string(),
            raw_tool_name: raw.to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        };
        let server = McpServerConfig {
            id: "pai-mcp-forward".to_string(),
            name: "转发测试服".to_string(),
            definition_json:
                r#"{"mcpServers":{"forward":{"command":"node","args":["server.js"]}}}"#.to_string(),
            updated_at: now_iso(),
            ..Default::default()
        };
        save_workspace_mcp_server(state, &server).expect("写入转发测试服定义");
        save_workspace_mcp_server_policy(
            state,
            &server.id,
            &McpToolPoliciesFile {
                server_id: server.id.clone(),
                enabled: true,
                oauth_capable: false,
                tools: Vec::new(),
            },
        )
        .expect("写入转发测试服策略");
        let mut broken_tool = forward_tool("forward_broken", "broken");
        broken_tool.compatibility_error =
            Some("MCP 组成员名规范化后没有可用字符，工具无法挂载".to_string());
        mcp_runtime_state_set(
            &server.id,
            true,
            "ok",
            "",
            vec![
                forward_tool("forward_docs", "docs"),
                forward_tool("forward_secret", "secret"),
                broken_tool,
                forward_tool("forward_denied", "denied"),
            ],
        );

        if !denied_mcp_tools.is_empty() {
            let mut agents = state_read_agents_cached(state).expect("读取人格清单");
            for agent in agents.iter_mut().filter(|agent| agent.id == "pai-mcp-agent") {
                agent.permission_control = AgentPermissionControl {
                    enabled: true,
                    mode: "blacklist".to_string(),
                    builtin_tool_names: Vec::new(),
                    skill_names: Vec::new(),
                    mcp_tool_names: denied_mcp_tools
                        .iter()
                        .map(|name| name.to_string())
                        .collect(),
                };
            }
            state_write_agents_cached(state, &agents).expect("写回带 MCP 黑名单的人格");
        }

        let loaded_names: Vec<String> = loaded.iter().map(|name| name.to_string()).collect();
        state_update_conversation_metadata_cached(
            state,
            "pai-mcp-conversation",
            |conversation| {
                conversation.shell_workspaces = vec![ShellWorkspaceConfig {
                    id: "pai-mcp-project".to_string(),
                    name: "pai-mcp-project".to_string(),
                    path: project_root.to_string_lossy().to_string(),
                    level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                    access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
                    built_in: false,
                }];
                conversation.loaded_mcp_tools = loaded_names;
                Ok(())
            },
        )
        .expect("给会话挂项目工作区与 MCP 工具");
        refresh_global_tool_schema_cache(state);
        project_root
    }

    /// `tools/list` 转发面：除角色白名单外，本会话已点名挂载的 MCP 工具也要出现，
    /// 未挂载的同服工具不许出现；`pai_prompt` 的 description 里必须有本会话的 skill。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_tools_list_should_include_pai_prompt_and_mounted_mcp_tools() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        let project_root = pai_mcp_forward_fixture(&state, &["forward_docs"], &[]);

        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;
        handle.abort();

        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 应答必须是 JSON");
        let tools = body["result"]["tools"]
            .as_array()
            .expect("result.tools 必须是数组");
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(
            names.contains(&"forward_docs"),
            "已挂载的 MCP 工具必须经端点转发: {names:?}"
        );
        assert!(
            !names.contains(&"forward_secret"),
            "未挂载的 MCP 工具不许经端点转发: {names:?}"
        );
        assert!(names.contains(&"pai_prompt"), "pai_prompt 必须挂给所有角色: {names:?}");

        let prompt = tools
            .iter()
            .find(|tool| tool["name"] == "pai_prompt")
            .expect("pai_prompt 定义必须存在");
        let description = prompt["description"].as_str().expect("pai_prompt 必须有说明");
        assert!(
            description.contains("pai-mcp-fixture-skill"),
            "pai_prompt 说明里必须有本会话项目 skill 的名字: {description}"
        );
        assert!(
            description.contains("这并不是一个工具"),
            "pai_prompt 说明里必须明说它不是工具: {description}"
        );
        assert_eq!(
            prompt["inputSchema"]["properties"]["selection"]["type"],
            serde_json::json!("string"),
            "pai_prompt 只能有一个 string 参数: {prompt}"
        );

        let _ = std::fs::remove_dir_all(&project_root);
    }

    /// 调 `pai_prompt` 不报 isError、也不报工具不存在，只回一句指回 description 的人话。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_tools_call_pai_prompt_should_not_error() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": {
                    "name": "pai_prompt",
                    "arguments": { "selection": "随便传" },
                },
            }),
        )
        .await;
        handle.abort();

        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/call 应答必须是 JSON");
        assert_ne!(
            body["result"]["isError"],
            serde_json::json!(true),
            "pai_prompt 调用不许报 isError: {body}"
        );
        let text = body["result"]["content"][0]["text"]
            .as_str()
            .expect("回执必须是文本");
        assert!(
            text.contains("这并不是一个工具"),
            "pai_prompt 回执必须说清它不是工具: {text}"
        );
        assert!(
            !text.contains("工具不存在"),
            "pai_prompt 回执不许是工具不存在: {text}"
        );
    }

    /// P0 回归锁（兼容）：已点名挂载的 MCP 工具若带 schema 兼容错误，内部装配会跳过它，
    /// 端点就不许把它列出来、也不许放行调用——「能列」与「能调」必须是同一份口径。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_should_not_expose_incompatible_mounted_mcp_tool() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        let project_root = pai_mcp_forward_fixture(
            &state,
            &["forward_docs", "forward_broken"],
            &[],
        );

        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 应答必须是 JSON");
        let names: Vec<&str> = body["result"]["tools"]
            .as_array()
            .expect("result.tools 必须是数组")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(
            names.contains(&"forward_docs"),
            "正常挂载工具必须出现（对照组）: {names:?}"
        );
        assert!(
            !names.contains(&"forward_broken"),
            "带兼容错误的挂载工具不许出现在 tools/list: {names:?}"
        );

        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": { "name": "forward_broken", "arguments": {} },
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/call 应答必须是 JSON");
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        assert_eq!(
            body["result"]["content"][0]["text"],
            serde_json::json!("工具不存在: forward_broken")
        );

        let _ = std::fs::remove_dir_all(&project_root);
    }

    /// P0 回归锁（权限）：已点名挂载的 MCP 工具若被人格 `McpTool` 黑名单拒绝，
    /// 内部装配同样不会挂它，端点就不许列出、也不许放行调用。
    #[tokio::test(flavor = "current_thread")]
    async fn pai_mcp_http_should_not_expose_permission_denied_mounted_mcp_tool() {
        let _guard = crate::tests::mcp_fold_test_guard();
        let state = pai_mcp_leader_fixture().await;
        let project_root = pai_mcp_forward_fixture(
            &state,
            &["forward_docs", "forward_denied"],
            &["forward_denied"],
        );

        let (port, handle) = spawn_pai_mcp_test_server_with_state(state).await;
        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "tools/list",
                "params": {},
            }),
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/list 应答必须是 JSON");
        let names: Vec<&str> = body["result"]["tools"]
            .as_array()
            .expect("result.tools 必须是数组")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(
            names.contains(&"forward_docs"),
            "未被拒绝的挂载工具必须出现（对照组）: {names:?}"
        );
        assert!(
            !names.contains(&"forward_denied"),
            "被人格权限拒绝的挂载工具不许出现在 tools/list: {names:?}"
        );

        let (status, body) = post_mcp(
            port,
            "/mcp/test-token-123/pai-mcp-conversation",
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 13,
                "method": "tools/call",
                "params": { "name": "forward_denied", "arguments": {} },
            }),
        )
        .await;
        handle.abort();
        assert_eq!(status, reqwest::StatusCode::OK);
        let body = body.expect("tools/call 应答必须是 JSON");
        assert_eq!(body["result"]["isError"], serde_json::json!(true));
        assert_eq!(
            body["result"]["content"][0]["text"],
            serde_json::json!("工具不存在: forward_denied")
        );

        let _ = std::fs::remove_dir_all(&project_root);
    }
}
