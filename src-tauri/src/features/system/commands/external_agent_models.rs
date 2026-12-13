// ==================== 外部智能体模型清单发现 ====================
//
// 给定 backend + program，问那个外部智能体「你支持哪些模型」。不写死清单：claude 与 codex
// 都有自己的发现入口，照它们的话回答。
//
// # 两条协议
//
// - claude：`--print --input-format stream-json --output-format stream-json` 起一个只
//   用于发现的会话，往 stdin 写一行 `control_request/list_models`，写完关 stdin。外部智能体把
//   EOF 当作会话结束，自己退出。
// - codex：`codex debug models`。该子命令 0.122.0 起**默认就输出 JSON**，没有
//   `--output json` 这个 flag（旧版本传它会在 0.131.0 上静默失败），所以只传两个词。
//
// # 为什么不进配置文件
//
// 发现只影响「能选什么」，用户选完存的是选中那一项。外部智能体升级后清单变了不需要迁移。
//
// # 失败口径
//
// 拿不到就 `supported: false`，不是错误：装了个没人问过模型的版本是正常状态。命令永远
// 返回 Ok，前端只判 `supported`。

/// 发现会话里标记我们这次请求的 id。应答按它挑行——claude 的 stdout 是与会话共享的
/// 流，别的行不算数。
const CLAUDE_DISCOVERY_REQUEST_ID: &str = "pai-list-models";

/// claude 发现会话的 argv。
const CLAUDE_DISCOVERY_ARGS: &[&str] = &[
    "--print",
    "--verbose",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--strict-mcp-config",
];

/// 一轮发现的上限。claude 是个真会话（要起 node），比 `--version` 宽松得多。
const CLAUDE_DISCOVERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// codex 的 `debug models` 只读本地快照，比 claude 轻，但同样给足余量。
const CODEX_DISCOVERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// 一个可选模型。
///
/// 也 `Deserialize`：发现结果要落到外部智能体的配置文件里（`external.models`），
/// 下次开界面直接读配置，不必再启动一次外部智能体。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredModel {
    /// 传给外部智能体的标识。
    pub id: String,
    /// 给用户看的名字。
    pub label: String,
    /// 是不是这个外部智能体的默认模型。清单里最多一条为真。
    pub is_default: bool,
    /// 该模型支持的思考档位；空数组表示这个外部智能体没报，或该模型不吃这个参数。
    pub thinking_levels: Vec<ThinkingLevel>,
}

/// 一个思考档位。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingLevel {
    /// 传给外部智能体的值（`low` / `high` / ...）。
    pub value: String,
    /// 给用户看的标签。
    pub label: String,
}

/// 一个外部智能体的模型清单。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAgentModels {
    /// 这个外部智能体是否报告了模型清单。为假时 `models` 一定为空。
    pub supported: bool,
    pub models: Vec<DiscoveredModel>,
    /// 已装版本（顺带探测，见 `external_agent_update.rs`）。拿不到为空串，不影响 `supported`。
    pub installed_version: String,
    /// 最新版本。确认不了为空串。
    pub latest_version: String,
    /// 最新版本是不是吃的落盘缓存（成功 24 小时 / 失败 1 小时，一天一查口径）。
    pub latest_from_cache: bool,
    /// 最新版本这次查询（或命中缓存条目写入）的时刻，毫秒时间戳；0 = 没查过。
    pub latest_checked_at_ms: i64,
    /// 人话一句的升级命令，能在应用内升级或复制到管理员终端运行。
    pub update_command: String,
    /// 是否能在此应用内升级。探测失败一律为假，原因见 `unsupported_reason`。
    pub can_update: bool,
    /// 不能升级的原因（`can_update` 为真时为空）。
    pub unsupported_reason: String,
    /// 当前进程是否管理员权限。
    pub admin: bool,
}

impl ExternalAgentModels {
    fn unsupported() -> Self {
        Self {
            supported: false,
            models: Vec::new(),
            installed_version: String::new(),
            latest_version: String::new(),
            latest_from_cache: false,
            latest_checked_at_ms: 0,
            update_command: String::new(),
            can_update: false,
            unsupported_reason: String::new(),
            admin: false,
        }
    }

    fn discovered(models: Vec<DiscoveredModel>) -> Self {
        Self {
            supported: true,
            models,
            installed_version: String::new(),
            latest_version: String::new(),
            latest_from_cache: false,
            latest_checked_at_ms: 0,
            update_command: String::new(),
            can_update: false,
            unsupported_reason: String::new(),
            admin: false,
        }
    }
}

/// 改外部智能体模型时的失败分类。
///
/// 前四类需要展示给用户（缺参、找不到人格、不是外部智能体），最后一类是内部缺陷：读写人格
/// 配置或会话记录失败。不用 `String` 承载，是因为调用方要按类别决定提示与能否重试，而不是
/// 解析文本。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum ExternalAgentModelError {
    /// 入参没给 agentId。
    MissingAgentId,
    /// 入参没给 conversationId。
    MissingConversationId,
    /// 按 id 找不到这个人格。
    AgentNotFound { agent_id: String },
    /// 人格存在但不是外部智能体，改模型没有意义。
    NotExternalAgent { agent_id: String },
    /// 读写人格配置或会话记录失败（内部缺陷）。
    Storage { message: String },
    /// 版本升级：程序不在后端白名单 spec 里，或没有已确认的发布源，不硬编命令。
    CliUpdateUnsupported { program: String, reason: String },
    /// 版本升级：同一程序已有一次升级在跑，并发点第二次直接拒绝。
    CliUpdateBusy { program: String },
    /// 版本升级：外部升级命令失败（退出码非 0 或超时），`message` 带输出尾部。
    CliUpdateFailed { message: String },
}

impl std::fmt::Display for ExternalAgentModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingAgentId => write!(f, "改模型需要 agentId。"),
            Self::MissingConversationId => write!(f, "改会话模型需要 conversationId。"),
            Self::AgentNotFound { agent_id } => write!(f, "找不到智能体 {agent_id}。"),
            Self::NotExternalAgent { agent_id } => {
                write!(f, "智能体 {agent_id} 不是外部智能体。")
            }
            Self::Storage { message } => write!(f, "读写外部智能体配置失败：{message}"),
            Self::CliUpdateUnsupported { program, reason } => {
                write!(f, "暂不支持升级 {program}：{reason}")
            }
            Self::CliUpdateBusy { program } => {
                write!(f, "{program} 正在升级中，请等这次完成后再试。")
            }
            Self::CliUpdateFailed { message } => write!(f, "升级失败：{message}"),
        }
    }
}

/// 配置与会话读写的既有失败都是 `String`，统一归到内部缺陷那一类。
impl From<String> for ExternalAgentModelError {
    fn from(message: String) -> Self {
        Self::Storage { message }
    }
}

/// 问一个外部智能体它支持哪些模型。
///
/// `program` 为空时按 `backend` 同名可执行文件去找（`external.program` 就是这么存的）。
///
/// 不用 `pub`：`include!` 把这里展平到 crate 根，而 `#[tauri::command]` 会给 `pub` 函数
/// 在根模块再 `pub use` 一次自己的宏，与 `macro_export` 的定义撞车（E0255）。
#[tauri::command]
async fn list_external_agent_models(backend: String, program: String) -> ExternalAgentModels {
    list_external_agent_models_inner(
        backend,
        program,
        &DiscoveryCliExecutor,
        &HttpLatestSource,
    )
    .await
}

/// 重新发现一次，并把清单写回那份外部智能体的配置。
///
/// 清单只随外部智能体升级变化，所以存下来之后界面直接读配置，不必每次打开会话都启动一次外部智能体。
/// 写配置失败不让这次发现失败：清单照样能显示出来，只是下次还得重新问。
///
/// 版本探测（已装/最新版本与能否升级）只挂在这条路径：这是用户主动点的「检查模型」。
/// `list` 是打开面板就会调的路径，不带探测，六个版本字段留空给前端当「未检查」。
async fn refresh_external_agent_models_inner(
    state: &AppState,
    backend: &str,
    program: &str,
) -> ExternalAgentModels {
    let effective = effective_external_program(backend, program);
    let resolved = resolve_program_path(&effective);
    let cache_path = latest_cache_path_for_state(state);
    refresh_external_agent_models_inner_with(
        Some(state),
        backend,
        program,
        resolved,
        &DiscoveryCliExecutor,
        &HttpLatestSource,
        Some(&cache_path),
        now_ms(),
    )
    .await
}

