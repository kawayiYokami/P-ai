const MEMORY_RECALL_MODE_AUTO: &str = "auto";
const MEMORY_RECALL_MODE_MANUAL: &str = "manual";
const MEMORY_RECALL_MODE_OFF: &str = "off";

fn default_agent_memory_recall_mode() -> String {
    MEMORY_RECALL_MODE_AUTO.to_string()
}

fn normalize_agent_memory_recall_mode(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        MEMORY_RECALL_MODE_MANUAL => MEMORY_RECALL_MODE_MANUAL.to_string(),
        MEMORY_RECALL_MODE_OFF => MEMORY_RECALL_MODE_OFF.to_string(),
        _ => MEMORY_RECALL_MODE_AUTO.to_string(),
    }
}

fn agent_memory_recall_mode(agent: &AgentProfile) -> String {
    normalize_agent_memory_recall_mode(&agent.memory_recall_mode)
}

fn agent_memory_rag_enabled(agent: &AgentProfile) -> bool {
    agent_memory_recall_mode(agent) == MEMORY_RECALL_MODE_AUTO
}

fn agent_memory_recall_enabled(agent: &AgentProfile) -> bool {
    agent_memory_recall_mode(agent) != MEMORY_RECALL_MODE_OFF
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentProfile {
    /// 所有字段都带 default：任何字段缺失都该被 `normalize_agent` 补成合法值，
    /// 而不是让整条被当成「坏条」丢掉。真正该跳过的只有类型不对（`name: 123`）
    /// 与结构不对（条目不是对象）。
    #[serde(default)]
    id: String,
    /// 外部短 ID：人格域内全局单调递增，从 0 开始；内置人格占低位号。
    #[serde(default)]
    short_id: Option<u64>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    system_prompt: String,
    /// 时间戳可能缺失（历史文件、外部工具生成）：默认空串，读入后由
    /// `normalize_agent` 统一补齐，避免「少一个 createdAt 就整条读不进来」。
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    avatar_path: Option<String>,
    #[serde(default)]
    avatar_updated_at: Option<String>,
    #[serde(default)]
    is_built_in_user: bool,
    #[serde(default)]
    is_built_in_system: bool,
    /// 子智能体标记：只有内置的 worker / reviewer / explore 为 true。
    ///
    /// 子智能体的提示词、记忆、注入顺序与权限由代码固定，用户只能改名字、头像与缺省模型；
    /// 读取合并与落盘都按这个标记走白名单（见 `merge_agents_with_built_in`）。
    /// 老文件没有这个字段时为 false，但合并时以内置默认值为准，不会被文件盖掉。
    #[serde(default)]
    is_subagent: bool,
    #[serde(default)]
    private_memory_enabled: bool,
    #[serde(default = "default_agent_memory_recall_mode")]
    memory_recall_mode: String,
    #[serde(default = "default_global_scope")]
    scope: String,
    /// 人格简介：一句话描述这个人格擅长什么。
    /// 用于人格列表展示，并接替原部门 `summary` 在委托清单里对目标人格的说明位。
    /// 必须独立于 skill：人格可能一个 skill 都没有，且一个人格可常驻多个 skill、各自的 description 只描述自己。
    #[serde(default)]
    summary: String,
    /// 常驻 skill：这些 skill 的说明会**全文注入**该人格的系统提示词，模型无需读文件。
    #[serde(default)]
    resident_skill_names: Vec<String>,
    /// 可选 skill：只把这些 skill 的**引用**（名字）注入系统提示词，模型需要时自行读取。
    #[serde(default)]
    optional_skill_names: Vec<String>,
    /// 系统准则：是否向该人格的系统提示词注入全局准则块（最高准则）。
    /// 关闭后该人格失去上下文与工具、执行边界、代码与设计、输出风格等基础约束，行为不可预测，故默认开启。
    #[serde(default = "default_true")]
    include_system_rules: bool,
    #[serde(default)]
    api_config_ids: Vec<String>,
    /// 已停用的旧单值字段：仅为了读旧文件不报错，不再参与任何模型解析，写回时省略。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    api_config_id: String,
    #[serde(default)]
    model_failure_fallback_enabled: bool,
    /// 人格权限：强制约束该人格所有会话的工具/技能/MCP 可见性。
    #[serde(default)]
    permission_control: AgentPermissionControl,
    /// 下级人格 id：组织树父子边，只供组织结构展示与迁移归一使用。
    ///
    /// 它**不**决定可被委托的范围：委托候选走共用队友名单，能否被委托只看
    /// `is_subagent` 或外部智能体标记（见 `delegate_target_is_delegable`）。
    /// 内置组织边里保留 support 是组织归属，不代表它能被 delegate 选中。
    #[serde(default)]
    child_agent_ids: Vec<String>,
    /// 外部智能体：`Some` 表示这个智能体「执行那一步」交给外部智能体，`None` 是内置。
    ///
    /// 标记挂在人格上而不是会话上：外部智能体就是一个智能体，区别只在执行者是谁。
    /// 序列化时省略 `None`，让老的人格文件在升级后一个字节都不用改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external: Option<ExternalAgentSpec>,
}

impl Default for AgentProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            short_id: None,
            name: String::new(),
            system_prompt: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        }
    }
}

