#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BinaryPart {
    mime: String,
    bytes_base64: String,
    #[serde(default)]
    saved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatInputPayload {
    text: Option<String>,
    #[serde(default)]
    display_text: Option<String>,
    #[serde(default)]
    parts: Option<Vec<ChatIngressPart>>,
    images: Option<Vec<BinaryPart>>,
    audios: Option<Vec<BinaryPart>>,
    #[serde(default)]
    attachments: Option<Vec<AttachmentMetaInput>>,
    model: Option<String>,
    #[serde(default)]
    extra_text_blocks: Option<Vec<String>>,
    #[serde(default)]
    mentions: Option<Vec<UserMentionTargetInput>>,
    #[serde(default)]
    provider_meta: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "type"
)]
enum ChatIngressPart {
    Text {
        text: String,
    },
    Attachment {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        bytes_base64: Option<String>,
        #[serde(default)]
        mime: String,
        #[serde(default)]
        name: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserMentionTargetInput {
    agent_id: String,
    #[serde(default)]
    agent_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentMetaInput {
    file_name: String,
    #[serde(default, alias = "relativePath")]
    path: String,
    #[serde(default)]
    mime: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendChatRequest {
    payload: ChatInputPayload,
    #[serde(default)]
    session: Option<SessionSelector>,
    #[serde(default)]
    speaker_agent_id: Option<String>,
    #[serde(default)]
    trace_id: Option<String>,
    #[serde(default)]
    assistant_message_id: Option<String>,
    #[serde(default)]
    oldest_queue_created_at: Option<String>,
    #[serde(default)]
    remote_im_activation_sources: Vec<RemoteImActivationSource>,
    #[serde(default)]
    runtime_context: Option<RuntimeContext>,
    #[serde(default)]
    trigger_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopChatRequest {
    session: SessionSelector,
    /// 要终止的那个调度实例的标识。停止不是「按会话广播」的信号，必须指认具体对象：
    /// - `request_id`：这一次提交/调度的请求号（提交期还没宣布轮次时也能指认）；
    /// - `activation_id`：轮次宣布后广播的激活号；
    /// - `assistant_message_id`：本轮正在写的那条助理消息。
    /// 三者任一带上即可精确命中，全都不带则停止是空操作（找不到对象就什么都不做）。
    #[serde(default)]
    request_id: Option<String>,
    #[serde(default)]
    activation_id: Option<String>,
    #[serde(default)]
    assistant_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImReplyTarget {
    channel_id: String,
    contact_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmitChatResult {
    accepted: bool,
    duplicate: bool,
    event_id: String,
    conversation_id: String,
    trace_id: String,
    ingress: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assistant_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SendChatResult {
    conversation_id: String,
    latest_user_text: String,
    assistant_text: String,
    #[serde(default)]
    final_response_text: String,
    archived_before_send: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    assistant_message: Option<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider_prompt_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_prompt_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_prompt_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effective_prompt_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_window_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_usage_percent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_im_reply_decision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_im_reply_target: Option<RemoteImReplyTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Value>,
    /// 本轮调度实际使用的激活标识：压缩重开会换新标识，收尾事件必须与轮次开始事件一致。
    #[serde(skip_serializing_if = "Option::is_none")]
    activation_request_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopChatResult {
    aborted: bool,
    persisted: bool,
    conversation_id: Option<String>,
    #[serde(default)]
    assistant_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    assistant_message: Option<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionSelector {
    api_config_id: Option<String>,
    agent_id: String,
    #[serde(default)]
    conversation_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RemoteImReplyLengthMode {
    Normal,
    Focus,
}

/// 远程群聊当轮回复长度约束（仅进程内透传，不落盘）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImReplyLengthConstraint {
    mode: RemoteImReplyLengthMode,
    max_chars: u32,
}

/// 生成注入到当轮用户元信息层的远程群聊回复长度提醒文案；`max_chars == 0` 时返回 `None` 表示不注入。
///
/// 文案与天使之心的焦点/常规档对齐：字数只是目标量级，明确允许复杂问题适度超出，
/// 同时带上「先结论再依据、不要正反面讲解」这类行为指令——只给硬上限会让模型在字数处
/// 截断一个本该展开的分析。
fn remote_im_reply_length_prompt_block(
    constraint: RemoteImReplyLengthConstraint,
    ui_language: &str,
) -> Option<String> {
    if constraint.max_chars == 0 {
        return None;
    }
    let max_chars = constraint.max_chars;
    let lang = ui_language.trim().to_ascii_lowercase();
    let text = if lang.starts_with("en") {
        match constraint.mode {
            RemoteImReplyLengthMode::Normal => format!(
                "Keep it short — usually one or two sentences, about {max_chars} characters; go longer when it's \
genuinely complex or the user asks for more, as long as it stays clear. Give the best conclusion you hold, \
don't argue both sides, skip the reasoning."
            ),
            RemoteImReplyLengthMode::Focus => format!(
                "Start with the conclusion, then only the necessary evidence, about {max_chars} characters; expand \
if it genuinely needs more, keep it clear, don't pad or repeat. For analysis, give the best conclusion and the \
key reasoning, don't argue both sides."
            ),
        }
    } else if lang == "zh-tw" || lang == "zh-hant" {
        match constraint.mode {
            RemoteImReplyLengthMode::Normal => format!(
                "盡量簡短，通常一兩句話、約 {max_chars} 字說清；複雜或使用者要求展開時可適當超出，以講清為準。\
直接給最佳結論，不講正反面，省去推理。"
            ),
            RemoteImReplyLengthMode::Focus => format!(
                "先給結論，再給必要依據，約 {max_chars} 字為宜；確需展開可超出，講清即可，不注水、不重複。\
分析類直接給最佳結論與關鍵推理，不講正反面。"
            ),
        }
    } else {
        match constraint.mode {
            RemoteImReplyLengthMode::Normal => format!(
                "尽量简短，通常一两句话、约 {max_chars} 字说清；复杂或用户要求展开时可适当超出，以讲清为准。\
直接给最佳结论，不讲正反面，省去推理。"
            ),
            RemoteImReplyLengthMode::Focus => format!(
                "先给结论，再给必要依据，约 {max_chars} 字为宜；确需展开可超出，讲清即可，不注水、不重复。\
分析类直接给最佳结论与关键推理，不讲正反面。"
            ),
        }
    };
    Some(format!("<system-reminder>\n{text}\n</system-reminder>"))
}

/// 将远程群聊回复长度提醒（若有效）放到当轮用户元信息文本前面。
///
/// 放前面是因为提醒约束的是「怎么回话」，元信息描述的是「这是谁在什么时候说的」；
/// 两者顺序颠倒时，模型会先读到一堆身份信息才看到要求，容易把提醒当成正文的一部分。
fn append_remote_im_reply_length_to_meta_text(
    existing_meta: &str,
    constraint: Option<RemoteImReplyLengthConstraint>,
    ui_language: &str,
) -> String {
    let trimmed_existing = existing_meta.trim();
    let Some(length_block) = constraint
        .and_then(|item| remote_im_reply_length_prompt_block(item, ui_language))
    else {
        return existing_meta.to_string();
    };
    if trimmed_existing.is_empty() {
        length_block
    } else {
        format!("{length_block}\n{trimmed_existing}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RuntimeContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dispatch_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin_conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    root_conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    executor_agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model_config_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dispatch_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trusted_prompt_usage: Option<TrustedPromptUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bound_remote_im_activation_source: Option<RemoteImActivationSource>,
    /// 压缩保留消息：仅进程内传递；压缩完成后置为 ready，新调度 bootstrap 才能消费。
    #[serde(skip)]
    compaction_preserved_messages: Option<CompactionPreservedMessages>,
    #[serde(skip)]
    compaction_preserved_messages_ready: bool,
    #[serde(default)]
    remote_im_dynamic_boundary: bool,
    /// 仅进程内传递。有值时这次调度的工具循环最多跑这么多轮，0 表示沿用内部上限。
    #[serde(skip)]
    tool_round_limit: Option<usize>,
    /// 本轮所有权令牌：仅进程内传递，不进请求日志、不落盘。
    ///
    /// 前台主助理激活时写入，一路带到发送入口；那里在发请求前用它核对
    /// 「这一轮是否还持有会话所有权」——槽上令牌与它不一致，说明已被停止收走
    /// 或被新一轮接管，必须短路。
    #[serde(skip)]
    round_owner: Option<String>,
    /// 远程群聊当轮回复长度软约束（仅进程内传递，不进请求日志、不落盘）。
    #[serde(skip)]
    remote_im_reply_length_constraint: Option<RemoteImReplyLengthConstraint>,
    /// 全新上下文分界消息：队长以 `context=fresh` 发信时携带（有无计划文件都会带），
    /// 落盘时先于该事件的消息写入新块。字段名沿用 `plan_compaction`：它承载所有
    /// `context=fresh` 分界，不只是带计划文件的那种。
    /// 仅进程内传递；事件队列不落盘，重启后该批消息按普通邮件语义处理。
    #[serde(skip)]
    plan_compaction: Option<ChatMessage>,
}

/// 剥掉工具事件里的 usage：压缩前那次请求的用量不属于新会话，
/// 保留下来会被新调度当成当前占用读回来。
fn strip_history_event_usage(event: Value) -> Value {
    match event {
        Value::Object(mut map) => {
            map.remove("usage");
            Value::Object(map)
        }
        other => other,
    }
}

/// 压缩保留消息：一轮已完成但未写入旧段的 assistant 正文/思维链/工具事件。
#[derive(Debug, Clone, PartialEq)]
struct CompactionPreservedMessages {
    assistant_text: String,
    activity_reasoning_text: String,
    tool_history_events: Vec<Value>,
}

impl CompactionPreservedMessages {
    fn new(
        assistant_text: impl Into<String>,
        activity_reasoning_text: impl Into<String>,
        tool_history_events: Vec<Value>,
    ) -> Self {
        Self {
            assistant_text: assistant_text.into(),
            activity_reasoning_text: activity_reasoning_text.into(),
            // 继承到新调度的工具事件只作历史记录。事件里的 usage 属于压缩前那次请求，
            // 留着会被新调度当成当前上下文占用读回来，刚压完就立刻再判一次超限。
            tool_history_events: tool_history_events
                .into_iter()
                .map(strip_history_event_usage)
                .collect(),
        }
    }

    /// 复用现有 `estimated_tokens_for_text`，只估本组消息本身。
    fn token_usage(&self) -> u64 {
        let mut total = 0.0f64;
        total += estimated_tokens_for_text(self.assistant_text.trim());
        // 与 prepare 估算一致：reasoning 不计入 prompt 输入。
        for event in &self.tool_history_events {
            let role = event
                .get("role")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if role.eq_ignore_ascii_case("assistant") {
                if let Some(content) = event.get("content").and_then(Value::as_str) {
                    total += estimated_tokens_for_text(content);
                }
                if let Some(calls) = event.get("tool_calls").and_then(Value::as_array) {
                    for call in calls {
                        if let Some(function) = call.get("function") {
                            if let Some(name) = function.get("name").and_then(Value::as_str) {
                                total += estimated_tokens_for_text(name);
                            }
                            if let Some(arguments) =
                                function.get("arguments").and_then(Value::as_str)
                            {
                                total += estimated_tokens_for_text(arguments);
                            }
                        }
                    }
                }
            } else if role.eq_ignore_ascii_case("tool") {
                if let Some(content) = event.get("content").and_then(Value::as_str) {
                    total += estimated_tokens_for_text(content);
                }
            } else if let Some(content) = event.get("content").and_then(Value::as_str) {
                total += estimated_tokens_for_text(content);
            }
            total += 4.0;
        }
        total.ceil().max(0.0).min(u64::MAX as f64) as u64
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct TrustedPromptUsage {
    effective_prompt_tokens: u64,
    context_usage_ratio: f64,
    #[serde(default)]
    estimated: bool,
}

fn runtime_context_trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn runtime_context_new(event_source: &str, dispatch_reason: &str) -> RuntimeContext {
    RuntimeContext {
        event_source: runtime_context_trimmed(Some(event_source)),
        dispatch_reason: runtime_context_trimmed(Some(dispatch_reason)),
        ..RuntimeContext::default()
    }
}

fn runtime_context_request_id_or_new(
    runtime_context: Option<&RuntimeContext>,
    trace_id: Option<&str>,
    prefix: &str,
) -> String {
    runtime_context
        .and_then(|value| value.request_id.as_deref())
        .or(trace_id)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("{}-{}", prefix.trim(), Uuid::new_v4()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatSnapshot {
    conversation_id: String,
    latest_user: Option<ChatMessage>,
    latest_assistant: Option<ChatMessage>,
    active_message_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromptPreview {
    preamble: String,
    latest_user_text: String,
    latest_images: usize,
    latest_audios: usize,
    request_body_json: String,
    /// 本轮会挂载的工具 schema（name / description / parameters），没有工具时是空数组。
    tools_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemPromptPreview {
    system_prompt: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshModelsInput {
    #[serde(default)]
    login_provider: String,
    base_url: String,
    api_key: String,
    request_format: RequestFormat,
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default = "default_codex_auth_mode")]
    codex_auth_mode: String,
    #[serde(default = "default_codex_local_auth_path")]
    codex_local_auth_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuickGenaiChatInput {
    #[serde(default)]
    login_provider: String,
    base_url: String,
    api_key: String,
    request_format: RequestFormat,
    model: String,
    prompt: String,
    #[serde(default)]
    provider_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchModelMetadataInput {
    request_format: RequestFormat,
    model: String,
    #[serde(default)]
    base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchModelMetadataOutput {
    found: bool,
    fuzzy_match: bool,
    provider_name: Option<String>,
    provider_api: Option<String>,
    matched_model_id: Option<String>,
    context_window_tokens: Option<u32>,
    max_output_tokens: Option<u32>,
    enable_image: Option<bool>,
    enable_tools: Option<bool>,
    enable_audio: Option<bool>,
    enable_video: Option<bool>,
    reasoning: Option<bool>,
    #[serde(default)]
    reasoning_effort_options: Vec<String>,
    documentation_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestEmbeddingConnectionInput {
    base_url: String,
    api_key: String,
    request_format: RequestFormat,
    model: String,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestEmbeddingConnectionResult {
    vector_dim: usize,
    elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestRerankConnectionInput {
    base_url: String,
    api_key: String,
    request_format: RequestFormat,
    model: String,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    documents: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestRerankConnectionResult {
    result_count: usize,
    elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestVoiceConnectionInput {
    base_url: String,
    api_key: String,
    request_format: RequestFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestVoiceConnectionResult {
    elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckToolsStatusInput {
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    api_config_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToolLoadStatus {
    id: String,
    status: String,
    detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PermissionCatalogItem {
    name: String,
    description: String,
    #[serde(default)]
    group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PermissionCatalog {
    builtin_tools: Vec<PermissionCatalogItem>,
    skills: Vec<PermissionCatalogItem>,
    mcp_tools: Vec<PermissionCatalogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrontendToolFunctionDefinition {
    name: String,
    description: String,
    parameters: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrontendToolDefinition {
    #[serde(rename = "type")]
    kind: String,
    function: FrontendToolFunctionDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImageTextCacheStats {
    entries: usize,
    total_chars: usize,
    latest_updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct OpenAIModelListItem {
    id: String,
}

#[derive(Debug, Clone, Deserialize)]
struct OpenAIModelListResponse {
    data: Vec<OpenAIModelListItem>,
}

#[derive(Debug, Clone, Deserialize)]
struct GeminiNativeModelListItem {
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GeminiNativeModelListResponse {
    #[serde(default)]
    models: Vec<GeminiNativeModelListItem>,
}

#[derive(Debug, Clone, Deserialize)]
struct AnthropicModelListItem {
    id: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AnthropicModelListResponse {
    #[serde(default)]
    data: Vec<AnthropicModelListItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssistantDeltaEvent {
    delta: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    activation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phase_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default, skip_deserializing)]
    stream_cache: Option<ConversationStreamRuntimeCacheSnapshot>,
}

fn round_completed_delta_event(
    conversation_id: &str,
    request_id: Option<&str>,
    assistant_text: &str,
    assistant_message: Option<&ChatMessage>,
) -> AssistantDeltaEvent {
    let normalized_request_id = request_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let message = serde_json::json!({
        "conversationId": conversation_id.trim(),
        "activationId": normalized_request_id,
        "requestId": normalized_request_id,
        "assistantText": assistant_text,
        "archivedBeforeSend": false,
        "assistantMessage": assistant_message,
    })
    .to_string();
    AssistantDeltaEvent {
        delta: String::new(),
        kind: Some("round_completed".to_string()),
        request_id: normalized_request_id.clone(),
        activation_id: normalized_request_id,
        phase_id: None,
        reason: Some("context_compaction_boundary".to_string()),
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: Some(message),
        stream_cache: None,
    }
}

#[derive(Clone)]
struct ActiveChatViewBinding {
    window_label: String,
    binding_id: String,
    conversation_id: String,
    delta_channel: tauri::ipc::Channel<AssistantDeltaEvent>,
}

#[derive(Debug, Clone)]
struct ConversationListActivityMark {
    activity: String,
    failed_message: Option<String>,
    completed_at: Option<String>,
}

#[cfg(test)]
mod compaction_preserved_messages_tests {
    use super::*;

    #[test]
    fn compaction_preserved_messages_token_usage_should_be_stable() {
        let group = CompactionPreservedMessages::new(
            "hello",
            "think",
            vec![
                serde_json::json!({
                    "role":"assistant",
                    "content": null,
                    "tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"a\"}"}}]
                }),
                serde_json::json!({"role":"tool","tool_call_id":"c1","content":"body"}),
            ],
        );
        let a = group.token_usage();
        let b = group.token_usage();
        assert_eq!(a, b);
        assert!(a > 0);
    }
}