/// 同上，但执行器、最新版本来源与已解析路径可注入（计数测试用假实现）。
/// `state` 为 `None` 时跳过写盘，只跑发现 + 版本探测；
/// `cache_path` 为 `None` 时最新版本不走落盘缓存。
async fn refresh_external_agent_models_inner_with<E, L>(
    state: Option<&AppState>,
    backend: &str,
    program: &str,
    resolved: Option<PathBuf>,
    executor: &E,
    latest_source: &L,
    cache_path: Option<&Path>,
    now_ms: i64,
) -> ExternalAgentModels
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    let mut discovery = list_external_agent_models_inner(
        backend.to_string(),
        program.to_string(),
        executor,
        latest_source,
    )
    .await;
    if let Some(state) = state {
        if let Err(err) = write_external_agent_models(state, backend, program, &discovery.models) {
            runtime_log_warn(format!(
                "[外部agent] 模型清单落盘失败: backend={backend} program={program} 原因={err}"
            ));
        }
    }
    let effective = effective_external_program(backend, program);
    attach_cli_update_info_with(
        &mut discovery,
        &effective,
        resolved,
        executor,
        latest_source,
        cache_path,
        now_ms,
    )
    .await;
    discovery
}

#[tauri::command]
async fn refresh_external_agent_models(
    backend: String,
    program: String,
    state: State<'_, AppState>,
) -> Result<ExternalAgentModels, ExternalAgentModelError> {
    Ok(refresh_external_agent_models_inner(&state, &backend, &program).await)
}

/// 改某个外部智能体用的模型与思考档位。
///
/// 按人格 id 精确定位，不靠 backend + program 反查身份：会话本来就知道自己在用哪个
/// 人格，反查一旦对不上就会落到「新建」分支、或者报一个找不到外部智能体的错——
/// 两种结果在界面上都是「点了没反应」，而且看不出为什么。
///
/// `model` 传空表示回到外部智能体自己的默认；`thinking_level` 传空表示不覆盖。
#[tauri::command]
async fn set_external_agent_model(
    agent_id: String,
    model: Option<String>,
    thinking_level: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), ExternalAgentModelError> {
    let app_state = state.inner().clone();
    // 命中=写人格配置（state_write_agents_cached 落盘）。
    offload_blocking_with_error("set_external_agent_model", move || {
        set_external_agent_model_inner(
            &app_state,
            &agent_id,
            model.as_deref(),
            thinking_level.as_deref(),
        )
    })
    .await
}

fn set_external_agent_model_inner(
    state: &AppState,
    agent_id: &str,
    model: Option<&str>,
    thinking_level: Option<&str>,
) -> Result<(), ExternalAgentModelError> {
    let agent_id = agent_id.trim().to_string();
    if agent_id.is_empty() {
        return Err(ExternalAgentModelError::MissingAgentId);
    }
    let normalize = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    let model = normalize(model);
    let thinking_level = normalize(thinking_level);

    let mut agents = state_read_agents_cached(state)?;
    let Some(index) = agents.iter().position(|agent| agent.id.trim() == agent_id) else {
        return Err(ExternalAgentModelError::AgentNotFound { agent_id });
    };
    let Some(spec) = agents[index].external.as_mut() else {
        return Err(ExternalAgentModelError::NotExternalAgent { agent_id });
    };
    spec.model = model.clone();
    spec.thinking_level = thinking_level.clone();
    state_write_agents_cached(state, &agents)?;
    runtime_log_info(format!(
        "[外部agent] 完成 任务=改模型 agent={agent_id} 模型={} 档位={}",
        model.as_deref().unwrap_or("默认"),
        thinking_level.as_deref().unwrap_or("不覆盖")
    ));
    Ok(())
}

/// 改这一条会话用的模型与思考档位。
///
/// 模型属于会话：这里只动这一条会话的记录，智能体上那份是「新建会话时的默认值」，不改。
/// 换模型不是换执行者——backend / program / 续接 id 原样保留，所以下一句仍续原来的会话。
#[tauri::command]
async fn set_conversation_external_model(
    conversation_id: String,
    model: Option<String>,
    thinking_level: Option<String>,
    update_thinking_level: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), ExternalAgentModelError> {
    let app_state = state.inner().clone();
    set_conversation_external_model_inner(
        &app_state,
        &conversation_id,
        model.as_deref(),
        thinking_level.as_deref(),
        update_thinking_level.unwrap_or(false),
    )
    .await
}

/// Web 端入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationExternalModelInput {
    conversation_id: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    thinking_level: Option<String>,
    /// 这次调用要不要连档位一起改：`false` 表示只换模型，档位保持会话里原样。
    #[serde(default)]
    update_thinking_level: bool,
}

/// 写会话级模型。
///
/// 档位单独用一个开关控制：`update_thinking_level = false` 表示**不动**会话里现有的档位。
/// 这条开关不是多余的——输入区的模型选择器不提供档位入口，切换模型时若把档位一并写成
/// `None`，人物上配的档位（如 high）就会在换模型时被静默清掉，下一轮变成外部智能体默认。
///
/// 人格上换了程序时旧绑定连同续接 id 一起被丢弃：丢弃之前先请旧程序清掉那条对端会话，
/// 否则它就变成没人认领的孤儿。清理失败只记日志，不阻断这次换绑。
async fn set_conversation_external_model_inner(
    state: &AppState,
    conversation_id: &str,
    model: Option<&str>,
    thinking_level: Option<&str>,
    update_thinking_level: bool,
) -> Result<(), ExternalAgentModelError> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err(ExternalAgentModelError::MissingConversationId);
    }
    let normalize = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    let model = normalize(model);
    let thinking_level = normalize(thinking_level);

    // 读会话元数据与人格配置要落盘（SQLite），放阻塞池；换绑判定也在这一步算完。
    let plan_state = state.clone();
    let plan_conversation = conversation_id.to_string();
    let plan = offload_blocking_with_error("set_conversation_external_model_plan", move || {
        plan_conversation_external_model_rebind(
            &plan_state,
            &plan_conversation,
            model,
            thinking_level,
            update_thinking_level,
        )
    })
    .await?;

    // 旧续接 id 一写就被覆盖、再也找不回那条对端会话，所以先清远端再写新绑定。
    if let Some((stale_binding, session_id)) = plan.stale_session.as_ref() {
        delete_external_session_for_binding(conversation_id, stale_binding, session_id).await;
    }

    let write_state = state.clone();
    let write_conversation = conversation_id.to_string();
    let agent_id = plan.agent_id;
    let next = plan.next;
    offload_blocking_with_error("set_conversation_external_model_write", move || {
        write_conversation_external_model(&write_state, &write_conversation, &agent_id, next)
    })
    .await
}

/// 换绑计划：写新绑定之前要知道这次会不会丢掉旧续接。
struct ConversationExternalModelPlan {
    agent_id: String,
    next: ExternalAgentBinding,
    /// 换了程序才会丢掉旧续接：`(旧绑定, 旧对端会话 id)`，旧绑定决定去问哪个程序清。
    stale_session: Option<(ExternalAgentBinding, String)>,
}