/// 人格的外部智能体配置。
///
/// 宽进：缺失、`null`、`backend` 只有空白都等于内置智能体（归一交给 `normalize_agent`）；
/// 未知 `backend` 原样保留，认不认得在执行那一步再说，不在这里报错。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ExternalAgentSpec {
    /// claude | codex | acp
    backend: String,
    /// 外部智能体 可执行文件名；None 时用该 backend 的默认名
    program: Option<String>,
    /// 工作目录；None 时用会话工作区
    cwd: Option<String>,
    /// 该智能体使用的模型；`None` 表示用 外部智能体 自己的默认。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    /// 该智能体使用的思考档位；`None` 表示**不覆盖**，让本地 外部智能体 自己配置决定用哪一档。
    ///
    /// 不并进 `model`：`model` 要原样传给 外部智能体，拼成 `opus:high` 之后每个消费点都得拆一次，
    /// 拆错还不报错。「不覆盖」与「显式指定某个默认档」是两件事，别归一成同一个值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thinking_level: Option<String>,
    /// 这条 外部智能体 上次自报的可用模型清单。
    ///
    /// 落在这里而不是每次现问：清单只随 外部智能体 升级变化，界面每次打开都起一次 外部智能体 去问
    /// 既慢又要求它当场可用。取不到时保持空，界面就只给「用 外部智能体 默认」这一项。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    models: Vec<DiscoveredModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveAgentsInput {
    agents: Vec<AgentProfile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
