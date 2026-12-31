const SHELL_WORKSPACE_LEVEL_SYSTEM: &str = "system";
const SHELL_WORKSPACE_LEVEL_MAIN: &str = "main";
const SHELL_WORKSPACE_LEVEL_SECONDARY: &str = "secondary";
const SHELL_WORK_MODE_DIRECTORY: &str = "directory";
const SHELL_WORK_MODE_WORKTREE: &str = "worktree";
// 兼容旧值：旧 isolated / independent 统一迁移为 worktree
const SHELL_WORK_MODE_ISOLATED_WORKTREE: &str = "isolated_worktree";
const SHELL_WORK_MODE_INDEPENDENT_WORKTREE: &str = "independent_worktree";

const SHELL_WORKSPACE_ACCESS_APPROVAL: &str = "approval";
const SHELL_WORKSPACE_ACCESS_FULL_ACCESS: &str = "full_access";
const SHELL_WORKSPACE_ACCESS_READ_ONLY: &str = "read_only";

fn default_shell_workspace_level() -> String {
    SHELL_WORKSPACE_LEVEL_SECONDARY.to_string()
}

fn default_shell_workspace_access() -> String {
    SHELL_WORKSPACE_ACCESS_APPROVAL.to_string()
}

fn default_shell_work_mode() -> String {
    SHELL_WORK_MODE_DIRECTORY.to_string()
}

fn normalize_shell_workspace_access_text(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        SHELL_WORKSPACE_ACCESS_FULL_ACCESS => SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        SHELL_WORKSPACE_ACCESS_READ_ONLY => SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string(),
        _ => SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
    }
}

fn normalize_shell_work_mode_text(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        SHELL_WORK_MODE_WORKTREE | SHELL_WORK_MODE_ISOLATED_WORKTREE | SHELL_WORK_MODE_INDEPENDENT_WORKTREE => SHELL_WORK_MODE_WORKTREE.to_string(),
        _ => SHELL_WORK_MODE_DIRECTORY.to_string(),
    }
}

fn normalize_shell_work_branch_text(raw: &str) -> String {
    let mut value = raw.trim().to_string();
    loop {
        let trimmed = value.trim();
        if let Some(rest) = trimmed.strip_prefix('*') {
            value = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('+') {
            value = rest.trim().to_string();
            continue;
        }
        break;
    }
    value.trim().to_string()
}

fn shell_work_mode_requires_git_root(mode: &str) -> bool {
    normalize_shell_work_mode_text(mode) == SHELL_WORK_MODE_WORKTREE
}

#[cfg(test)]
mod shell_work_branch_tests {
    use super::*;

    #[test]
    fn normalize_shell_work_branch_text_should_strip_markers() {
        assert_eq!(
            normalize_shell_work_branch_text("+ feat/storage-event-sourcing"),
            "feat/storage-event-sourcing"
        );
        assert_eq!(
            normalize_shell_work_branch_text("* feat/storage-event-sourcing"),
            "feat/storage-event-sourcing"
        );
        assert_eq!(
            normalize_shell_work_branch_text("  +   feat/storage-event-sourcing  "),
            "feat/storage-event-sourcing"
        );
        assert_eq!(normalize_shell_work_branch_text(""), "");
        assert_eq!(
            normalize_shell_work_branch_text("feature/backend-tantivy"),
            "feature/backend-tantivy"
        );
    }
}

const CODEX_AUTH_MODE_READ_LOCAL: &str = "read_local";
const CODEX_AUTH_MODE_MANAGED_OAUTH: &str = "managed_oauth";
const CODEX_AUTH_MODE_CUSTOM_URL: &str = "custom_url";
const DEFAULT_CODEX_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
const MODEL_ROLE_EXPERT_API_CONFIG_ID: &str = "role:expert";
const MODEL_ROLE_QUICK_API_CONFIG_ID: &str = "role:quick";
/// 委托模型哨兵：人格配置为「跟随会话」时，委托线程使用发起方会话实际生效的模型。
const MODEL_ROLE_SESSION_API_CONFIG_ID: &str = "role:session";

fn default_codex_auth_mode() -> String {
    CODEX_AUTH_MODE_READ_LOCAL.to_string()
}

fn normalize_codex_auth_mode(value: &str) -> String {
    match value.trim() {
        CODEX_AUTH_MODE_MANAGED_OAUTH => CODEX_AUTH_MODE_MANAGED_OAUTH.to_string(),
        CODEX_AUTH_MODE_CUSTOM_URL => CODEX_AUTH_MODE_CUSTOM_URL.to_string(),
        _ => CODEX_AUTH_MODE_READ_LOCAL.to_string(),
    }
}

fn default_codex_originator() -> String {
    "codex-tui".to_string()
}

fn default_codex_local_auth_path() -> String {
    "~/.codex/auth.json".to_string()
}

fn default_reasoning_effort() -> String {
    "medium".to_string()
}

fn default_reasoning_efforts() -> Vec<String> {
    vec![default_reasoning_effort()]
}

/// 思考等级是这条模型配置下的列表：旧数据写的是单值字符串，新数据写数组。
fn deserialize_reasoning_efforts<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawReasoningEfforts {
        One(String),
        Many(Vec<String>),
    }
    let raw = Option::<RawReasoningEfforts>::deserialize(deserializer)?;
    Ok(match raw {
        None => Vec::new(),
        Some(RawReasoningEfforts::One(value)) => vec![value],
        Some(RawReasoningEfforts::Many(values)) => values,
    })
}