/// 这次换绑会丢掉、且需要请旧程序清掉的对端会话 id。
///
/// 只换模型不算换程序（identity 一致），旧绑定原样保留，续接 id 跟着留下。
fn stale_session_for_rebind(
    stored: &ExternalAgentBinding,
    fresh: &ExternalAgentBinding,
) -> Option<String> {
    if same_external_cli_identity(stored, fresh) {
        return None;
    }
    stored
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn plan_conversation_external_model_rebind(
    state: &AppState,
    conversation_id: &str,
    model: Option<String>,
    thinking_level: Option<String>,
    update_thinking_level: bool,
) -> Result<ConversationExternalModelPlan, ExternalAgentModelError> {
    let meta = conversation_service_v2().get_conversation_meta(state, conversation_id)?;
    let agent_id = meta.agent_id.trim().to_string();
    let agents = state_read_agents_cached(state)?;
    let Some(spec) = agents
        .iter()
        .find(|agent| agent.id.trim() == agent_id)
        .and_then(|agent| agent.external.as_ref())
    else {
        return Err(ExternalAgentModelError::NotExternalAgent { agent_id });
    };
    let fresh = binding_from_spec(spec);
    let stale_session = meta.external_agent.as_ref().and_then(|stored| {
        stale_session_for_rebind(stored, &fresh).map(|session_id| (stored.clone(), session_id))
    });
    // 会话上记的执行者与人格现配是同一个外部智能体才沿用那份快照（续接 id 在里面）；
    // 人格上换过程序就按新配置重建，旧 session 在那个程序上没有意义。
    let mut next = match meta.external_agent {
        Some(stored) if same_external_cli_identity(&stored, &fresh) => stored,
        _ => fresh,
    };
    next.model = model;
    if update_thinking_level {
        next.thinking_level = thinking_level;
    }
    Ok(ConversationExternalModelPlan {
        agent_id,
        next,
        stale_session,
    })
}

fn write_conversation_external_model(
    state: &AppState,
    conversation_id: &str,
    agent_id: &str,
    next: ExternalAgentBinding,
) -> Result<(), ExternalAgentModelError> {
    conversation_service_v2().apply_external_metadata_patch(
        state,
        conversation_id,
        "external_conversation_model",
        ConversationExternalMetadataPatch {
            external_agent: Some(Some(next)),
            ..Default::default()
        },
    )?;
    runtime_log_info(format!(
        "[外部agent] 完成 任务=改会话模型 会话={conversation_id} 智能体={agent_id}"
    ));
    Ok(())
}

/// 把清单写进认人命中那份外部智能体的 `external.models`。
///
/// 没命中就什么都不做：还没启用的外部智能体没有配置可写，发现结果只用于这一刻的展示。
fn write_external_agent_models(
    state: &AppState,
    backend: &str,
    program: &str,
    models: &[DiscoveredModel],
) -> Result<(), String> {
    let mut agents = state_read_agents_cached(state)?;
    let Some(agent_id) = find_enabled_external_agent_id(&agents, backend, program) else {
        return Ok(());
    };
    let Some(index) = agents.iter().position(|agent| agent.id == agent_id) else {
        return Ok(());
    };
    let Some(spec) = agents[index].external.as_mut() else {
        return Ok(());
    };
    if spec.models == models {
        return Ok(());
    }
    spec.models = models.to_vec();
    state_write_agents_cached(state, &agents)?;
    runtime_log_info(format!(
        "[外部agent] 完成 任务=写回模型清单 数量={} backend={backend} program={program} agent={agent_id}",
        models.len()
    ));
    Ok(())
}

/// Web 端 JSON-RPC 的参数形状，与前端 `invokeTauri(..., { backend, program })` 一致。
#[derive(serde::Deserialize)]
struct ListExternalAgentModelsInput {
    backend: String,
    program: String,
}

/// Web 端改模型的参数形状，与前端 `invokeTauri(..., { agentId, model, thinkingLevel })` 一致。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetExternalAgentModelInput {
    agent_id: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    thinking_level: Option<String>,
}

/// `program` 为空时按 `backend` 同名可执行文件找，与模型发现的默认口径同一份。
fn effective_external_program(backend: &str, program: &str) -> String {
    let trimmed = program.trim();
    if trimmed.is_empty() {
        backend.trim().to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// 命令体：桌面端命令与 Web 端 JSON-RPC 共用这一份。执行器与最新版本来源注入：
/// 桌面/Web 生产入口传真实实现，计数测试传假实现数调用——这条函数本体就是生产路径，
/// 没有可绕过的包装层。
///
/// 版本探测只挂 `refresh`（用户主动点的「检查模型」）：这条路径只做发现，
/// `_latest_source` 在此闲置（只有版本探测消费它），六个版本字段留空、由前端按
/// 「未检查」处理。把探测塞回这里，计数测试
/// `version_probe_should_run_on_refresh_but_never_on_list` 立刻红。
async fn list_external_agent_models_inner<E, L>(
    backend: String,
    program: String,
    executor: &E,
    _latest_source: &L,
) -> ExternalAgentModels
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    let backend = backend.trim().to_ascii_lowercase();
    let program = effective_external_program(&backend, &program);

    let models = match backend.as_str() {
        "claude" => discover_claude_models(&program, CLAUDE_DISCOVERY_TIMEOUT, executor).await,
        "codex" => discover_codex_models(&program, CODEX_DISCOVERY_TIMEOUT, executor).await,
        other => match external_agent::acp::acp_launch(other) {
            Some((default_program, args)) => {
                let program = if program.trim().is_empty() || program.trim() == other {
                    default_program.to_string()
                } else {
                    program.clone()
                };
                // 同样走 ACP 启动，各家能自报模型的方式却不同：opencode 与 agy 有自己的
                // `models` 子命令，起会话反而是绕远路（还要等 node 冷启动）。
                match program_stem(&program).as_str() {
                    "opencode" => discover_opencode_models(&program, executor).await,
                    "agy" => discover_agy_models(&program, executor).await,
                    _ => discover_acp_handshake_models(&program, args).await,
                }
            }
            None => {
                runtime_log_info(format!(
                    "[外部agent] 模型发现跳过: backend={other} 没有对应的模型发现入口"
                ));
                ExternalAgentModels::unsupported()
            }
        },
    };
    models
}

/// 可执行文件名主干，忽略大小写与路径。判断「这是哪一家」只按它，不按 backend，
/// 因为 opencode 与 agy 共用 `acp` 这个启动方式。
fn program_stem(program: &str) -> String {
    std::path::Path::new(program)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.trim().to_ascii_lowercase())
        .unwrap_or_else(|| program.trim().to_ascii_lowercase())
}

// ── ACP 家（opencode / qoder / agy）────────────────────────────────

/// 一次性发现子命令的超时。opencode 2.x 会联网同步免费模型清单，能到 6 秒以上，
/// 冷启动还要加载整个 node 运行时，给足余量。
const EXTERNAL_CLI_DISCOVERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// ACP 握手的超时。要多发两帧并等对端建会话，比子命令重。
const ACP_DISCOVERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// opencode 的自报清单：`opencode models --verbose`，失败退回 `opencode models`。
///
/// 输出是「一行模型 id，紧跟一段该模型的 JSON」，id 形如 `provider/model`。这两条命令都
/// 比起一个 ACP 会话便宜得多——它自己的清单不需要先有会话。
async fn discover_opencode_models<E: CliCommandExecutor>(
    program: &str,
    executor: &E,
) -> ExternalAgentModels {
    let Some(path) = resolve_program_path(program) else {
        runtime_log_info(format!("[外部agent] 模型发现跳过: {program} 未安装"));
        return ExternalAgentModels::unsupported();
    };
    for args in [vec!["models", "--verbose"], vec!["models"]] {
        let mut argv = vec![path.to_string_lossy().into_owned()];
        argv.extend(args.iter().map(|arg| (*arg).to_string()));
        let outcome = executor
            .run(argv, None, EXTERNAL_CLI_DISCOVERY_TIMEOUT, "opencode")
            .await;
        let models = parse_opencode_models(&outcome.stdout);
        if !models.is_empty() {
            return ExternalAgentModels::discovered(models);
        }
    }
    runtime_log_info(format!("[外部agent] 模型发现无结果: {program} models 没吐出可解析的清单"));
    ExternalAgentModels::unsupported()
}