enum MessagePart {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reasoning_content: Option<String>,
    },
    Image {
        mime: String,
        #[serde(alias = "bytesBase64")]
        bytes_base64: String,
        name: Option<String>,
        #[serde(default)]
        compressed: bool,
    },
    Audio {
        mime: String,
        #[serde(alias = "bytesBase64")]
        bytes_base64: String,
        name: Option<String>,
        #[serde(default)]
        compressed: bool,
    },
    Attachment {
        path: String,
        mime: String,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemeAnnotation {
    meme: String,
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatMessage {
    id: String,
    role: String,
    created_at: String,
    #[serde(default)]
    speaker_agent_id: Option<String>,
    parts: Vec<MessagePart>,
    #[serde(default)]
    extra_text_blocks: Vec<String>,
    provider_meta: Option<Value>,
    tool_call: Option<Vec<Value>>,
    mcp_call: Option<Vec<Value>>,
    // 正式 meme 替换语义：把正文中的 token 映射为 markdown 图片引用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meme_annotations: Option<Vec<MemeAnnotation>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImMessageSource {
    channel_id: String,
    platform: RemoteImPlatform,
    im_name: String,
    remote_contact_type: String,
    remote_contact_id: String,
    remote_contact_name: String,
    sender_id: String,
    sender_name: String,
    #[serde(default)]
    sender_avatar_url: Option<String>,
    #[serde(default)]
    platform_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct RemoteImActivationSource {
    /// 本轮来自的 QQ 子频道，不参与顶层频道的联系人绑定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    qq_board_id: Option<String>,
    /// QQ 实际激活事件的消息 ID，不能从会话历史或被动回复缓存反推。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    qq_message_id: Option<String>,
    /// 异步逐轮发送可能晚于槽清理；仅在内存中保留触发时绑定的会话，用于识别改绑。
    #[serde(skip)]
    qq_conversation_id: Option<String>,
    channel_id: String,
    platform: RemoteImPlatform,
    remote_contact_type: String,
    remote_contact_id: String,
    remote_contact_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationTodoItem {
    content: String,
    status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FastRequestTurn {
    #[serde(default)]
    id: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    request_text: String,
    #[serde(default)]
    response_text: String,
    #[serde(default)]
    success: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationUsageBucket {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    cache_write_tokens: u64,
    #[serde(default)]
    reasoning_tokens: u64,
}

impl ConversationUsageBucket {
    fn needs_legacy_total_tokens_backfill(&self) -> bool {
        self.total_tokens < self.input_tokens.saturating_add(self.output_tokens)
    }

    fn normalized_legacy_totals(mut self) -> Self {
        let floor_total_tokens = self.input_tokens.saturating_add(self.output_tokens);
        self.total_tokens = self.total_tokens.max(floor_total_tokens);
        self
    }

    fn is_empty(&self) -> bool {
        self.input_tokens == 0
            && self.output_tokens == 0
            && self.total_tokens == 0
            && self.cache_read_tokens == 0
            && self.cache_write_tokens == 0
            && self.reasoning_tokens == 0
    }

    fn keep_at_least(&mut self, other: &ConversationUsageBucket) {
        self.input_tokens = self.input_tokens.max(other.input_tokens);
        self.output_tokens = self.output_tokens.max(other.output_tokens);
        self.total_tokens = self.total_tokens.max(other.total_tokens);
        self.cache_read_tokens = self.cache_read_tokens.max(other.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.max(other.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.max(other.reasoning_tokens);
    }

    fn saturating_add_assign(&mut self, other: &ConversationUsageBucket) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(other.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.saturating_add(other.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(other.reasoning_tokens);
    }

    fn saturating_sub_from_totals(
        total_input_tokens: u64,
        total_output_tokens: u64,
        total_total_tokens: u64,
        total_cache_read_tokens: u64,
        total_cache_write_tokens: u64,
        total_reasoning_tokens: u64,
        used: &ConversationUsageBucket,
    ) -> ConversationUsageBucket {
        ConversationUsageBucket {
            input_tokens: total_input_tokens.saturating_sub(used.input_tokens),
            output_tokens: total_output_tokens.saturating_sub(used.output_tokens),
            total_tokens: total_total_tokens.saturating_sub(used.total_tokens),
            cache_read_tokens: total_cache_read_tokens.saturating_sub(used.cache_read_tokens),
            cache_write_tokens: total_cache_write_tokens.saturating_sub(used.cache_write_tokens),
            reasoning_tokens: total_reasoning_tokens.saturating_sub(used.reasoning_tokens),
        }
    }
}

fn conversation_provider_model_usage_is_empty(
    value: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, ConversationUsageBucket>>,
) -> bool {
    value.is_empty()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationCumulativeUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    cache_write_tokens: u64,
    #[serde(default)]
    reasoning_tokens: u64,
    #[serde(default, skip_serializing_if = "conversation_provider_model_usage_is_empty")]
    by_provider_model:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, ConversationUsageBucket>>,
}

impl ConversationCumulativeUsage {
    fn needs_legacy_total_tokens_backfill(&self) -> bool {
        self.total_tokens < self.input_tokens.saturating_add(self.output_tokens)
            || self
                .by_provider_model
                .values()
                .any(|models| models.values().any(ConversationUsageBucket::needs_legacy_total_tokens_backfill))
    }

    fn normalized_legacy_totals(mut self) -> Self {
        let floor_total_tokens = self.input_tokens.saturating_add(self.output_tokens);
        self.total_tokens = self.total_tokens.max(floor_total_tokens);
        self.by_provider_model = self
            .by_provider_model
            .into_iter()
            .map(|(provider_key, models)| {
                let normalized_models = models
                    .into_iter()
                    .map(|(model_name, bucket)| {
                        (model_name, bucket.normalized_legacy_totals())
                    })
                    .collect();
                (provider_key, normalized_models)
            })
            .collect();
        self
    }

    fn is_empty(&self) -> bool {
        self.input_tokens == 0
            && self.output_tokens == 0
            && self.total_tokens == 0
            && self.cache_read_tokens == 0
            && self.cache_write_tokens == 0
            && self.reasoning_tokens == 0
            && self.by_provider_model.is_empty()
    }

    fn keep_at_least(&mut self, other: &ConversationCumulativeUsage) {
        self.input_tokens = self.input_tokens.max(other.input_tokens);
        self.output_tokens = self.output_tokens.max(other.output_tokens);
        self.total_tokens = self.total_tokens.max(other.total_tokens);
        self.cache_read_tokens = self.cache_read_tokens.max(other.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.max(other.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.max(other.reasoning_tokens);
        for (provider_key, other_models) in &other.by_provider_model {
            let target_models = self
                .by_provider_model
                .entry(provider_key.clone())
                .or_default();
            for (model_name, other_bucket) in other_models {
                target_models
                    .entry(model_name.clone())
                    .or_default()
                    .keep_at_least(other_bucket);
            }
        }
    }

    fn detailed_usage_sum(&self) -> ConversationUsageBucket {
        let mut sum = ConversationUsageBucket::default();
        for models in self.by_provider_model.values() {
            for bucket in models.values() {
                sum.saturating_add_assign(bucket);
            }
        }
        sum
    }

    fn legacy_remainder(&self) -> ConversationUsageBucket {
        ConversationUsageBucket::saturating_sub_from_totals(
            self.input_tokens,
            self.output_tokens,
            self.total_tokens,
            self.cache_read_tokens,
            self.cache_write_tokens,
            self.reasoning_tokens,
            &self.detailed_usage_sum(),
        )
    }
}

fn conversation_cumulative_usage_add_provider_usage(
    target: &mut ConversationCumulativeUsage,
    provider_key: Option<&str>,
    model_name: Option<&str>,
    usage: &Value,
) -> bool {
    fn read_u64(usage: &Value, keys: &[&str]) -> u64 {
        keys.iter()
            .find_map(|key| {
                let value = usage.get(*key)?;
                value
                    .as_u64()
                    .or_else(|| value.as_i64().and_then(|item| u64::try_from(item).ok()))
            })
            .unwrap_or(0)
    }

    let input_tokens = read_u64(usage, &["promptTokens", "prompt_tokens"]);
    let output_tokens = read_u64(usage, &["completionTokens", "completion_tokens"]);
    let total_tokens = read_u64(usage, &["totalTokens", "total_tokens"])
        .max(input_tokens.saturating_add(output_tokens));
    let delta = ConversationUsageBucket {
        input_tokens,
        output_tokens,
        total_tokens,
        cache_read_tokens: read_u64(usage, &["cachedTokens", "cached_tokens"]),
        cache_write_tokens: read_u64(
            usage,
            &["cacheCreationTokens", "cache_creation_tokens"],
        )
        .saturating_add(read_u64(
            usage,
            &["cacheCreation5mTokens", "cache_creation_5m_tokens"],
        ))
        .saturating_add(read_u64(
            usage,
            &["cacheCreation1hTokens", "cache_creation_1h_tokens"],
        )),
        reasoning_tokens: read_u64(usage, &["reasoningTokens", "reasoning_tokens"]),
    };
    if delta.is_empty() {
        return false;
    }
    target.input_tokens = target.input_tokens.saturating_add(delta.input_tokens);
    target.output_tokens = target.output_tokens.saturating_add(delta.output_tokens);
    target.total_tokens = target.total_tokens.saturating_add(delta.total_tokens);
    target.cache_read_tokens = target
        .cache_read_tokens
        .saturating_add(delta.cache_read_tokens);
    target.cache_write_tokens = target
        .cache_write_tokens
        .saturating_add(delta.cache_write_tokens);
    target.reasoning_tokens = target
        .reasoning_tokens
        .saturating_add(delta.reasoning_tokens);
    let normalized_provider_key = provider_key
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let normalized_model_name = model_name
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let (Some(provider_key), Some(model_name)) = (normalized_provider_key, normalized_model_name)
    {
        let models = target
            .by_provider_model
            .entry(provider_key.to_string())
            .or_default();
        models
            .entry(model_name.to_string())
            .or_default()
            .saturating_add_assign(&delta);
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationGoalState {
    goal_id: String,
    status: String,
    objective: String,
    started_at: String,
    #[serde(default)]
    ended_at: Option<String>,
    #[serde(default)]
    usage_start: ConversationCumulativeUsage,
    #[serde(default)]
    usage_end: Option<ConversationCumulativeUsage>,
}

fn conversation_goal_is_active(goal: &ConversationGoalState) -> bool {
    goal.status.trim() == "active"
}

/// 会话的队伍状态。队长会话用名册（`members` / `next_number`），队员会话用 `membership`，
/// 两者互斥：一个会话要么是队长，要么是某个队长的队员。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamState {
    /// 新建会话时预选的队员人格：按点击顺序排，首轮发言时据此一次性创建队员。
    /// 预选写入命令已移除（见 team_create_pending_members 的恢复指引注释），字段暂留兼容存量数据。
    #[serde(default)]
    pending_member_agents: Vec<String>,
    /// 队长会话的名字结果：下一个可用编号，单调递增、不回收。
    #[serde(default)]
    next_number: u32,
    /// 队长会话的队员名册（含已请离的历史条目）。
    #[serde(default)]
    members: Vec<TeamMemberEntry>,
    /// 队员会话的成员身份：我是谁的几号队员。
    #[serde(default)]
    membership: Option<TeamMembership>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamMemberEntry {
    /// 队员在全队内的对外编号：招募时由 `next_number` 分配，单调递增、永不回收，
    /// 请离后原样保留在名册里，1 号永远是同一个人。它同时是内部唯一键（回滚、议题归属靠它）。
    number: u32,
    /// 对外显示名：`人格名 #N`（N=本条目的 number）。旧数据为空，读时按名册里的人格名
    /// （去历史编号前缀）补 ` #N`；number=0 的占位条目读时按裸人格名。
    #[serde(default)]
    display_name: String,
    /// 招募时的人格 id。旧数据为空，需要时按会话绑定的人格反查。
    #[serde(default)]
    agent_id: String,
    conversation_id: String,
    name: String,
    #[serde(default)]
    duty: String,
    /// active = 在队；dismissed = 已请离（会话本体仍是普通追问）。
    status: String,
    recruited_at: String,
    #[serde(default)]
    dismissed_at: Option<String>,
    /// 队员自己的工作树路径与意图分支；为空表示跟随队长工作区。
    #[serde(default)]
    worktree_path: String,
    #[serde(default)]
    work_branch: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamMembership {
    leader_conversation_id: String,
    number: u32,
    name: String,
    #[serde(default)]
    duty: String,
    /// 待汇报标记：队长发来指示后置位，队员已汇报 / 队长再次发话 / 自动转发完成后清除。
    /// 存元数据而不是进程内存，中途重启不会把这件「还欠队长一封信」丢掉。
    #[serde(default)]
    pending_report: bool,
    /// 待汇报起点：队长那次指示的消息 id。只把这条之后新增的消息当作本次产出，
    /// 不拿整段历史去扫，否则上一轮的旧话会被当成本次汇报。
    #[serde(default)]
    pending_report_anchor: Option<String>,
}

// ==================== 会话附属记录 ====================
// 问题与议题都是「一个会话拥有的一组记录」，与会话同生共死，所以放在会话元数据里，
// 与 current_todos / active_goal / team 同层。

/// 会话里一条待回答的问题。
///
/// 不存内部 id，也不存 conversation_id：编号在会话内自增且唯一，本身就能定位；
/// 归属由「它躺在这条会话的元数据里」表达，再存一遍等于让字段指向自己。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationQuestionEntry {
    /// 会话内自增编号，单调递增、不回收，是唯一的对外引用。
    number: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    background: String,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
}

/// `conversation_metadata.questions_json` 一列的值：问题清单 + 编号游标。
///
/// 这一列只由提问写入路径动：通用 meta 写入的 UPDATE 里没有它，所以调度、归档、
/// 重命名、消息落盘怎么整段覆写 `metadata_json` 都碰不到它。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationQuestionsColumn {
    #[serde(default = "default_question_next_number")]
    pub(crate) next_number: u32,
    #[serde(default)]
    pub(crate) items: Vec<ConversationQuestionEntry>,
}

fn default_question_next_number() -> u32 {
    1
}

impl Default for ConversationQuestionsColumn {
    fn default() -> Self {
        Self {
            next_number: 1,
            items: Vec::new(),
        }
    }
}

/// 议题归属。
///
/// 存名册编号，不存角色名：角色名是运行时按「会话当前绑定的人格」推出来的
/// （人格改名、人格被删都会变），拿它当跨记录的关联键，改一次名就断一处。
/// 名册编号由 `team.nextNumber` 分配，单调递增不回收；队员被请离也只是标记
/// `dismissed_at`、不从名册删除，所以编号指得到的历史条目一直都在。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KanbanAssigneeRef {
    /// `leader` / `member` / `none`。空串按 none 处理。
    #[serde(default)]
    kind: String,
    /// kind == member 时才有值，指向队长会话 `team.members[].number`。
    #[serde(default)]
    member_number: Option<u32>,
}

/// 会话里一条议题。队员会话不存副本，只看队长会话这一份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KanbanIssueEntry {
    /// 看板内自增编号，单调递增、不回收，是唯一的对外引用。
    number: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    assignee: KanbanAssigneeRef,
    #[serde(default)]
    note: String,
    /// 挂在这条议题上的计划文件路径；空串表示没挂。只存引用不存正文。
    #[serde(default)]
    plan_path: String,
    /// 父议题编号。`None` 表示顶层议题。
    #[serde(default)]
    parent_number: Option<u32>,
    /// 工作树标识：分支名或路径，自由文本，不做任何格式校验。
    #[serde(default)]
    worktree: String,
    /// 这条议题要动的工作区区域（相对路径前缀）。只做过 trim、去空、去重。
    #[serde(default)]
    write_scopes: Vec<String>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
    /// 乐观锁版本，每次写入 +1。
    #[serde(default)]
    version: u64,
}

const TEAM_MEMBER_STATUS_ACTIVE: &str = "active";
const TEAM_MEMBER_STATUS_DISMISSED: &str = "dismissed";

/// 分配会话内下一个编号：从游标取；游标还没建过（0）就以「当前最大 + 1」起步。
///
/// 问题与议题共用这条规则：分配即自增，删除不归还，所以编号单调递增、不回收。
/// 回收编号会让「#3 是哪条」随时间变意思——旧的引用、旧的对话记录都会指错。
fn conversation_allocate_number(current_max: u32, next_number: &mut u32) -> u32 {
    let allocated = if *next_number == 0 {
        current_max + 1
    } else {
        *next_number
    };
    *next_number = allocated + 1;
    allocated
}

impl TeamState {
    fn next_number_for_recruit(&self) -> u32 {
        self.next_number.max(1)
    }

    fn active_member_count(&self) -> usize {
        self.members
            .iter()
            .filter(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
            .count()
    }
}

fn conversation_cumulative_usage_weighted_tokens(
    cumulative_usage: &ConversationCumulativeUsage,
) -> u64 {
    let weighted = (cumulative_usage.output_tokens as f64 * 2.0)
        + (cumulative_usage.cache_read_tokens as f64 * 0.02)
        + cumulative_usage.cache_write_tokens as f64;
    if !weighted.is_finite() || weighted <= 0.0 {
        0
    } else if weighted >= u64::MAX as f64 {
        u64::MAX
    } else {
        weighted.round() as u64
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationChapterMark {
    /// 章节唯一标识（优先使用 tool_call_id，回退 UUID）。
    id: String,
    /// 锚定的消息 ID（调用 mark_chapter 的那条消息）。
    message_id: String,
    /// 章节标题（短名词短语，≤40 字符）。
    title: String,
    /// 可选的一句话摘要（目录悬停与概览显示）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    /// 创建时间（ISO-8601）。
    created_at: String,
    /// 锚定消息在会话中的顺序索引（来自 `message_locator.sequence`，用于稳定排序；兼容旧数据时为 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message_sequence: Option<u64>,
}

fn sort_chapter_marks_by_message_sequence(chapters: &mut [ConversationChapterMark]) {
    chapters.sort_by_key(|chapter| chapter.message_sequence.unwrap_or(u64::MAX));
}

fn parse_chapter_mark_from_tool_call_args(
    tool_call_id: &str,
    message_id: &str,
    arguments_raw: &str,
    created_at: &str,
) -> Option<ConversationChapterMark> {
    let parsed = serde_json::from_str::<Value>(arguments_raw).ok()?;
    let title = parsed
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let summary = parsed
        .get("summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let normalized_id = tool_call_id.trim();
    let id = if normalized_id.is_empty() {
        format!("chapter:{message_id}:{title}")
    } else {
        normalized_id.to_string()
    };
    Some(ConversationChapterMark {
        id,
        message_id: message_id.trim().to_string(),
        title: title.to_string(),
        summary,
        created_at: created_at.trim().to_string(),
        message_sequence: None,
    })
}

fn extract_compaction_summary_snippet(message: &ChatMessage) -> Option<String> {
    let raw_text = message
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let body = if let Some((_, after)) = raw_text.split_once("## 摘要正文") {
        let after = after.trim_start();
        match after.find("\n## ") {
            Some(next_heading) => &after[..next_heading],
            None => after,
        }
    } else {
        raw_text.as_str()
    };
    let collapsed = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let max_chars = 240;
    if trimmed.chars().count() > max_chars {
        let prefix: String = trimmed.chars().take(max_chars).collect();
        Some(format!("{}…", prefix.trim_end()))
    } else {
        Some(trimmed.to_string())
    }
}

fn truncate_chapter_title(raw: &str, fallback: &str) -> String {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .trim();
    if first_line.is_empty() {
        return fallback.to_string();
    }
    if first_line.chars().count() > 40 {
        let prefix: String = first_line.chars().take(39).collect();
        format!("{}…", prefix.trim_end())
    } else {
        first_line.to_string()
    }
}

fn build_first_summary_chapter_mark(
    seed_message: &ChatMessage,
    title_candidate: &str,
    summary_candidate: Option<&str>,
) -> ConversationChapterMark {
    let title = truncate_chapter_title(title_candidate, "会话开始");
    let summary = summary_candidate
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != title)
        .map(|value| {
            let collapsed = value
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if collapsed.chars().count() > 200 {
                let prefix: String = collapsed.chars().take(200).collect();
                format!("{}…", prefix.trim_end())
            } else {
                collapsed
            }
        })
        .filter(|value| !value.is_empty() && value != &title);
    ConversationChapterMark {
        id: format!("chapter:seed:{}", seed_message.id.trim()),
        message_id: seed_message.id.trim().to_string(),
        title,
        summary,
        created_at: seed_message.created_at.trim().to_string(),
        message_sequence: None,
    }
}

fn extract_chapter_marks_from_message(message: &ChatMessage) -> Vec<ConversationChapterMark> {
    let message_id = message.id.trim();
    if message_id.is_empty() {
        return Vec::new();
    }
    let message_meta = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("message_meta").or_else(|| meta.get("messageMeta")));
    let message_kind = message_meta
        .and_then(|meta| meta.get("kind"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if message_kind == "context_compaction" {
        let title_raw = message_meta
            .and_then(|meta| meta.get("title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("上下文整理");
        let summary = extract_compaction_summary_snippet(message);
        return vec![ConversationChapterMark {
            id: format!("chapter:compaction:{message_id}"),
            message_id: message_id.to_string(),
            title: truncate_chapter_title(title_raw, "上下文整理"),
            summary,
            created_at: message.created_at.trim().to_string(),
            message_sequence: None,
        }];
    }
    let Some(events) = message.tool_call.as_ref() else {
        return Vec::new();
    };
    let mut failed_call_ids = std::collections::HashSet::<String>::new();
    for event in events {
        let Some(obj) = event.as_object() else {
            continue;
        };
        let role = obj
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if !role.eq_ignore_ascii_case("tool") {
            continue;
        }
        let is_error = obj
            .get("is_error")
            .and_then(Value::as_bool)
            .or_else(|| {
                obj.get("metadata")
                    .and_then(|meta| meta.get("is_error"))
                    .and_then(Value::as_bool)
            })
            .unwrap_or(false);
        if is_error {
            if let Some(call_id) = obj
                .get("tool_call_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                failed_call_ids.insert(call_id.to_string());
            }
        }
    }
    let mut marks = Vec::<ConversationChapterMark>::new();
    let mut seen_ids = std::collections::HashSet::<String>::new();
    for event in events {
        let Some(obj) = event.as_object() else {
            continue;
        };
        let role = obj
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if !role.eq_ignore_ascii_case("assistant") {
            continue;
        }
        let Some(calls) = obj.get("tool_calls").and_then(Value::as_array) else {
            continue;
        };
        for call in calls {
            let call_id = call
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if !call_id.is_empty() && failed_call_ids.contains(call_id) {
                continue;
            }
            let Some(function) = call.get("function") else {
                continue;
            };
            let name = function
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if !name.eq_ignore_ascii_case("mark_chapter") {
                continue;
            }
            let arguments = function
                .get("arguments")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some(mark) = parse_chapter_mark_from_tool_call_args(
                call_id,
                message_id,
                arguments,
                &message.created_at,
            ) {
                if seen_ids.insert(mark.id.clone()) {
                    marks.push(mark);
                }
            }
        }
    }
    marks
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalAgentBinding {
    /// 用哪一家 外部智能体，如 `claude`。
    backend: String,
    /// 外部智能体 可执行文件；空则用该家默认值。
    #[serde(default)]
    program: Option<String>,
    /// 工作目录；空则取会话的工作区路径，再空则取进程当前目录。
    #[serde(default)]
    cwd: Option<String>,
    /// 外部智能体 那边记住的会话 id，用于下一次续接。
    #[serde(default)]
    session_id: Option<String>,
    /// 这条会话要传给 外部智能体 的模型；空表示用它自己的默认。
    ///
    /// 模型与档位都属于**会话**：这里记的是这条会话最近一次的选择，执行时以它为准；
    /// 人格上的 `external.model` 只是新建会话时的默认值，不回头覆盖已有会话。
    /// 换模型不算换 外部智能体（见 `same_external_cli_identity`），续接 id 照旧。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    /// 这条会话要传给 外部智能体 的思考档位；空表示不覆盖。
    ///
    /// 与 `model` 同一口径：会话级记录，人格上那份只是默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thinking_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Conversation {
    id: String,
    /// 外部短 ID：全局单调递增、从 0 开始，会话域内所有会话（本地/委托/队友/追问/
    /// 远程联系人/系统通知）共用一个连续空间。磁盘目录与既有主键仍是 `id` 的 UUID。
    #[serde(default)]
    short_id: Option<u64>,
    title: String,
    agent_id: String,
    #[serde(default)]
    bound_conversation_id: Option<String>,
    #[serde(default)]
    parent_conversation_id: Option<String>,
    #[serde(default)]
    child_conversation_ids: Vec<String>,
    #[serde(default)]
    fork_message_cursor: Option<String>,
    #[serde(default)]
    unread_count: usize,
    #[serde(default)]
    conversation_kind: String,
    #[serde(default)]
    root_conversation_id: Option<String>,
    #[serde(default)]
    delegate_id: Option<String>,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    last_user_at: Option<String>,
    last_assistant_at: Option<String>,
    status: String,
    #[serde(default)]
    user_profile_snapshot: String,
    #[serde(default)]
    shell_workspace_path: Option<String>,
    #[serde(default)]
    shell_workspaces: Vec<ShellWorkspaceConfig>,
    #[serde(default)]
    shell_autonomous_mode: bool,
    #[serde(default = "default_shell_work_mode")]
    shell_work_mode: String,
    #[serde(default)]
    shell_work_branch: String,
    /// 会话专属工作树目录的绝对路径：新建工作树时生成并落库；为空时按已知目录格式推导并回填。
    #[serde(default)]
    shell_worktree_path: String,
    /// 会话记录的工作分支：本会话上次在哪个分支上工作。
    /// 与 shell_work_branch（创建工作树时的意图分支）语义无关，不要互相覆盖。
    #[serde(default)]
    shell_recorded_branch: String,
    #[serde(default)]
    archived_at: Option<String>,
    messages: Vec<ChatMessage>,
    #[serde(default)]
    fast_request_turns: Vec<FastRequestTurn>,
    #[serde(default)]
    current_todos: Vec<ConversationTodoItem>,
    #[serde(default)]
    memory_recall_table: Vec<String>,
    #[serde(default)]
    preferred_api_config_id: Option<String>,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    auto_push_remote_contact_id: Option<String>,
    #[serde(default, alias = "usageSummary")]
    cumulative_usage: ConversationCumulativeUsage,
    #[serde(default)]
    active_goal: Option<ConversationGoalState>,
    /// 队伍状态：队长会话持名册，队员会话持成员身份。
    #[serde(default)]
    team: TeamState,
    /// 本会话自己的待答问题，以及编号游标（与 `team.nextNumber` 同口径：单调递增不回收）。
    questions: Vec<ConversationQuestionEntry>,
    question_next_number: u32,
    /// 队长会话的议题看板，以及编号游标。队员会话这里恒为空，议题只认队长那一份。
    issues: Vec<KanbanIssueEntry>,
    issue_next_number: u32,
    /// MCP 按需加载临时名单：本会话已点名拿取的 MCP 精确工具名集合。
    /// 重启不丢；压缩后清空；fork / 委托不继承。
    #[serde(default)]
    loaded_mcp_tools: Vec<String>,
    #[serde(default)]
    last_error: Option<String>,
    /// 外部智能体绑定：非空表示这个会话走外部智能体 通道，不走 PAI 调度。
    /// 普通会话恒为空——普通会话永远走 `send_chat_message_inner`。
    #[serde(default)]
    external_agent: Option<ExternalAgentBinding>,
}

#[derive(Debug, Clone)]
struct RemoteImConversationAssistantContext {
    agent_id: String,
    agent_name: String,
}

/// 护航给用户看的一条建议。只存在会话运行时内存账本里，不落盘。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WheelchairSuggestion {
    #[serde(rename = "type", default)]
    pub suggestion_type: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub options: Vec<String>,
}

/// 会话模式的切换参数。三个模式各有一个字段，这里只用于统一入口 `switch_conversation_mode_to`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationMode {
    Plan,
    Escort,
    Goal,
}

#[derive(Debug, Clone)]
struct ConversationRuntimeSlot {
    state: MainSessionState,
    pending_queue: std::collections::VecDeque<ChatPendingEvent>,
    stream_cache: ConversationStreamRuntimeCache,
    /// 只随本轮所有权设置，不能从没有远程来源反推本机输入。
    local_qq_guild_turn: bool,
    active_remote_im_activation_sources: Vec<RemoteImActivationSource>,
    active_remote_im_assistant_context: Option<RemoteImConversationAssistantContext>,
    /// 计划模式。三个模式字段互斥，同一时刻最多一个为真。
    plan_mode: bool,
    /// 护航模式。
    escort_mode: bool,
    /// 目标模式。目标本身的内容在 `Conversation.active_goal`，这里只标记模式是否开启。
    goal_mode: bool,
    wheelchair_delegate_id: Option<String>,
    /// 待用户处理的建议条。用户不选也不发言就一直留着，切走会话再回来仍可读。
    wheelchair_suggestion: Option<WheelchairSuggestion>,
    /// 会话内运行态 Todo 清单（纯内存，不落盘，重启或调度被打断时清空）。
    current_todos: Vec<ConversationTodoItem>,
    last_activity_at: String,
    /// 本轮所有权令牌：激活新一轮时换成新值，压缩重启属于同一轮、不动它。
    /// 收尾环节只认自己的令牌——认不上就说明这一轮已被用户紧接着发起的新一轮接管，
    /// 此时必须静默退出。
    round_owner: String,
}

#[derive(Debug, Clone, Default)]
struct ConversationStreamRuntimeCache {
    activation_id: String,
    request_id: String,
    agent_id: String,
    assistant_text: String,
    activity_reasoning_text: String,
    tool_status_text: String,
    tool_status_state: String,
    stream_blocks: Vec<AssistantStreamBlock>,
    started_at: String,
    started_at_ms: u64,
    updated_at: String,
    persisted_assistant_message_id: String,
    // 上下文用量随流式缓存下发：工具执行期间落盘用量后写入，
    // 前端随每个 delta 事件的 stream_cache 拿到最新准确占用率，
    // 切屏恢复时也直接来自缓存，无需旁路广播。
    context_usage_ratio: f64,
    context_usage_percent: u32,
    effective_prompt_tokens: u64,
    context_window_tokens: u32,
    // 调度状态唯一信源：7 步闭环枚举（preparing_context -> waiting_response -> streaming_reasoning/text/tool -> executing_tool -> idle），随快照原样推送，前端只读。
    scheduling_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantStreamToolBlock {
    tool_call_id: String,
    name: String,
    args_text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    result_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result_metadata: Option<Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantStreamBlock {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    reasoning: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tools: Vec<AssistantStreamToolBlock>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pending_text_break: bool,
}

impl Default for ConversationRuntimeSlot {
    fn default() -> Self {
        Self {
            state: MainSessionState::Idle,
            pending_queue: std::collections::VecDeque::new(),
            stream_cache: ConversationStreamRuntimeCache::default(),
            local_qq_guild_turn: false,
            active_remote_im_activation_sources: Vec::new(),
            active_remote_im_assistant_context: None,
            plan_mode: false,
            escort_mode: false,
            goal_mode: false,
            wheelchair_delegate_id: None,
            wheelchair_suggestion: None,
            current_todos: Vec::new(),
            last_activity_at: String::new(),
            round_owner: String::new(),
        }
    }
}

#[cfg(test)]
mod conversation_usage_tests {
    use super::*;

    #[test]
    fn conversation_cumulative_usage_should_record_provider_model_breakdown() {
        let mut usage = ConversationCumulativeUsage::default();
        let payload = serde_json::json!({
            "promptTokens": 120,
            "completionTokens": 45,
            "cachedTokens": 20,
            "cacheCreationTokens": 7
        });

        let changed = conversation_cumulative_usage_add_provider_usage(
            &mut usage,
            Some("openai"),
            Some("gpt-5"),
            &payload,
        );

        assert!(changed);
        assert_eq!(usage.input_tokens, 120);
        assert_eq!(usage.output_tokens, 45);
        assert_eq!(usage.cache_read_tokens, 20);
        assert_eq!(usage.cache_write_tokens, 7);
        assert_eq!(
            usage
                .by_provider_model
                .get("openai")
                .and_then(|models| models.get("gpt-5"))
                .cloned(),
            Some(ConversationUsageBucket {
                input_tokens: 120,
                output_tokens: 45,
                total_tokens: 165,
                cache_read_tokens: 20,
                cache_write_tokens: 7,
                reasoning_tokens: 0,
            })
        );
    }

    #[test]
    fn conversation_cumulative_usage_legacy_remainder_should_subtract_breakdown_sum() {
        let mut usage = ConversationCumulativeUsage {
            input_tokens: 200,
            output_tokens: 100,
            cache_read_tokens: 50,
            cache_write_tokens: 25,
            ..ConversationCumulativeUsage::default()
        };
        usage.by_provider_model.insert(
            "openai".to_string(),
            std::collections::BTreeMap::from([(
                "gpt-5".to_string(),
                ConversationUsageBucket {
                    input_tokens: 120,
                    output_tokens: 60,
                    total_tokens: 180,
                    cache_read_tokens: 20,
                    cache_write_tokens: 5,
                    reasoning_tokens: 0,
                },
            )]),
        );

        let remainder = usage.legacy_remainder();

        assert_eq!(remainder.input_tokens, 80);
        assert_eq!(remainder.output_tokens, 40);
        assert_eq!(remainder.cache_read_tokens, 30);
        assert_eq!(remainder.cache_write_tokens, 20);
    }
}

#[derive(Debug, Clone)]
struct DelegateRuntimeThread {
    delegate_id: String,
    root_conversation_id: String,
    target_agent_id: String,
    title: String,
    call_stack: Vec<String>,
    parent_chat_session_key: Option<String>,
    archived_at: Option<String>,
    conversation: Conversation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationArchive {
    archive_id: String,
    archived_at: String,
    reason: String,
    source_conversation: Conversation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchiveSummary {
    archive_id: String,
    archived_at: String,
    title: String,
    message_count: usize,
    api_config_id: String,
    agent_id: String,
}