fn normalize_reasoning_effort(value: &str) -> String {
    // 思考等级是抽象值：供应商随时可能新增，这里只去空白，不改大小写、不映射未知值。
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("default") {
        "medium".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 思考等级的固定档位序：`none → low → medium → high → xhigh → max`。
///
/// 与前端 `sortReasoningEffortValues`（`src/features/config/utils/api-config-display.ts`）同源。
/// 这份序**只用于「等级失配时降到哪一档」的决策**，不构成白名单：等级仍是抽象值，
/// 未知等级照样透传、不拒绝，只是排在已知档位之后。
const REASONING_EFFORT_SORT_ORDER: [&str; 6] = [
    "none", "low", "medium", "high", "xhigh", "max",
];

/// codex 协议固定支持的思考等级。
const CODEX_REASONING_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// 该请求协议提供的全部思考等级。模型不再对未支持的等级报错，因此等级集合只由协议决定，
/// 模型配置里旧存的 `reasoningEfforts` 一律忽略（见 `expand_api_configs_from_providers`）。
///
/// 与前端 `reasoningEffortsForRequestFormat`（`src/features/config/utils/api-config-display.ts`）同源：
/// - codex 固定五档；
/// - 语音 / 嵌入 / 重排没有思考概念，固定只有 `medium` 一档占位；
/// - 其余协议给全量档位（不含已废弃的 `default` 与不再支持的 `minimal`）。
pub(crate) fn reasoning_efforts_for_request_format(format: RequestFormat) -> Vec<String> {
    match format {
        RequestFormat::Codex => CODEX_REASONING_EFFORTS
            .iter()
            .map(|value| value.to_string())
            .collect(),
        RequestFormat::OpenAITts
        | RequestFormat::OpenAIStt
        | RequestFormat::MimoAsr
        | RequestFormat::OpenAIEmbedding
        | RequestFormat::OpenAIRerank
        | RequestFormat::GeminiEmbedding => vec![default_reasoning_effort()],
        _ => REASONING_EFFORT_SORT_ORDER
            .iter()
            .map(|value| value.to_string())
            .collect(),
    }
}

fn reasoning_effort_sort_rank(value: &str) -> Option<usize> {
    REASONING_EFFORT_SORT_ORDER
        .iter()
        .position(|candidate| *candidate == value)
}

/// 按固定档位序排序，去空去重：已知档位按序在前，未知档位保持原有相对顺序排在后面。
fn sorted_reasoning_efforts(values: &[String]) -> Vec<String> {
    let mut unique = Vec::<String>::new();
    for raw in values {
        let value = normalize_reasoning_effort(raw);
        if value.is_empty() || unique.contains(&value) {
            continue;
        }
        unique.push(value);
    }
    // 稳定排序：未知档位的 key 全是 `Some(len)`，彼此相等，原顺序因此得以保留。
    unique.sort_by_key(|value| {
        reasoning_effort_sort_rank(value).unwrap_or(REASONING_EFFORT_SORT_ORDER.len())
    });
    unique
}

/// 一组等级里的「最低」一档。列表为空时走 `default_reasoning_efforts()` 兜底。
fn lowest_reasoning_effort(values: &[String]) -> String {
    sorted_reasoning_efforts(values)
        .into_iter()
        .next()
        .or_else(|| default_reasoning_efforts().into_iter().next())
        .unwrap_or_else(default_reasoning_effort)
}

/// 把 `供应商id::模型名::思考等级` 拆成三段。等级缺失（两段式，或第三段为空）时给 `None`。
fn split_api_config_id_reasoning_ref(
    raw_id: &str,
) -> Option<(String, String, Option<String>)> {
    let mut parts = raw_id.trim().splitn(3, "::");
    let provider_id = parts.next()?.trim().to_string();
    let model_name = parts.next()?.trim().to_string();
    if provider_id.is_empty() || model_name.is_empty() {
        return None;
    }
    let effort = parts
        .next()
        .map(normalize_reasoning_effort)
        .filter(|value| !value.is_empty());
    Some((provider_id, model_name, effort))
}

/// 引用里的思考等级失配时降级到该模型支持的最低档，**只动第三段**。
///
/// - 等级命中该模型的等级列表 → 原样返回，不做多余改写（防过度降级）。
/// - 等级不在列表里 → 换成最低档，引用仍然指向同一个供应商、同一个模型。
/// - 只有两段（`供应商::模型`）→ 补上 `medium`（集合里没有时退回最低档）。
/// - 供应商或模型不存在（端点集合里没有这个 `供应商::模型`）→ 原样返回：
///   等级对不上不算「模型不可用」，缺模型才算，这件事留给下游判据去说。
///
/// 只读 `api_configs`（已展开的端点集合），不反向改模型自己的 `reasoning_efforts`：
/// 等级列表是用户配置，引用是引用，不能因为某条引用失配就把档位从配置里删掉。
/// 引用第三段的思考等级落到端点集合的有效档位上：
/// - 命中集合 → 用规范化后的档位（`default` 在解析时已读成 `medium`）；
/// - 缺失（两段式旧引用）→ 读作 `medium`（旧默认档，集合里没有时退回最低档）；
/// - 未知档位 → 降到该集合的最低档。
fn resolve_reasoning_effort_for_reference(available: &[String], effort: Option<&str>) -> String {
    if let Some(current) = effort {
        if available.iter().any(|level| level == current) {
            return current.to_string();
        }
    } else if available.iter().any(|level| level == "medium") {
        return "medium".to_string();
    }
    lowest_reasoning_effort(available)
}

fn downgrade_api_config_id_reasoning_effort(app_config: &AppConfig, raw_id: &str) -> String {
    let Some((provider_id, model_name, effort)) = split_api_config_id_reasoning_ref(raw_id)
    else {
        return raw_id.to_string();
    };
    let mut available = Vec::<String>::new();
    for api in &app_config.api_configs {
        let Some((api_provider_id, api_model_name, api_effort)) = parse_api_endpoint_id(&api.id)
        else {
            continue;
        };
        if api_provider_id == provider_id && api_model_name == model_name {
            available.push(api_effort);
        }
    }
    if available.is_empty() {
        return raw_id.to_string();
    }
    let target = resolve_reasoning_effort_for_reference(&available, effort.as_deref());
    format!("{provider_id}::{model_name}::{target}")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellWorkspaceConfig {
    #[serde(default)]
    id: String,
    name: String,
    path: String,
    #[serde(default = "default_shell_workspace_level", alias = "role")]
    level: String,
    #[serde(default = "default_shell_workspace_access")]
    access: String,
    #[serde(default)]
    built_in: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpToolPolicy {
    tool_name: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpCachedTool {
    tool_name: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpServerConfig {
    id: String,
    /// 外部短 ID：MCP 域内全局单调递增，从 0 开始。
    #[serde(default)]
    short_id: Option<u64>,
    name: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    definition_json: String,
    #[serde(default)]
    oauth_capable: bool,
    #[serde(default)]
    has_oauth_token: bool,
    #[serde(default)]
    tool_policies: Vec<McpToolPolicy>,
    #[serde(default)]
    cached_tools: Vec<McpCachedTool>,
    /// MCP 握手时服务自述的 instructions：进程内内存态，随进程重启清空。
    /// 只用于界面展示「这是什么服务」；为空就表示没有可展示的介绍，前端应回落到地址/命令。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    instructions: String,
    #[serde(default)]
    last_status: String,
    #[serde(default)]
    last_error: String,
    #[serde(default)]
    updated_at: String,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            short_id: None,
            name: String::new(),
            enabled: true,
            definition_json: String::new(),
            oauth_capable: false,
            has_oauth_token: false,
            tool_policies: Vec::new(),
            cached_tools: Vec::new(),
            instructions: String::new(),
            last_status: String::new(),
            last_error: String::new(),
            updated_at: String::new(),
        }
    }
}

fn default_mcp_servers() -> Vec<McpServerConfig> {
    Vec::new()
}

// ==================== 搜索引擎配置 ====================

/// 单个搜索引擎的配置项，`id` 与内置引擎表一一对应（exa / parallel / firecrawl / tavily / deepseek）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchEngineConfig {
    id: String,
    /// 多条密钥按数组顺序轮换；空数组表示没填（只有免密钥引擎能用）。
    #[serde(default)]
    api_keys: Vec<String>,
    /// 旧配置里的单值密钥，只读兼容：`normalize_search_engines` 把它并入 `api_keys` 首项后置空。
    /// 保留这个字段是为了老配置文件直接反序列化就能升级，不需要自定义 Deserialize。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
}

/// 搜索调度模式：自动多源随机（Auto），或锁定某个填了密钥的引擎（Fixed）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum SearchMode {
    Auto,
    Fixed { engine_id: String },
}

impl Default for SearchMode {
    fn default() -> Self {
        Self::Auto
    }
}

fn default_search_mode() -> SearchMode {
    SearchMode::Auto
}

/// 五个内置引擎的初始配置。默认都没有密钥：exa / parallel / tavily 免密钥可用，
/// firecrawl 的免密钥调用实测已被服务端关闭（返回 isError: 需要 API key），
/// DeepSeek 必须填密钥且按次计费；这两家填了密钥才进入候选。
fn default_search_engines() -> Vec<SearchEngineConfig> {
    vec![
        SearchEngineConfig { id: "exa".to_string(), api_keys: Vec::new(), api_key: None },
        SearchEngineConfig { id: "parallel".to_string(), api_keys: Vec::new(), api_key: None },
        SearchEngineConfig { id: "firecrawl".to_string(), api_keys: Vec::new(), api_key: None },
        SearchEngineConfig { id: "tavily".to_string(), api_keys: Vec::new(), api_key: None },
        SearchEngineConfig { id: "deepseek".to_string(), api_keys: Vec::new(), api_key: None },
    ]
}

fn default_permission_mode() -> String {
    "blacklist".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentPermissionControl {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_permission_mode")]
    mode: String,
    #[serde(default)]
    builtin_tool_names: Vec<String>,
    #[serde(default)]
    skill_names: Vec<String>,
    #[serde(default)]
    mcp_tool_names: Vec<String>,
}

impl Default for AgentPermissionControl {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: default_permission_mode(),
            builtin_tool_names: Vec::new(),
            skill_names: Vec::new(),
            mcp_tool_names: Vec::new(),
        }
    }
}

fn whitelist_permission_control(
    builtin_tool_names: &[&str],
    skill_names: &[&str],
) -> AgentPermissionControl {
    AgentPermissionControl {
        enabled: true,
        mode: "whitelist".to_string(),
        builtin_tool_names: builtin_tool_names
            .iter()
            .map(|name| (*name).to_string())
            .collect(),
        skill_names: skill_names
            .iter()
            .map(|name| (*name).to_string())
            .collect(),
        mcp_tool_names: Vec::new(),
    }
}

fn explorer_permission_control() -> AgentPermissionControl {
    whitelist_permission_control(
        &["read", "read_media", "exec", "fetch", "websearch"],
        &["agents-md-setup", "memory-generation"],
    )
}

/// explore 是只读探索：不给任何技能。
///
/// 不能复用 `explorer_permission_control`——那份的技能段带着 `agents-md-setup`
/// （职责就是生成 / 更新工作区的 AGENTS.md）与 `memory-generation`（写记忆），
/// 与 explore 提示词里「不得创建、修改、删除或移动任何文件」直接冲突，
/// 等于在禁止写文件的同时递过去一把能写文件的钥匙。
/// `exec` 留在工具白名单里是探索所必需的（本机没有独立的 rg / glob / git 工具），
/// 写盘与 git 写操作靠提示词约束。
fn explore_permission_control() -> AgentPermissionControl {
    whitelist_permission_control(
        &["read", "read_media", "exec", "fetch", "websearch"],
        &[],
    )
}

fn reviewer_permission_control() -> AgentPermissionControl {
    whitelist_permission_control(
        &["read", "read_media", "fetch", "websearch", "exec"],
        &["code-review", "memory-generation"],
    )
}

fn support_permission_control() -> AgentPermissionControl {
    whitelist_permission_control(
        &[
            "read",
            "read_media",
            "fetch",
            "websearch",
            "meme",
            "image_generate",
            "image_edit",
            "image_to_video",
        ],
        &["memory-generation"],
    )
}


fn default_global_scope() -> String {
    "global".to_string()
}

/// 保存配置的结果：归一化后的配置本体。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveConfigOutput {
    config: AppConfig,
}