/// agy 的自报清单：`agy models`（本地枚举，不走网络）。
async fn discover_agy_models<E: CliCommandExecutor>(
    program: &str,
    executor: &E,
) -> ExternalAgentModels {
    let Some(path) = resolve_program_path(program) else {
        runtime_log_info(format!("[外部agent] 模型发现跳过: {program} 未安装"));
        return ExternalAgentModels::unsupported();
    };
    let outcome = executor
        .run(
            vec![path.to_string_lossy().into_owned(), "models".to_string()],
            None,
            EXTERNAL_CLI_DISCOVERY_TIMEOUT,
            "agy",
        )
        .await;
    let models = parse_agy_models(&outcome.stdout);
    if models.is_empty() {
        runtime_log_info(format!("[外部agent] 模型发现无结果: {program} models 没吐出可解析的清单"));
        return ExternalAgentModels::unsupported();
    }
    ExternalAgentModels::discovered(models)
}

/// ACP 握手发现：起一个会话，只读 `session/new` 的应答。
///
/// 这类外部智能体的清单既不在参数里也不在 `initialize` 里，只随会话下发。工作目录用临时目录，
/// 避免在一个真实仓库里起会话时触发对端的工作区初始化。
async fn discover_acp_handshake_models(program: &str, args: &[&str]) -> ExternalAgentModels {
    let Some(path) = resolve_program_path(program) else {
        runtime_log_info(format!("[外部agent] 模型发现跳过: {program} 未安装"));
        return ExternalAgentModels::unsupported();
    };
    let cwd = discovery_workdir(program);

    let response = match external_agent::acp::discover_session_config_options(
        &path.to_string_lossy(),
        args.iter().map(|arg| arg.to_string()).collect(),
        &cwd,
        ACP_DISCOVERY_TIMEOUT,
    )
    .await
    {
        Ok(response) => response,
        Err(message) => {
            runtime_log_info(format!(
                "[外部agent] 模型发现失败: program={program} 原因={message}"
            ));
            return ExternalAgentModels::unsupported();
        }
    };

    let models = parse_acp_session_models(&response);
    if models.is_empty() {
        runtime_log_warn(format!(
            "[外部agent] 模型发现无结果: program={program} session/new 应答里两种形状都没有模型清单"
        ));
        return ExternalAgentModels::unsupported();
    }
    ExternalAgentModels::discovered(models)
}

/// 发现用的临时工作目录：起完就删，不在用户的仓库里留痕。
///
/// 目录删不掉不影响发现，交给系统清理；这里只保证「有一个能用的空目录」。
fn discovery_workdir(program: &str) -> String {
    let tag = program_stem(program);
    let dir = std::env::temp_dir().join(format!("pai-external-discovery-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    match std::fs::create_dir_all(&dir) {
        Ok(()) => dir.to_string_lossy().to_string(),
        Err(_) => std::env::temp_dir().to_string_lossy().to_string(),
    }
}

/// 从 `session/new` 的应答里取模型清单：`models.availableModels` 优先，`configOptions` 兜底。
///
/// 两种形状都有对端在发——前者是老牌 ACP agent 的口径，后者是新版把清单搬进配置项之后的口径。
/// 只认一种，遇到另一种就整个外部智能体显示「不支持选模型」。
fn parse_acp_session_models(response: &serde_json::Value) -> Vec<DiscoveredModel> {
    let from_models_block = parse_acp_models_block(response);
    if !from_models_block.is_empty() {
        return from_models_block;
    }
    parse_acp_config_models(response)
}

/// 取 `models.availableModels[{modelId, name}]` 这一段，默认项看 `models.currentModelId`。
fn parse_acp_models_block(response: &serde_json::Value) -> Vec<DiscoveredModel> {
    let Some(models_block) = response.get("models") else {
        return Vec::new();
    };
    let items = models_block
        .get("availableModels")
        .or_else(|| models_block.get("available_models"))
        .and_then(serde_json::Value::as_array);
    let Some(items) = items else {
        return Vec::new();
    };
    let current = models_block
        .get("currentModelId")
        .or_else(|| models_block.get("current_model_id"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();

    let mut seen = std::collections::HashSet::new();
    items
        .iter()
        .filter_map(|item| {
            let id = item
                .get("modelId")
                .or_else(|| item.get("model_id"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())?
                .to_string();
            if !seen.insert(id.clone()) {
                return None;
            }
            let label = item
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(&id)
                .to_string();
            Some(DiscoveredModel {
                is_default: id.as_str() == current,
                id,
                label,
                thinking_levels: Vec::new(),
            })
        })
        .collect()
}

/// `opencode models [--verbose]` 的输出：一行 id，紧跟一段该模型的 JSON。
///
/// JSON 段整段跳过——里面的 `variants` / `provider` 这些字段当前不用，但跳过时必须配平括号，
/// 否则会把 JSON 里的某一行当成模型 id。只收形如 `provider/model` 的 id。
fn parse_opencode_models(output: &str) -> Vec<DiscoveredModel> {
    let lines: Vec<&str> = output.lines().collect();
    let mut models: Vec<DiscoveredModel> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim();
        index += 1;
        if line.is_empty() {
            continue;
        }
        if line.starts_with('{') {
            skip_json_block(&lines, &mut index, line);
            continue;
        }
        let Some(id) = line.split_whitespace().next() else {
            continue;
        };
        if !id.contains('/') || !seen.insert(id.to_string()) {
            continue;
        }
        models.push(DiscoveredModel {
            id: id.to_string(),
            label: id.to_string(),
            is_default: false,
            thinking_levels: Vec::new(),
        });
    }
    models
}

/// 跳过一段从 `first` 开始的 JSON：括号配平到零为止。
fn skip_json_block(lines: &[&str], index: &mut usize, first: &str) {
    let mut depth = 0i32;
    let mut current = Some(first);
    while let Some(text) = current {
        for ch in text.chars() {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        if depth <= 0 {
            return;
        }
        current = lines.get(*index).map(|line| line.trim());
        *index += 1;
    }
}

/// `agy models` 的输出：`id<TAB>显示名`，老版本只有一行一个值。
fn parse_agy_models(output: &str) -> Vec<DiscoveredModel> {
    let mut models: Vec<DiscoveredModel> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '\t');
        let id = parts.next().unwrap_or_default().trim();
        // 一行一个值的输出里，带空格的多半是标题或提示，不是模型 id。
        if id.is_empty() || id.contains(char::is_whitespace) || !seen.insert(id.to_string()) {
            continue;
        }
        let label = parts
            .next()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(id)
            .to_string();
        models.push(DiscoveredModel {
            id: id.to_string(),
            label,
            is_default: false,
            thinking_levels: Vec::new(),
        });
    }
    models
}

/// 从 `session/new` 的应答里取模型清单。
///
/// 形状照 opencode 的 `configOptions()`：数组，每项 `{id, name, category, type, currentValue,
/// options: [{value, name}]}`，模型那一项 `category = "model"`。字段名 camel/snake 都认，
/// 对端换过一遍拼写不该让整个发现失效。
fn parse_acp_config_models(response: &serde_json::Value) -> Vec<DiscoveredModel> {
    let Some(options) = response
        .get("configOptions")
        .or_else(|| response.get("config_options"))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    let Some(model_option) = options.iter().find(|option| {
        option.get("category").and_then(serde_json::Value::as_str) == Some("model")
            || option.get("id").and_then(serde_json::Value::as_str) == Some("model")
    }) else {
        return Vec::new();
    };
    let current = model_option
        .get("currentValue")
        .or_else(|| model_option.get("current_value"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let Some(items) = model_option
        .get("options")
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(|item| {
            let id = item
                .get("value")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())?
                .to_string();
            let label = item
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(&id)
                .to_string();
            Some(DiscoveredModel {
                is_default: id.as_str() == current,
                id,
                label,
                thinking_levels: Vec::new(),
            })
        })
        .collect()
}

// ── claude ──────────────────────────────────────────────────────────

/// 一次 claude 发现会话的解析结果。
///
/// 分「不支持」与「其它失败」是因为处理方式不同：前者是这个外部智能体太老，记 info 就够；
/// 后者是我们不认识它的回答，要 warn 出来。
enum ClaudeAnswer {
    Models(Vec<DiscoveredModel>),
    Unsupported(String),
    Failed(String),
    /// stdout 里没找到带我们 request id 的应答行。
    Unrecognized,
}

async fn discover_claude_models<E: CliCommandExecutor>(
    program: &str,
    timeout: std::time::Duration,
    executor: &E,
) -> ExternalAgentModels {
    let Some(path) = resolve_program_path(program) else {
        runtime_log_info(format!("[外部agent] 模型发现跳过: claude 未安装 program={program}"));
        return ExternalAgentModels::unsupported();
    };

    let payload = format!(
        "{}\n",
        serde_json::json!({
            "type": "control_request",
            "request_id": CLAUDE_DISCOVERY_REQUEST_ID,
            "request": { "subtype": "list_models" },
        })
    );

    let mut argv = vec![path.to_string_lossy().into_owned()];
    argv.extend(CLAUDE_DISCOVERY_ARGS.iter().map(|arg| (*arg).to_string()));
    let run = executor.run(argv, Some(payload), timeout, program).await;

    if run.timed_out {
        runtime_log_warn(format!(
            "[外部agent] claude 模型发现超时 program={program} 挂上作业={} 超时后残留进程={:?}",
            run.attached,
            run.leftover
        ));
        return ExternalAgentModels::unsupported();
    }
    if !run.exit_ok {
        // 退出码非零但 stdout 可能已经有应答，继续往下解析——判断以应答为准。
        runtime_log_warn(format!(
            "[外部agent] claude 模型发现退出码非零 program={program} stderr={}",
            head(&run.stderr, 200)
        ));
    }

    match parse_claude_models(&run.stdout) {
        ClaudeAnswer::Models(models) if !models.is_empty() => {
            runtime_log_info(format!(
                "[外部agent] claude 模型发现完成 program={program} 模型数={}",
                models.len()
            ));
            ExternalAgentModels::discovered(models)
        }
        ClaudeAnswer::Models(_) => {
            runtime_log_info(format!(
                "[外部agent] claude 模型清单为空，按不报处理 program={program}"
            ));
            ExternalAgentModels::unsupported()
        }
        ClaudeAnswer::Unsupported(reason) => {
            runtime_log_info(format!(
                "[外部agent] claude 不支持模型发现 program={program} 原因={reason}"
            ));
            ExternalAgentModels::unsupported()
        }
        ClaudeAnswer::Failed(reason) => {
            runtime_log_warn(format!(
                "[外部agent] claude 模型发现应答异常 program={program} 原因={reason}"
            ));
            ExternalAgentModels::unsupported()
        }
        ClaudeAnswer::Unrecognized => {
            runtime_log_warn(format!(
                "[外部agent] claude 模型发现未收到应答 program={program} stdout={}",
                head(&run.stdout, 200)
            ));
            ExternalAgentModels::unsupported()
        }
    }
}

/// 从 stream-json 里挑出我们那条 `control_response`。
///
/// 非 JSON 行与别人的行一律跳过：stdout 是与会话共享的流，混着别的东西是正常的。
fn parse_claude_models(stdout: &str) -> ClaudeAnswer {
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value.get("type").and_then(serde_json::Value::as_str) != Some("control_response") {
            continue;
        }
        let response = &value["response"];
        if response.get("request_id").and_then(serde_json::Value::as_str)
            != Some(CLAUDE_DISCOVERY_REQUEST_ID)
        {
            continue;
        }
        let subtype = response
            .get("subtype")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if subtype != "success" {
            let reason = response
                .get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .unwrap_or(subtype);
            // 旧版外部智能体用它自己的话说明没这个 subtype，这与「回答坏了」不是一回事。
            if reason
                .to_ascii_lowercase()
                .contains("unsupported control request subtype")
            {
                return ClaudeAnswer::Unsupported(reason.to_string());
            }
            return ClaudeAnswer::Failed(reason.to_string());
        }
        let Some(rows) = response
            .get("response")
            .and_then(|body| body.get("models"))
            .and_then(serde_json::Value::as_array)
        else {
            return ClaudeAnswer::Failed("success 应答里没有 models 数组".to_string());
        };
        return ClaudeAnswer::Models(project_claude_rows(rows));
    }
    ClaudeAnswer::Unrecognized
}

/// 把控制协议的行投影成模型清单。
///
/// 按 `resolvedModel` 去重而不是按选择器 token：两个 token 常解析到同一个模型
/// （`default` 与 `opus[1m]` 都是 Opus + 1M 窗口），而落到配置上的、传给 `--model` 的
/// 是解析后的名字。`default` 行本身不作为一个可选项出现——「默认」是空选，不是模型。
fn project_claude_rows(rows: &[serde_json::Value]) -> Vec<DiscoveredModel> {
    let mut models: Vec<DiscoveredModel> = Vec::new();
    let mut default_row: Option<&serde_json::Value> = None;

    for row in rows {
        let id = claude_row_id(row);
        if id.is_empty() {
            continue;
        }
        if row.get("value").and_then(serde_json::Value::as_str).map(str::trim)
            == Some("default")
        {
            default_row = Some(row);
            continue;
        }
        // 账号不可用的行不进清单：这个接口只回答「能选什么」。
        if claude_row_disabled(row) {
            continue;
        }
        if models.iter().any(|model| model.id == id) {
            continue;
        }
        models.push(claude_row_model(row, id, false));
    }

    if let Some(row) = default_row {
        let id = claude_row_id(row);
        if !id.is_empty() {
            if let Some(existing) = models.iter_mut().find(|model| model.id == id) {
                // 有实名行指向同一个模型，只标它是默认，不再多一条。
                existing.is_default = true;
            } else if !claude_row_disabled(row) {
                // 默认解析到一个没有实名行列出的模型（受组织限制的安装会长这样）。
                // 补一条出来，否则前端「默认」那一档无从选中。
                models.push(claude_row_model(row, id, true));
            }
        }
    }

    models
}

fn claude_row_id(row: &serde_json::Value) -> String {
    let resolved = row
        .get("resolvedModel")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if !resolved.is_empty() {
        return resolved.to_string();
    }
    row.get("value")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string()
}

fn claude_row_disabled(row: &serde_json::Value) -> bool {
    row.get("disabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn claude_row_model(row: &serde_json::Value, id: String, is_default: bool) -> DiscoveredModel {
    let label = row
        .get("displayName")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| id.clone());

    // 只有该行自己声称支持 effort 时才给档位——没声称就是不吃这个参数。
    let thinking_levels = if row
        .get("supportsEffort")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        row.get("supportedEffortLevels")
            .and_then(serde_json::Value::as_array)
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| ThinkingLevel {
                        value: value.to_string(),
                        label: claude_effort_label(value),
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    DiscoveredModel {
        id,
        label,
        is_default,
        thinking_levels,
    }
}

/// claude 的档位值到显示名的映射，与它自己 TUI 的写法对齐。
fn claude_effort_label(value: &str) -> String {
    match value {
        "low" => "Low".to_string(),
        "medium" => "Medium".to_string(),
        "high" => "High".to_string(),
        "xhigh" => "Extra high".to_string(),
        "max" => "Max".to_string(),
        // 新档位先原样透出来，别因为不认识就藏掉——用户至少还能选。
        other => capitalize(other),
    }
}

// ── codex ───────────────────────────────────────────────────────────

async fn discover_codex_models<E: CliCommandExecutor>(
    program: &str,
    timeout: std::time::Duration,
    executor: &E,
) -> ExternalAgentModels {
    let Some(path) = resolve_program_path(program) else {
        runtime_log_info(format!("[外部agent] 模型发现跳过: codex 未安装 program={program}"));
        return ExternalAgentModels::unsupported();
    };

    let run = executor
        .run(
            vec![
                path.to_string_lossy().into_owned(),
                "debug".to_string(),
                "models".to_string(),
            ],
            None,
            timeout,
            program,
        )
        .await;

    if run.timed_out {
        runtime_log_warn(format!(
            "[外部agent] codex 模型发现超时 program={program} 挂上作业={} 超时后残留进程={:?}",
            run.attached,
            run.leftover
        ));
        return ExternalAgentModels::unsupported();
    }
    if !run.exit_ok {
        // 0.122.0 之前没有这个子命令，退出码非零是预期内的「这个外部智能体不报清单」。
        runtime_log_info(format!(
            "[外部agent] codex 不报模型清单 program={program} stderr={}",
            head(&run.stderr, 200)
        ));
        return ExternalAgentModels::unsupported();
    }

    match parse_codex_models(&run.stdout) {
        Some(models) if !models.is_empty() => {
            runtime_log_info(format!(
                "[外部agent] codex 模型发现完成 program={program} 模型数={}",
                models.len()
            ));
            ExternalAgentModels::discovered(models)
        }
        _ => {
            runtime_log_warn(format!(
                "[外部agent] codex 模型清单解析失败 program={program} stdout={}",
                head(&run.stdout, 200)
            ));
            ExternalAgentModels::unsupported()
        }
    }
}

/// 解析 `codex debug models` 的 JSON。
///
/// 只认我们消费的字段，未知键忽略；`visibility: "hide"` 的模型不进清单，清单里第一个
/// 可见项就是这个外部智能体的默认模型——codex 自己也是这么排的。
fn parse_codex_models(stdout: &str) -> Option<Vec<DiscoveredModel>> {
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let rows = value.get("models")?.as_array()?;

    let mut models: Vec<DiscoveredModel> = Vec::new();
    for row in rows {
        let slug = row
            .get("slug")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if slug.is_empty() {
            continue;
        }
        if row.get("visibility").and_then(serde_json::Value::as_str) == Some("hide") {
            continue;
        }
        let label = row
            .get("display_name")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(slug)
            .to_string();
        let thinking_levels = row
            .get("supported_reasoning_levels")
            .and_then(serde_json::Value::as_array)
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(|level| {
                        let effort = level
                            .get("effort")
                            .and_then(serde_json::Value::as_str)
                            .map(str::trim)
                            .filter(|text| !text.is_empty())?;
                        Some(ThinkingLevel {
                            value: effort.to_string(),
                            label: codex_effort_label(effort),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        models.push(DiscoveredModel {
            id: slug.to_string(),
            label,
            is_default: models.is_empty(),
            thinking_levels,
        });
    }

    Some(models)
}

/// codex 的档位值到显示名，对齐它自己 TUI 的写法。
fn codex_effort_label(value: &str) -> String {
    match value {
        "none" => "None".to_string(),
        "minimal" => "Minimal".to_string(),
        "low" => "Low".to_string(),
        "medium" => "Medium".to_string(),
        "high" => "High".to_string(),
        "xhigh" => "Extra high".to_string(),
        "max" => "Max".to_string(),
        "ultra" => "Ultra".to_string(),
        other => capitalize(other),
    }
}

// ── 进程底座 ────────────────────────────────────────────────────────

/// 一次发现进程的结果。
struct DiscoveryOutcome {
    stdout: String,
    stderr: String,
    /// 进程正常退出（退出码 0）。
    exit_ok: bool,
    timed_out: bool,
    /// 这次有没有挂上作业对象。为假时超时只能杀掉直接子进程。
    attached: bool,
    /// 超时收尸后仍存活的进程数；`None` 表示不适用或查不出来。
    leftover: Option<u32>,
}

/// 跑一条发现命令，带硬上限；超时就连孙进程一起收掉。
///
/// 与版本探测的区别只有两处：可能要往 stdin 写一段请求（写完即关），以及要拿 stdout
/// 全文而不只是第一行。收尸复用 `job_marker` / `kill_tree_after_timeout`，不另造一套。
async fn run_discovery(
    mut command: tokio::process::Command,
    stdin_payload: Option<String>,
    timeout: std::time::Duration,
    label: &str,
) -> DiscoveryOutcome {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    command
        .stdin(match stdin_payload {
            Some(_) => std::process::Stdio::piped(),
            None => std::process::Stdio::null(),
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    #[cfg(unix)]
    {
        // 自成进程组，超时才能用 -pid 一次打掉整组。
        std::os::unix::process::CommandExt::process_group(command.as_std_mut(), 0);
    }

    #[cfg(windows)]
    {
        // 与 runner.rs 起子进程的口径一致：GUI 主进程起 cmd 时桌面上会闪控制台窗。
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            runtime_log_warn(format!("[外部agent] 模型发现进程起不来: {err}"));
            return DiscoveryOutcome {
                stdout: String::new(),
                stderr: String::new(),
                exit_ok: false,
                timed_out: false,
                attached: false,
                leftover: None,
            };
        }
    };
    let pid = child.id().unwrap_or(0);
    let job = job_marker(pid);
    let attached = job.is_attached();

    // 请求写完就关 stdin（drop 掉句柄）：外部智能体把 EOF 当成会话结束，自己退出，
    // 不用额外催，也不会有挂着的会话。
    if let Some(payload) = stdin_payload {
        if let Some(mut handle) = child.stdin.take() {
            let _ = handle.write_all(payload.as_bytes()).await;
            let _ = handle.flush().await;
        }
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let attempt = tokio::time::timeout(timeout, async move {
        let read_stdout = async {
            let mut buf = Vec::new();
            if let Some(mut out) = stdout {
                let _ = out.read_to_end(&mut buf).await;
            }
            buf
        };
        let read_stderr = async {
            let mut buf = Vec::new();
            if let Some(mut err) = stderr {
                let _ = err.read_to_end(&mut buf).await;
            }
            buf
        };
        let (out_buf, err_buf, status) = tokio::join!(read_stdout, read_stderr, child.wait());
        (status, out_buf, err_buf)
    })
    .await;

    match attempt {
        Ok((status, out_buf, err_buf)) => DiscoveryOutcome {
            stdout: String::from_utf8_lossy(&out_buf).into_owned(),
            stderr: String::from_utf8_lossy(&err_buf).into_owned(),
            exit_ok: matches!(status, Ok(status) if status.success()),
            timed_out: false,
            attached,
            leftover: None,
        },
        Err(_) => {
            let reaped = kill_tree_after_timeout(job, pid, label).await;
            DiscoveryOutcome {
                stdout: String::new(),
                stderr: String::new(),
                exit_ok: false,
                timed_out: true,
                attached: reaped.attached,
                leftover: reaped.leftover,
            }
        }
    }
}

/// 截一段文本进日志，避免把整份 stdout 灌进去。
fn head(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// 首字母大写，用于没登记过的档位值。
fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod external_agent_models_tests {
    use super::*;

    fn test_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime")
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pai-external-agent-models-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 造一个假程序垫片。
    ///
    /// `.cmd` 必须是 CRLF——LF 结尾的批处理在 cmd.exe 上会在最后一行直接断掉。
    #[cfg(windows)]
    fn stub_script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        let content = format!("@echo off\r\n{}\r\n", body.replace('\n', "\r\n"));
        std::fs::write(&path, content).expect("造假程序");
        path
    }

    #[cfg(unix)]
    fn stub_script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("造假程序");
        let mut perms = std::fs::metadata(&path).expect("读权限").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).expect("加执行位");
        path
    }

    fn claude_frame(rows: serde_json::Value) -> String {
        serde_json::json!({
            "type": "control_response",
            "response": {
                "subtype": "success",
                "request_id": CLAUDE_DISCOVERY_REQUEST_ID,
                "response": { "models": rows },
            }
        })
        .to_string()
    }

    fn claude_row(value: &str, resolved: &str, label: &str, effort: Option<Vec<&str>>) -> serde_json::Value {
        let mut row = serde_json::json!({
            "value": value,
            "resolvedModel": resolved,
            "displayName": label,
            "supportsEffort": effort.is_some(),
        });
        if let Some(levels) = effort {
            row["supportedEffortLevels"] = serde_json::json!(levels);
        }
        row
    }

    // ── 解析：claude ────────────────────────────────────────────────

    #[test]
    fn claude_reply_is_projected_onto_the_model_list() {
        let stdout = claude_frame(serde_json::json!([
            claude_row("sonnet", "claude-sonnet-5", "Sonnet 5", Some(vec!["low", "high", "xhigh"])),
            claude_row("opus", "claude-opus-5", "Opus 5", None),
        ]));

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("正常应答必须解析成模型清单");
        };
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "claude-sonnet-5");
        assert_eq!(models[0].label, "Sonnet 5");
        assert_eq!(
            models[0].thinking_levels,
            vec![
                ThinkingLevel { value: "low".into(), label: "Low".into() },
                ThinkingLevel { value: "high".into(), label: "High".into() },
                ThinkingLevel { value: "xhigh".into(), label: "Extra high".into() },
            ]
        );
        assert!(
            models[1].thinking_levels.is_empty(),
            "没声称支持 effort 的模型不该带档位"
        );
        assert!(
            models.iter().all(|model| !model.is_default),
            "没有 default 行时不该有人被标成默认"
        );
    }

    #[test]
    fn claude_default_row_folds_into_the_matching_model() {
        let stdout = claude_frame(serde_json::json!([
            claude_row("default", "claude-opus-5[1m]", "Opus 5", None),
            claude_row("opus[1m]", "claude-opus-5[1m]", "Opus 5 (1M)", None),
        ]));

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("必须解析成模型清单");
        };
        assert_eq!(models.len(), 1, "default 与实名行指向同一模型时只留一条");
        assert_eq!(models[0].id, "claude-opus-5[1m]");
        assert_eq!(models[0].label, "Opus 5 (1M)", "留下的是实名行的标签");
        assert!(models[0].is_default, "default 行要把那条标成默认");
    }

    #[test]
    fn claude_default_row_with_no_sibling_is_materialised() {
        let stdout = claude_frame(serde_json::json!([
            claude_row("sonnet", "claude-sonnet-5", "Sonnet 5", None),
            claude_row("default", "claude-opus-5", "Opus 5", None),
        ]));

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("必须解析成模型清单");
        };
        assert_eq!(models.len(), 2, "默认解析到没人列出的模型时要补一条出来");
        let default = models.iter().find(|model| model.is_default).expect("必须有一条默认");
        assert_eq!(default.id, "claude-opus-5");
    }

    #[test]
    fn claude_disabled_rows_are_dropped() {
        let mut disabled = claude_row("haiku", "claude-haiku-5", "Haiku 5", None);
        disabled["disabled"] = serde_json::json!(true);
        let stdout = claude_frame(serde_json::json!([
            claude_row("sonnet", "claude-sonnet-5", "Sonnet 5", None),
            disabled,
        ]));

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("必须解析成模型清单");
        };
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "claude-sonnet-5");
    }

    #[test]
    fn claude_rows_sharing_a_resolved_model_are_deduped() {
        let stdout = claude_frame(serde_json::json!([
            claude_row("opus", "claude-opus-5", "Opus 5", None),
            claude_row("opus[1m]", "claude-opus-5", "Opus 5", None),
        ]));

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("必须解析成模型清单");
        };
        assert_eq!(models.len(), 1, "同一个 resolvedModel 只出现一次");
    }

    #[test]
    fn claude_unrelated_lines_do_not_hide_the_answer() {
        // 真实 stdout 是与会话共享的流，前面可能混着别的事件行。
        let stdout = format!(
            "not json at all\n{}\n{}",
            serde_json::json!({ "type": "system", "subtype": "init" }),
            claude_frame(serde_json::json!([claude_row("sonnet", "claude-sonnet-5", "Sonnet 5", None)])),
        );

        let ClaudeAnswer::Models(models) = parse_claude_models(&stdout) else {
            panic!("无关行必须被跳过，不能挡住应答");
        };
        assert_eq!(models.len(), 1);
    }

    #[test]
    fn claude_unsupported_subtype_is_reported_separately() {
        let stdout = serde_json::json!({
            "type": "control_response",
            "response": {
                "subtype": "error",
                "request_id": CLAUDE_DISCOVERY_REQUEST_ID,
                "error": "Unsupported control request subtype: list_models",
            }
        })
        .to_string();

        match parse_claude_models(&stdout) {
            ClaudeAnswer::Unsupported(reason) => {
                assert!(reason.contains("list_models"), "原因要带上外部智能体自己的话");
            }
            _ => panic!("旧版外部智能体的「不支持」必须与「回答坏了」分开"),
        }
    }

    #[test]
    fn claude_missing_answer_is_unrecognised() {
        assert!(matches!(
            parse_claude_models(""),
            ClaudeAnswer::Unrecognized
        ));
        assert!(matches!(
            parse_claude_models(r#"{"type":"system","subtype":"init"}"#),
            ClaudeAnswer::Unrecognized
        ));
    }

    // ── 解析：codex ─────────────────────────────────────────────────

    fn codex_payload() -> &'static str {
        r#"{
            "models": [
                {
                    "slug": "gpt-5.6-sol",
                    "display_name": "GPT-5.6 Sol",
                    "visibility": "list",
                    "default_reasoning_level": "medium",
                    "supported_reasoning_levels": [
                        { "effort": "low", "description": "" },
                        { "effort": "medium", "description": "" },
                        { "effort": "xhigh", "description": "" }
                    ]
                },
                {
                    "slug": "gpt-5.6-internal",
                    "display_name": "Internal",
                    "visibility": "hide",
                    "supported_reasoning_levels": []
                },
                {
                    "slug": "gpt-5.6-luna",
                    "display_name": "",
                    "visibility": "list",
                    "supported_reasoning_levels": []
                }
            ]
        }"#
    }

    #[test]
    fn codex_hides_hidden_models_and_defaults_to_the_first_visible() {
        let models = parse_codex_models(codex_payload()).expect("正常 JSON 必须解析出来");

        assert_eq!(models.len(), 2, "visibility=hide 的不进清单");
        assert_eq!(models[0].id, "gpt-5.6-sol");
        assert_eq!(models[0].label, "GPT-5.6 Sol");
        assert!(models[0].is_default, "第一个可见项就是默认");
        assert_eq!(
            models[0].thinking_levels,
            vec![
                ThinkingLevel { value: "low".into(), label: "Low".into() },
                ThinkingLevel { value: "medium".into(), label: "Medium".into() },
                ThinkingLevel { value: "xhigh".into(), label: "Extra high".into() },
            ]
        );

        assert_eq!(models[1].id, "gpt-5.6-luna");
        assert_eq!(models[1].label, "gpt-5.6-luna", "没有 display_name 时回落到 slug");
        assert!(models[1].thinking_levels.is_empty());
        assert!(!models[1].is_default, "默认只能有一条");
    }

    #[test]
    fn codex_payload_without_models_is_not_an_answer() {
        assert!(parse_codex_models("{}").is_none());
        assert!(parse_codex_models("not json").is_none());
        assert_eq!(
            parse_codex_models(r#"{"models":[]}"#),
            Some(Vec::new()),
            "空清单要能区分出「解析成功但一条都没有」"
        );
    }

    // ── 进程与失败路径 ──────────────────────────────────────────────

    #[test]
    fn unknown_backend_is_unsupported() {
        let runtime = test_runtime();
        let result = runtime.block_on(list_external_agent_models(
            "acp".to_string(),
            "gemini".to_string(),
        ));
        assert!(!result.supported);
        assert!(result.models.is_empty());
    }

    #[test]
    fn uninstalled_program_is_unsupported() {
        let runtime = test_runtime();
        let result = runtime.block_on(list_external_agent_models(
            "claude".to_string(),
            "pai-definitely-not-a-real-binary-xyz".to_string(),
        ));
        assert!(!result.supported, "解析不到路径就是没装，不是错误");
        assert!(result.models.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn claude_stub_reply_is_read_off_the_child_stdout() {
        let dir = temp_dir("claude-ok");
        let frame = claude_frame(serde_json::json!([
            claude_row("sonnet", "claude-sonnet-5", "Sonnet 5", Some(vec!["low"])),
        ]));
        // 假程序忽略 stdin，直接吐一行应答。
        let script = stub_script(&dir, "claude.cmd", &format!("echo {frame}"));

        let runtime = test_runtime();
        let result = runtime.block_on(discover_claude_models(
            &script.display().to_string(),
            std::time::Duration::from_secs(10),
            &DiscoveryCliExecutor,
        ));

        assert!(result.supported, "应答正常时必须报支持");
        assert_eq!(result.models.len(), 1);
        assert_eq!(result.models[0].id, "claude-sonnet-5");
    }

    #[cfg(windows)]
    #[test]
    fn codex_nonzero_exit_is_unsupported_not_an_error() {
        let dir = temp_dir("codex-old");
        let script = stub_script(&dir, "codex.cmd", "echo unknown command debug >&2\nexit /b 1");

        let runtime = test_runtime();
        let result = runtime.block_on(discover_codex_models(
            &script.display().to_string(),
            std::time::Duration::from_secs(10),
            &DiscoveryCliExecutor,
        ));
        assert!(!result.supported, "老版本没有该子命令时按「不报清单」处理");
        assert!(result.models.is_empty());
    }

    /// 超时必须立刻刹住并连孙进程一起收掉。
    ///
    /// 两个断言缺一不可：`attached` 保证作业对象真挂上了（挂不上时「没剩进程」是白绿——
    /// 什么都没杀也报 0）；`leftover == Some(0)` 保证杀干净了（`None` 是查不出来，不算过）。
    #[cfg(windows)]
    #[test]
    fn slow_discovery_is_killed_with_its_whole_tree() {
        let dir = temp_dir("claude-slow");
        let script = stub_script(&dir, "claude.cmd", "ping -n 6 127.0.0.1 >nul");

        let runtime = test_runtime();
        let started = std::time::Instant::now();
        let result = runtime.block_on(discover_claude_models(
            &script.display().to_string(),
            std::time::Duration::from_millis(150),
            &DiscoveryCliExecutor,
        ));

        assert!(!result.supported, "超时不该报支持");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "超时必须立刻刹住，实际 {:?}",
            started.elapsed()
        );

        // 直接验收尸本身：留着孙进程就会在这里变红。
        let command = cli_command(&script, &[]);
        let outcome = runtime.block_on(run_discovery(
            command,
            None,
            std::time::Duration::from_millis(150),
            "claude-slow",
        ));
        assert!(outcome.timed_out);
        assert!(
            outcome.attached,
            "作业对象没挂上时，「没剩进程」说明不了任何事——本次只杀了直接子进程"
        );
        assert_eq!(
            outcome.leftover,
            Some(0),
            "超时收尸后作业里不许还剩进程；None 表示查不出来，同样不能算通过"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── acp 的模型清单 ──────────────────────────────────────────────

    /// 假 ACP 程序：只回答 `initialize` 与 `session/new`，问完就等人关 stdin。
    const FAKE_ACP_SOURCE: &str = r#"
import json
import sys

for line in sys.stdin:
    text = line.strip()
    if not text:
        continue
    message = json.loads(text)
    method = message.get("method")
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {}}
    elif method == "session/new":
        result = {
            "sessionId": "stub-session",
            "configOptions": [
                {
                    "id": "model",
                    "name": "Model",
                    "category": "model",
                    "type": "select",
                    "currentValue": "prov/m1",
                    "options": [
                        {"value": "prov/m1", "name": "Prov / M1"},
                        {"value": "prov/m2", "name": "Prov / M2"},
                    ],
                }
            ],
        }
    else:
        continue
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": message.get("id"), "result": result}) + "\n")
    sys.stdout.flush()
"#;

    /// 链路验收：模型清单只随 `session/new` 下发，所以发现必须真起一个会话去问。
    /// 直接喂一段 JSON 给解析函数证明不了这条链——中间起进程、发两帧、读应答都可能断。
    #[test]
    fn acp_model_discovery_reads_config_options_from_session_new() {
        let dir = temp_dir("acp-discover");
        let script = dir.join("fake_acp.py");
        std::fs::write(&script, FAKE_ACP_SOURCE).expect("写假 ACP");
        let cwd = dir.to_string_lossy().to_string();

        let runtime = test_runtime();
        let response = runtime
            .block_on(external_agent::acp::discover_session_config_options(
                "python",
                vec![script.to_string_lossy().to_string()],
                &cwd,
                std::time::Duration::from_secs(20),
            ))
            .expect("假 ACP 应当应答 session/new");

        let models = parse_acp_config_models(&response);
        assert_eq!(models.len(), 2, "两个模型都要被读出来");
        assert_eq!(models[0].id, "prov/m1");
        assert_eq!(models[0].label, "Prov / M1");
        assert!(models[0].is_default, "currentValue 指的那条才是默认");
        assert!(!models[1].is_default);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_acp_config_models_should_tolerate_unknown_shape() {        assert!(parse_acp_config_models(&serde_json::json!({})).is_empty());
        assert!(parse_acp_config_models(&serde_json::json!({ "configOptions": [] })).is_empty());
        assert!(
            parse_acp_config_models(&serde_json::json!({
                "configOptions": [{ "id": "mode", "category": "mode", "options": [{ "value": "x" }] }]
            }))
            .is_empty(),
            "没有 model 项时不该瞎猜出模型"
        );

        // 对端换过拼写不该让整个发现失效
        let snake = serde_json::json!({
            "config_options": [{
                "id": "model",
                "category": "model",
                "current_value": "a",
                "options": [
                    { "value": "a", "name": "A" },
                    { "value": "  ", "name": "空白要跳过" },
                ],
            }]
        });
        let models = parse_acp_config_models(&snake);
        assert_eq!(models.len(), 1, "空白 value 不算一个可选模型");
        assert!(models[0].is_default);
    }

    #[test]
    fn parse_acp_session_models_should_prefer_models_block_then_fall_back_to_config_options() {
        // 老牌 ACP 口径：顶层 models 块
        let models_block = serde_json::json!({
            "sessionId": "s1",
            "models": {
                "availableModels": [
                    { "modelId": "hermes/a", "name": "A" },
                    { "modelId": "hermes/b", "name": "B" }
                ],
                "currentModelId": "hermes/b"
            }
        });
        let models = parse_acp_session_models(&models_block);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "hermes/a");
        assert!(!models[0].is_default);
        assert!(models[1].is_default, "currentModelId 指的那条才是默认");

        // 新版口径：清单搬进 configOptions，models 块没了
        let config_options = serde_json::json!({
            "sessionId": "s1",
            "configOptions": [{
                "id": "model", "name": "Model", "category": "model", "type": "select",
                "currentValue": "kimi/k3",
                "options": [{ "value": "kimi/k3", "name": "K3" }]
            }]
        });
        let models = parse_acp_session_models(&config_options);
        assert_eq!(models.len(), 1);
        assert!(models[0].is_default);

        // 两种都没有：空，不是瞎猜
        assert!(parse_acp_session_models(&serde_json::json!({ "sessionId": "s1" })).is_empty());
    }

    #[test]
    fn parse_opencode_models_should_skip_the_json_block_after_each_id() {
        let output = "anthropic/claude-sonnet-4\n{\n  \"id\": \"claude-sonnet-4\",\n  \"providerID\": \"anthropic\",\n  \"name\": \"Claude Sonnet 4\"\n}\nopenai/gpt-5\n{\n  \"id\": \"gpt-5\",\n  \"providerID\": \"openai\"\n}\n";
        let models = parse_opencode_models(output);
        assert_eq!(models.len(), 2, "JSON 块里的行不能算模型：{models:?}");
        assert_eq!(models[0].id, "anthropic/claude-sonnet-4");
        assert_eq!(models[1].id, "openai/gpt-5");
    }

    #[test]
    fn parse_agy_models_should_take_id_and_label_per_line() {
        let output = "gemini-3-pro-preview\tGemini 3 Pro Preview\ngemini-2.5-pro\n\n提示行 不该算模型\n";
        let models = parse_agy_models(output);
        assert_eq!(models.len(), 2, "{models:?}");
        assert_eq!(models[0].id, "gemini-3-pro-preview");
        assert_eq!(models[0].label, "Gemini 3 Pro Preview");
        assert_eq!(models[1].id, "gemini-2.5-pro");
        assert_eq!(models[1].label, "gemini-2.5-pro", "只有一行值时标签用 id");
    }
}