/// 角色哨兵（role:expert / role:quick / role:session）。
/// 哨兵只允许出现在「配置层的角色绑定」（人格委托模型等）里，
/// 绝不允许落进会话模型字段：落进去就等于把会话钉死在一个角色上。
fn is_model_role_api_config_id(api_config_id: &str) -> bool {
    matches!(
        api_config_id.trim(),
        MODEL_ROLE_EXPERT_API_CONFIG_ID
            | MODEL_ROLE_QUICK_API_CONFIG_ID
            | MODEL_ROLE_SESSION_API_CONFIG_ID
    )
}

fn resolve_model_role_api_config_id(app_config: &AppConfig, api_config_id: &str) -> Option<String> {
    let api_config_id = api_config_id.trim();
    match api_config_id {
        MODEL_ROLE_EXPERT_API_CONFIG_ID => {
            let expert_id = app_config.expert_api_config_id.trim();
            (!expert_id.is_empty()).then(|| expert_id.to_string())
        }
        MODEL_ROLE_QUICK_API_CONFIG_ID => app_config
            .tool_review_api_config_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
        _ if !api_config_id.is_empty() => Some(api_config_id.to_string()),
        _ => None,
    }
}

fn normalize_agent_child_ids(values: &[String], self_id: &str) -> Vec<String> {
    let self_id = self_id.trim();
    let mut out = Vec::<String>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed == self_id {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn child_edge_path_exists(
    adjacency: &std::collections::BTreeMap<String, Vec<String>>,
    start_id: &str,
    target_id: &str,
    skip_edge: Option<(&str, &str)>,
) -> bool {
    let start_id = start_id.trim();
    let target_id = target_id.trim();
    if start_id.is_empty() || target_id.is_empty() {
        return false;
    }
    let mut stack = vec![start_id.to_string()];
    let mut seen = std::collections::HashSet::<String>::new();
    while let Some(current_id) = stack.pop() {
        if current_id == target_id {
            return true;
        }
        if !seen.insert(current_id.clone()) {
            continue;
        }
        let Some(children) = adjacency.get(&current_id) else {
            continue;
        };
        for child_id in children.iter().rev() {
            if let Some((skip_parent, skip_child)) = skip_edge {
                if current_id == skip_parent && child_id == skip_child {
                    continue;
                }
            }
            stack.push(child_id.clone());
        }
    }
    false
}

/// 去掉会成环的直接下级边，返回被移除的 `(父 id, 子 id)`。
fn remove_cyclic_child_edges(
    children_by_parent: &mut std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<(String, String)> {
    let parent_ids = children_by_parent.keys().cloned().collect::<Vec<_>>();
    let mut removed = Vec::<(String, String)>::new();

    for parent_id in parent_ids {
        let children = children_by_parent.get(&parent_id).cloned().unwrap_or_default();
        let mut retained = Vec::<String>::new();
        for child_id in children {
            if child_edge_path_exists(
                children_by_parent,
                &child_id,
                &parent_id,
                Some((&parent_id, &child_id)),
            ) {
                removed.push((parent_id.clone(), child_id));
            } else {
                retained.push(child_id);
            }
        }
        children_by_parent.insert(parent_id, retained);
    }

    removed
}

/// 子智能体的委托模型配置：只有子智能体读取；普通智能体上残留的旧配置不再生效。
/// 只认 `apiConfigIds`，不合并旧的 `apiConfigId`。
fn agent_delegate_api_config_ids(agent: &AgentProfile) -> Vec<String> {
    if !agent.is_subagent {
        return Vec::new();
    }
    let mut out = Vec::<String>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for raw in &agent.api_config_ids {
        let api_id = raw.trim();
        if api_id.is_empty() {
            continue;
        }
        if seen.insert(api_id.to_ascii_lowercase()) {
            out.push(api_id.to_string());
        }
    }
    out
}

fn agent_api_config_ids(agent: &AgentProfile) -> Vec<String> {
    let mut ids = agent_delegate_api_config_ids(agent);
    // 子智能体未显式指定模型时，回退到默认「专家」模型角色。
    // 普通智能体不读取人格模型字段，同样落到默认「专家」模型角色。
    if ids.is_empty() {
        ids.push(MODEL_ROLE_EXPERT_API_CONFIG_ID.to_string());
    }
    ids
}

fn agent_primary_api_config_id(agent: &AgentProfile) -> String {
    agent_api_config_ids(agent)
        .into_iter()
        .next()
        .unwrap_or_default()
}

fn resolve_chat_api_config_id(
    app_config: &AppConfig,
    raw_api_config_id: &str,
) -> Option<String> {
    let resolved_id = resolve_model_role_api_config_id(app_config, raw_api_config_id)?;
    // 思考等级可能已经不在该模型的等级列表里（例如配置被改过、或引用来自旧版本）：
    // 先降到最低档再判可用性。等级失配不算「模型不可用」，只有供应商或模型整个不存在才算，
    // 那种情况降级函数原样返回，下面的匹配照样会失败。
    let resolved_id = downgrade_api_config_id_reasoning_effort(app_config, &resolved_id);
    app_config
        .api_configs
        .iter()
        .any(|api| api.id == resolved_id && is_text_chat_api(api))
        .then_some(resolved_id)
}

fn agent_primary_chat_api_config_id(
    app_config: &AppConfig,
    agent: &AgentProfile,
) -> Option<String> {
    resolve_chat_api_config_id(app_config, &agent_primary_api_config_id(agent))
        .or_else(|| resolve_chat_api_config_id(app_config, MODEL_ROLE_EXPERT_API_CONFIG_ID))
        .or_else(|| {
            app_config
                .api_configs
                .iter()
                .find(|api| is_text_chat_api(api))
                .map(|api| api.id.clone())
        })
}

fn effective_chat_api_config_ids(
    app_config: &AppConfig,
    raw_ids: Vec<String>,
    failure_fallback_enabled: bool,
) -> Vec<String> {
    let raw_ids = if failure_fallback_enabled {
        raw_ids
    } else {
        raw_ids.into_iter().take(1).collect()
    };
    let mut out = Vec::<String>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for raw_id in raw_ids {
        let Some(resolved_id) = resolve_chat_api_config_id(app_config, &raw_id) else {
            continue;
        };
        if seen.insert(resolved_id.clone()) {
            out.push(resolved_id);
        }
    }
    out
}

fn agent_effective_chat_api_config_ids(
    app_config: &AppConfig,
    agent: &AgentProfile,
) -> Vec<String> {
    effective_chat_api_config_ids(
        app_config,
        agent_api_config_ids(agent),
        agent_model_failure_fallback_enabled(agent),
    )
}

/// 目标人格是否配置「跟随会话」委托模型：
/// 显式 role:session 哨兵、未配置任何委托模型（默认跟随会话），
/// 以及存量的 role:expert —— 专家模型已改为隐形兜底，委托不再直接指向它，
/// 按「跟随会话」解释才不会让委托落在一个用户已经看不见的模型上。
fn agent_follows_session_delegate_model(agent: &AgentProfile) -> bool {
    let ids = agent_delegate_api_config_ids(agent);
    match ids.first().map(|value| value.trim()) {
        Some(MODEL_ROLE_SESSION_API_CONFIG_ID) => true,
        Some(MODEL_ROLE_EXPERT_API_CONFIG_ID) => true,
        // 未配置委托模型时默认跟随会话
        None => true,
        _ => false,
    }
}

/// 解析「跟随会话」委托模型：优先用发起方会话的当前生效模型，其次全局兜底。
/// 兜底终点是「专家模型 → 第一个可用聊天文本模型」，不再只依赖专家模型。
fn resolve_follow_session_delegate_api_config(
    app_config: &AppConfig,
    source_conversation_preferred_api_config_id: Option<&str>,
) -> Option<String> {
    resolve_concrete_chat_model(app_config, source_conversation_preferred_api_config_id)
        .or_else(|| expert_chat_model(app_config))
        .or_else(|| first_available_chat_model(app_config))
}

// 请求失败自动切换下一个模型的机制已禁用：候选模型恒只取第一个，不再降级。
fn agent_model_failure_fallback_enabled(_agent: &AgentProfile) -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiModelConfig {
    /// 模型名（API 侧真实模型标识）。模型没有 id：它自己就是身份，配置文件里也用它做键。
    model: String,
    /// 外部短 ID：api_config 域（模型配置域），跨供应商全局唯一。
    /// 必须挂在这里而不是派生的 `ApiConfig` 上——端点是每次读配置时展开的，号落不了盘。
    #[serde(default)]
    short_id: Option<u64>,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    deprecated: bool,
    #[serde(default = "default_false")]
    enable_image: bool,
    #[serde(default = "default_false")]
    enable_audio: bool,
    #[serde(default = "default_false")]
    enable_video: bool,
    #[serde(default = "default_true")]
    enable_tools: bool,
    #[serde(
        default = "default_reasoning_efforts",
        alias = "reasoningEffort",
        deserialize_with = "deserialize_reasoning_efforts"
    )]
    reasoning_efforts: Vec<String>,
    #[serde(default = "default_api_temperature")]
    temperature: f64,
    #[serde(default = "default_false")]
    custom_temperature_enabled: bool,
    #[serde(default = "default_context_window_tokens")]
    context_window_tokens: u32,
    #[serde(default = "default_max_output_tokens")]
    max_output_tokens: u32,
    #[serde(default = "default_false")]
    custom_max_output_tokens_enabled: bool,
}

impl Default for ApiModelConfig {
    fn default() -> Self {
        Self {
            model: "gpt-4o-mini".to_string(),
            short_id: None,
            display_name: String::new(),
            deprecated: false,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            reasoning_efforts: default_reasoning_efforts(),
            temperature: default_api_temperature(),
            custom_temperature_enabled: false,
            context_window_tokens: default_context_window_tokens(),
            max_output_tokens: default_max_output_tokens(),
            custom_max_output_tokens_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiProviderConfig {
    id: String,
    /// 外部短 ID：api_provider 域，界面与 team_model 共用同一套标识。
    #[serde(default)]
    short_id: Option<u64>,
    name: String,
    #[serde(default)]
    deprecated: bool,
    #[serde(default = "default_request_format")]
    request_format: RequestFormat,
    #[serde(default = "default_true")]
    allow_concurrent_requests: bool,
    #[serde(default)]
    max_concurrent_requests: Option<u32>,
    #[serde(default = "default_true")]
    enable_text: bool,
    #[serde(default = "default_false")]
    enable_image: bool,
    #[serde(default = "default_false")]
    enable_audio: bool,
    #[serde(default = "default_false")]
    enable_video: bool,
    #[serde(default = "default_true")]
    enable_tools: bool,
    base_url: String,
    #[serde(default)]
    login_provider: String,
    #[serde(default = "default_codex_auth_mode")]
    codex_auth_mode: String,
    #[serde(default = "default_codex_local_auth_path")]
    codex_local_auth_path: String,
    #[serde(default)]
    codex_custom_url: Option<String>,
    #[serde(default)]
    codex_custom_api_key: Option<String>,
    #[serde(default = "default_codex_originator")]
    codex_originator: String,
    #[serde(default)]
    codex_residency_requirement: Option<String>,
    #[serde(default)]
    api_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    key_cursor: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cached_model_options: Vec<String>,
    #[serde(default)]
    models: Vec<ApiModelConfig>,
    #[serde(default = "default_failure_retry_count")]
    failure_retry_count: u32,
    /// 供应商要伪装的客户端预设 id；空值/None 表示用默认 P-ai User-Agent。
    #[serde(default)]
    client_user_agent: Option<String>,
}

impl Default for ApiProviderConfig {
    fn default() -> Self {
        Self {
            id: "default-provider-openai".to_string(),
            short_id: None,
            name: "Default OpenAI".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: true,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: Vec::new(),
            key_cursor: 0,
            cached_model_options: vec!["gpt-4o-mini".to_string()],
            models: vec![ApiModelConfig::default()],
            failure_retry_count: default_failure_retry_count(),
            client_user_agent: None,
        }
    }
}

fn default_api_providers() -> Vec<ApiProviderConfig> {
    vec![ApiProviderConfig::default()]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiConfig {
    id: String,
    /// 外部短 ID：模型配置域内全局单调递增，从 0 开始。
    #[serde(default)]
    short_id: Option<u64>,
    name: String,
    #[serde(default = "default_request_format")]
    request_format: RequestFormat,
    #[serde(default = "default_true")]
    allow_concurrent_requests: bool,
    #[serde(default)]
    max_concurrent_requests: Option<u32>,
    #[serde(default = "default_true")]
    enable_text: bool,
    #[serde(default = "default_false")]
    enable_image: bool,
    #[serde(default = "default_false")]
    enable_audio: bool,
    #[serde(default = "default_false")]
    enable_video: bool,
    #[serde(default = "default_true")]
    enable_tools: bool,
    base_url: String,
    api_key: String,
    #[serde(default = "default_codex_auth_mode")]
    codex_auth_mode: String,
    #[serde(default = "default_codex_local_auth_path")]
    codex_local_auth_path: String,
    #[serde(default)]
    codex_custom_url: Option<String>,
    #[serde(default)]
    codex_custom_api_key: Option<String>,
    #[serde(default = "default_codex_originator")]
    codex_originator: String,
    #[serde(default)]
    codex_residency_requirement: Option<String>,
    model: String,
    #[serde(default = "default_reasoning_effort")]
    reasoning_effort: String,
    #[serde(default = "default_api_temperature")]
    temperature: f64,
    #[serde(default = "default_false")]
    custom_temperature_enabled: bool,
    #[serde(default = "default_context_window_tokens")]
    context_window_tokens: u32,
    #[serde(default = "default_max_output_tokens")]
    max_output_tokens: u32,
    #[serde(default = "default_false")]
    custom_max_output_tokens_enabled: bool,
    #[serde(default = "default_failure_retry_count")]
    failure_retry_count: u32,
}

fn default_true() -> bool {
    true
}

/// 运行态零值既不下发也不写盘：缺省即 0，读侧与前端都按「没有这个键」兜底成 0。
fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn default_record_hotkey() -> String {
    "CapsLock".to_string()
}

fn default_min_record_seconds() -> u32 {
    1
}

fn default_max_record_seconds() -> u32 {
    60
}

fn default_tool_max_iterations() -> u32 {
    10
}

fn default_llm_round_log_capacity() -> u32 {
    3
}

fn default_failure_retry_count() -> u32 {
    5
}

fn default_provider_non_stream_base_urls() -> Vec<String> {
    Vec::new()
}

fn default_record_background_wake_enabled() -> bool {
    false
}

fn default_message_notification_enabled() -> bool {
    true
}

fn default_message_notification_sound_enabled() -> bool {
    false
}

fn default_desktop_operation_notice_enabled() -> bool {
    true
}

fn default_desktop_operate_enabled() -> bool {
    false
}

fn default_ui_language() -> String {
    "zh-CN".to_string()
}

fn default_ui_font() -> String {
    "auto".to_string()
}

fn default_code_font() -> String {
    "auto".to_string()
}

fn default_web_access_port() -> u16 {
    8429
}

fn default_web_access_enabled() -> bool {
    true
}

fn default_web_access_password() -> String {
    String::new()
}

fn generate_web_access_password() -> String {
    let raw = Uuid::new_v4().simple().to_string().to_uppercase();
    format!("{}-{}", &raw[0..4], &raw[4..8])
}

fn normalize_web_access_password(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return generate_web_access_password();
    }
    trimmed.chars().take(64).collect::<String>()
}

fn normalize_web_access_port(value: u16) -> u16 {
    if (1024..=65535).contains(&value) {
        value
    } else {
        default_web_access_port()
    }
}

fn default_github_update_method() -> String {
    "auto".to_string()
}

fn normalize_github_update_method(value: &str) -> String {
    match value.trim() {
        "direct" | "proxy" => value.trim().to_string(),
        _ => default_github_update_method(),
    }
}

fn default_skipped_github_update_version() -> String {
    String::new()
}

fn normalize_skipped_github_update_version(value: &str) -> String {
    value.trim().to_string()
}

/** 字体配置归一化：空值回落 auto，超长截断；auto 或合法字体名原样保留。 */
fn normalize_ui_font(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return default_ui_font();
    }
    trimmed.chars().take(128).collect::<String>()
}

fn default_terminal_shell_kind() -> String {
    "auto".to_string()
}

fn default_simple_setup_mode() -> bool {
    false
}

fn default_api_temperature() -> f64 {
    1.0
}

fn default_context_window_tokens() -> u32 {
    128_000
}

fn default_codex_context_window_tokens() -> u32 {
    272_000
}

fn codex_context_window_tokens_for_model(model_id: &str) -> u32 {
    match model_id.trim().to_ascii_lowercase().as_str() {
        // codex 后端实际输入预算统一 272K（对齐 opencode/cline 实测口径），
        // 不采用官方目录宣称的 1.05M。
        "gpt-6-astra"
        | "gpt-6-sol"
        | "gpt-6-luna"
        | "gpt-5.6-sol"
        | "gpt-5.6-terra"
        | "gpt-5.6-luna"
        | "gpt-5.5"
        | "gpt-5.4"
        | "gpt-5.4-mini"
        | "gpt-5.3-codex" => 272_000,
        "gpt-5.3-codex-spark" => 131_072,
        _ => default_codex_context_window_tokens(),
    }
}

fn default_max_output_tokens() -> u32 {
    4_096
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            id: "default-openai".to_string(),
            short_id: None,
            name: "Default OpenAI".to_string(),
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: true,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            model: "gpt-4o-mini".to_string(),
            reasoning_effort: default_reasoning_effort(),
            temperature: default_api_temperature(),
            custom_temperature_enabled: false,
            context_window_tokens: default_context_window_tokens(),
            max_output_tokens: default_max_output_tokens(),
            custom_max_output_tokens_enabled: false,
            failure_retry_count: default_failure_retry_count(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RemoteImPlatform {
    Feishu,
    Dingtalk,
    #[serde(rename = "onebot_v11", alias = "napcat")]
    OnebotV11,
    #[serde(rename = "weixin_oc")]
    WeixinOc,
    #[serde(rename = "qq_official")]
    QqOfficial,
}

impl RemoteImPlatform {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Feishu => "feishu",
            Self::Dingtalk => "dingtalk",
            Self::OnebotV11 => "onebot_v11",
            Self::WeixinOc => "weixin_oc",
            Self::QqOfficial => "qq_official",
        }
    }
}

impl<'de> serde::Deserialize<'de> for RemoteImPlatform {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        let normalized = raw.trim().to_ascii_lowercase();
        let platform = match normalized.as_str() {
            "feishu" => Self::Feishu,
            "dingtalk" => Self::Dingtalk,
            "onebot_v11" | "napcat" => Self::OnebotV11,
            "weixin_oc" => Self::WeixinOc,
            "qq_official" => Self::QqOfficial,
            _ => {
                runtime_log_warn(format!(
                    "[RemoteImPlatform反序列化] 收到未知平台值: '{}' (规范化后: '{}'), 回退到OnebotV11",
                    raw, normalized
                ));
                Self::OnebotV11
            }
        };
        Ok(platform)
    }
}

fn default_remote_im_channel_receive_files() -> bool {
    true
}

/// 按权限从小到大排序，取场景上限与对象授权中较小的一项。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "Value")]
enum QqToolAccess {
    Off,
    #[default]
    Read,
    Manage,
}

impl From<Value> for QqToolAccess {
    fn from(value: Value) -> Self {
        // 缺省为 Read；显式无效的权限不能变成查询或管理授权。
        match value.as_str() {
            Some("read") => Self::Read,
            Some("manage") => Self::Manage,
            _ => Self::Off,
        }
    }
}

/// 缺省才用「提及」。显式配置的模式无法识别时，不能借场景默认扩大唤醒范围。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "Value")]
enum QqActivationMode {
    #[default]
    Mention,
    Always,
    Keyword,
    Never,
}

impl From<Value> for QqActivationMode {
    fn from(value: Value) -> Self {
        let mode = value.as_str().unwrap_or_default().trim();
        match mode.to_ascii_lowercase().as_str() {
            "mention" => Self::Mention,
            "always" => Self::Always,
            "keyword" => Self::Keyword,
            _ => Self::Never,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "Value")]
enum QqResponseStrategy {
    #[default]
    SmartJudge,
    AlwaysReply,
}

impl From<Value> for QqResponseStrategy {
    fn from(value: Value) -> Self {
        match value.as_str().map(str::trim) {
            Some(mode) if mode.eq_ignore_ascii_case("always_reply") => Self::AlwaysReply,
            _ => Self::SmartJudge,
        }
    }
}

/// 只决定已获准的远程消息由谁回答，不改变唤醒条件或权限。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "Value")]
enum QqReplyMode {
    #[default]
    Delegate,
    Direct,
}

impl From<Value> for QqReplyMode {
    fn from(value: Value) -> Self {
        match value.as_str() {
            Some("direct") => Self::Direct,
            _ => Self::Delegate,
        }
    }
}

/// 各场景独立按本地 RemoteImContact.id 索引。未指定的值不授予任何新权限。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct QqContactOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_mode: Option<QqReplyMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_guidance: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    board_ids: Vec<String>,
    /// 已授权子频道中，允许无点名新帖首答的子集。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    every_thread_board_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_access: Option<QqToolAccess>,
    #[serde(skip_serializing_if = "Option::is_none")]
    activation_mode: Option<QqActivationMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    activation_keywords: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_strategy: Option<QqResponseStrategy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    allow_send_files: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct QqPrivateSettings {
    enabled: bool,
    agent_id: String,
    response_guidance: String,
    merge_messages: bool,
    /// 仅为上限，不替联系人打开文件发送权限。
    allow_send_files: bool,
    contacts: std::collections::BTreeMap<String, QqContactOverride>,
}

impl Default for QqPrivateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            agent_id: String::new(),
            response_guidance: String::new(),
            merge_messages: true,
            allow_send_files: true,
            contacts: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct QqGroupSettings {
    reply_mode: QqReplyMode,
    enabled: bool,
    agent_id: String,
    response_guidance: String,
    activation_mode: QqActivationMode,
    activation_keywords: Vec<String>,
    response_strategy: QqResponseStrategy,
    behavior: RemoteImChannelBehaviorSettings,
    allow_send_files: bool,
    tool_access: QqToolAccess,
    contacts: std::collections::BTreeMap<String, QqContactOverride>,
}

impl Default for QqGroupSettings {
    fn default() -> Self {
        Self {
            reply_mode: QqReplyMode::default(),
            enabled: true,
            agent_id: String::new(),
            response_guidance: String::new(),
            activation_mode: QqActivationMode::default(),
            activation_keywords: Vec::new(),
            response_strategy: QqResponseStrategy::default(),
            behavior: RemoteImChannelBehaviorSettings::default(),
            allow_send_files: true,
            tool_access: QqToolAccess::Read,
            contacts: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct QqGuildSettings {
    reply_mode: QqReplyMode,
    enabled: bool,
    agent_id: String,
    response_guidance: String,
    tool_access: QqToolAccess,
    contacts: std::collections::BTreeMap<String, QqContactOverride>,
}

impl Default for QqGuildSettings {
    fn default() -> Self {
        Self {
            reply_mode: QqReplyMode::default(),
            enabled: true,
            agent_id: String::new(),
            response_guidance: String::new(),
            tool_access: QqToolAccess::Read,
            contacts: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct QqSceneSettings {
    private: QqPrivateSettings,
    group: QqGroupSettings,
    guild: QqGuildSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImChannelConfig {
    id: String,
    /// 外部短 ID：远程渠道域内全局单调递增，从 0 开始。
    #[serde(default)]
    short_id: Option<u64>,
    name: String,
    platform: RemoteImPlatform,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    credentials: Value,
    #[serde(default = "default_remote_im_channel_receive_files")]
    receive_files: bool,
    #[serde(default)]
    streaming_send: bool,
    #[serde(default)]
    show_tool_calls: bool,
    #[serde(default)]
    filter_markdown: bool,
    #[serde(default)]
    allow_send_files: bool,
    #[serde(default)]
    behavior_settings: RemoteImChannelBehaviorSettings,
    #[serde(default)]
    qq_scenes: QqSceneSettings,
}

impl Default for RemoteImChannelConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            short_id: None,
            name: String::new(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: Value::Null,
            receive_files: default_remote_im_channel_receive_files(),
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
            qq_scenes: QqSceneSettings::default(),
        }
    }
}

fn default_remote_im_channels() -> Vec<RemoteImChannelConfig> {
    Vec::new()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
struct OpenMcpConfig {
    enabled: bool,
}

/// 自动探测到的 Python 解释器：`attempted` 表示已经探过一次（无论成败都不再重复探）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
struct PythonExecutorDetectedConfig {
    attempted: bool,
    path: String,
    leading_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppConfig {
    #[serde(default)]
    redaction: pai_redaction::Config,
    hotkey: String,
    #[serde(default = "default_ui_language")]
    ui_language: String,
    #[serde(default = "default_ui_font")]
    ui_font: String,
    #[serde(default = "default_code_font")]
    code_font: String,
    #[serde(default = "default_web_access_port")]
    web_access_port: u16,
    #[serde(default = "default_web_access_enabled")]
    web_access_enabled: bool,
    #[serde(default = "default_web_access_password")]
    web_access_password: String,
    #[serde(default)]
    open_mcp: OpenMcpConfig,
    #[serde(default = "default_github_update_method")]
    github_update_method: String,
    #[serde(default = "default_skipped_github_update_version")]
    skipped_github_update_version: String,
    #[serde(default = "default_record_hotkey")]
    record_hotkey: String,
    #[serde(default = "default_record_background_wake_enabled")]
    record_background_wake_enabled: bool,
    #[serde(default = "default_min_record_seconds")]
    min_record_seconds: u32,
    #[serde(default = "default_max_record_seconds")]
    max_record_seconds: u32,
    #[serde(default = "default_tool_max_iterations")]
    tool_max_iterations: u32,
    #[serde(default = "default_llm_round_log_capacity")]
    llm_round_log_capacity: u32,
    #[serde(default = "default_message_notification_enabled")]
    message_notification_enabled: bool,
    #[serde(default = "default_message_notification_sound_enabled")]
    message_notification_sound_enabled: bool,
    #[serde(default = "default_desktop_operation_notice_enabled")]
    desktop_operation_notice_enabled: bool,
    #[serde(default = "default_desktop_operate_enabled")]
    desktop_operate_enabled: bool,
    #[serde(default, alias = "chatApiConfigId")]
    expert_api_config_id: String,
    #[serde(default)]
    vision_api_config_id: Option<String>,
    #[serde(default)]
    tool_review_api_config_id: Option<String>,
    #[serde(default)]
    stt_api_config_id: Option<String>,
    #[serde(default)]
    image_generation_model_id: Option<String>,
    #[serde(default)]
    image_to_video_model_id: Option<String>,
    #[serde(default)]
    stt_auto_send: bool,
    #[serde(default = "default_terminal_shell_kind")]
    terminal_shell_kind: String,
    /// Python 执行器路径：空串 = 使用自动探测结果；非空 = 用户手填的 python.exe 路径。
    #[serde(default)]
    python_executor_path: String,
    /// 自动探测结果（后端维护）：只探测一次并记下来，之后启动与保存都不再重复探测。
    #[serde(default)]
    python_executor_detected: PythonExecutorDetectedConfig,
    #[serde(default = "default_simple_setup_mode")]
    simple_setup_mode: bool,
    /// 已完成首次启动引导页的稳定 id 列表。
    #[serde(default)]
    onboarding_completed_pages: Vec<String>,
    #[serde(default)]
    shell_workspaces: Vec<ShellWorkspaceConfig>,
    /// 运行态：MCP 定义与策略的真身在 workspace 的 `mcp/servers/`、`mcp/policies/`，
    /// 这一份是旧版内嵌列表，运行时不读，也不写盘。
    #[serde(default = "default_mcp_servers", skip_serializing_if = "Vec::is_empty")]
    mcp_servers: Vec<McpServerConfig>,
    #[serde(default = "default_remote_im_channels")]
    remote_im_channels: Vec<RemoteImChannelConfig>,
    #[serde(default = "default_search_engines")]
    search_engines: Vec<SearchEngineConfig>,
    #[serde(default = "default_search_mode")]
    search_mode: SearchMode,
    #[serde(default = "default_provider_non_stream_base_urls")]
    provider_non_stream_base_urls: Vec<String>,
    #[serde(default)]
    api_providers: Vec<ApiProviderConfig>,
    #[serde(default = "default_image_generation_providers")]
    image_providers: Vec<ImageGenerationProviderConfig>,
    /// 派生数据：由 `api_providers` 全量展开，运行时按 id 查它，但每次读配置都会重算，
    /// 所以不写盘——写出去只会随供应商数量膨胀，还会在改 provider 后与磁盘内容打架。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    api_configs: Vec<ApiConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let api_config = ApiConfig::default();
        Self {
            redaction: Default::default(),
            hotkey: "Alt+·".to_string(),
            ui_language: default_ui_language(),
            ui_font: default_ui_font(),
            code_font: default_code_font(),
            web_access_port: default_web_access_port(),
            web_access_enabled: default_web_access_enabled(),
            web_access_password: default_web_access_password(),
            open_mcp: OpenMcpConfig::default(),
            github_update_method: default_github_update_method(),
            skipped_github_update_version: default_skipped_github_update_version(),
            record_hotkey: default_record_hotkey(),
            record_background_wake_enabled: default_record_background_wake_enabled(),
            min_record_seconds: default_min_record_seconds(),
            max_record_seconds: default_max_record_seconds(),
            tool_max_iterations: default_tool_max_iterations(),
            llm_round_log_capacity: default_llm_round_log_capacity(),
            message_notification_enabled: default_message_notification_enabled(),
            message_notification_sound_enabled: default_message_notification_sound_enabled(),
            desktop_operation_notice_enabled: default_desktop_operation_notice_enabled(),
            desktop_operate_enabled: default_desktop_operate_enabled(),
            expert_api_config_id: api_config.id.clone(),
            vision_api_config_id: None,
            tool_review_api_config_id: None,
            stt_api_config_id: None,
            image_generation_model_id: None,
            image_to_video_model_id: None,
            stt_auto_send: false,
            terminal_shell_kind: default_terminal_shell_kind(),
            python_executor_path: String::new(),
            python_executor_detected: PythonExecutorDetectedConfig::default(),
            simple_setup_mode: true,
            onboarding_completed_pages: Vec::new(),
            shell_workspaces: Vec::new(),
            mcp_servers: default_mcp_servers(),
            remote_im_channels: default_remote_im_channels(),
            search_engines: default_search_engines(),
            search_mode: default_search_mode(),
            provider_non_stream_base_urls: default_provider_non_stream_base_urls(),
            api_providers: default_api_providers(),
            image_providers: default_image_generation_providers(),
            api_configs: vec![api_config],
        }
    }
}

#[cfg(test)]
mod onboarding_completed_pages_tests {
    use super::*;

    #[test]
    fn legacy_app_config_without_field_defaults_to_empty() {
        let config: AppConfig = serde_json::from_str(r#"{"hotkey":"Alt+·"}"#).expect("解析旧 app_config.json");
        assert!(config.onboarding_completed_pages.is_empty());
    }
}

#[cfg(test)]
mod codex_context_window_tests {
    use super::*;

    #[test]
    fn codex_context_window_should_use_272k_except_for_128k_spark() {
        for model in [
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-sol",
            "gpt-5.6-terra",
            "gpt-5.6-luna",
            "gpt-5.5",
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-5.3-codex",
            "gpt-5.3-codex-spark",
        ] {
            let expected = if model == "gpt-5.3-codex-spark" {
                131_072
            } else {
                272_000
            };
            assert_eq!(codex_context_window_tokens_for_model(model), expected, "model: {model}");
        }
    }
}
