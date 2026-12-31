#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationPromptRevisions {
    conversation_revision: u64,
    prompt_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AbstractConversationMessageProjection {
    stable_message_id: String,
    created_at: String,
    role: String,
    #[serde(default)]
    prompt_role: Option<String>,
    semantic_kind: String,
    #[serde(default)]
    speaker_agent_id: Option<String>,
    text_part_count: usize,
    extra_text_block_count: usize,
    image_part_count: usize,
    audio_part_count: usize,
    attachment_refs: Vec<String>,
    tool_call_count: usize,
    mcp_call_count: usize,
    has_provider_meta: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationPromptSnapshot {
    conversation_id: String,
    agent_id: String,
    revisions: ConversationPromptRevisions,
    core_prompt: String,
    environment_prompt: String,
    abstract_messages: Vec<AbstractConversationMessageProjection>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PromptUsageResolution {
    effective_prompt_tokens: u64,
    usage_ratio: f64,
    estimated_prompt_tokens: Option<u64>,
    source: &'static str,
}

#[derive(Debug, Clone)]
struct AbstractMessageProjectionCacheEntry {
    revision: u64,
    messages: Vec<AbstractConversationMessageProjection>,
}

#[derive(Debug, Default)]
struct ConversationPromptService;

/// 估算用的工具定义：读当前配置后走与装配完全相同的解析，读不到就降级为不挂工具。
fn resolve_estimate_tool_definitions(
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    app_state: Option<&AppState>,
    tool_session_id: &str,
) -> Vec<ProviderToolDefinition> {
    let Some(state) = app_state else {
        return Vec::new();
    };
    match state_read_config_cached(state) {
        Ok(app_config) => resolve_runtime_tool_definitions(
            &app_config,
            selected_api,
            agent,
            Some(state),
            tool_session_id,
        ),
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 读取配置失败，本轮不估算工具开销 原因={err}"
            ));
            Vec::new()
        }
    }
}

fn conversation_prompt_service() -> &'static ConversationPromptService {
    static SERVICE: OnceLock<ConversationPromptService> = OnceLock::new();
    SERVICE.get_or_init(ConversationPromptService::default)
}

fn prompt_usage_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|item| u64::try_from(item).ok()))
}

fn prompt_usage_f64(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|item| item as f64))
        .or_else(|| value.as_u64().map(|item| item as f64))
        .filter(|item| item.is_finite())
}

fn prompt_usage_meta_u64(provider_meta: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| provider_meta.get(*key).and_then(prompt_usage_u64))
        .or_else(|| {
            provider_meta.get("usage").and_then(|usage| {
                keys.iter()
                    .find_map(|key| usage.get(*key).and_then(prompt_usage_u64))
            })
        })
        .filter(|value| *value > 0)
}

fn prompt_usage_meta_f64(provider_meta: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| provider_meta.get(*key).and_then(prompt_usage_f64))
        .or_else(|| {
            provider_meta.get("usage").and_then(|usage| {
                keys.iter()
                    .find_map(|key| usage.get(*key).and_then(prompt_usage_f64))
            })
        })
        .filter(|value| *value > 0.0)
}

fn prompt_usage_tokens_from_provider_meta(provider_meta: &Value) -> Option<(u64, &'static str)> {
    if let Some(value) = prompt_usage_meta_u64(provider_meta, &["effectivePromptTokens"]) {
        return Some((value, "assistant_message_effective_prompt_tokens"));
    }
    if let Some(value) = prompt_usage_meta_u64(provider_meta, &["providerPromptTokens"]) {
        return Some((value, "assistant_message_provider_prompt_tokens"));
    }
    if let Some(value) = prompt_usage_meta_u64(
        provider_meta,
        &["promptTokens", "prompt_tokens", "inputTokens", "input_tokens"],
    ) {
        return Some((value, "assistant_message_usage_prompt_tokens"));
    }
    prompt_usage_tokens_from_context_breakdown(provider_meta)
        .map(|value| (value, "assistant_message_context_breakdown"))
}

/// `contextBreakdown` 是真实 prompt tokens 按字符比例切出来的三项，三项之和就是那一轮的输入量。
///
/// 工具循环收口只落这份拆分、不落 `providerPromptTokens` 时，判压缩的那一侧读不到总量，
/// 会退回本地估算；估算对工具轮能少算一半，压缩就永远不触发。这里按拆分把总量补回来。
fn prompt_usage_tokens_from_context_breakdown(provider_meta: &Value) -> Option<u64> {
    let breakdown = provider_meta.get("contextBreakdown")?;
    let mut total = 0u64;
    let mut found = false;
    for key in ["systemTokens", "toolsTokens", "messageTokens"] {
        if let Some(value) = breakdown.get(key).and_then(prompt_usage_u64) {
            total = total.saturating_add(value);
            found = true;
        }
    }
    (found && total > 0).then_some(total)
}

fn prompt_usage_ratio_from_provider_meta(provider_meta: &Value) -> Option<(f64, &'static str)> {
    if let Some(value) = prompt_usage_meta_f64(provider_meta, &["contextUsageRatio"]) {
        return Some((value, "assistant_message_context_usage_ratio"));
    }
    prompt_usage_meta_f64(provider_meta, &["contextUsagePercent"])
        .map(|value| (value / 100.0, "assistant_message_context_usage_percent"))
}

fn prompt_usage_resolution_from_provider_meta(
    provider_meta: &Value,
    selected_api: &ApiConfig,
) -> Option<PromptUsageResolution> {
    let context_window = f64::from(selected_api.context_window_tokens.max(1));
    if let Some((value, source)) = prompt_usage_tokens_from_provider_meta(provider_meta) {
        let usage_ratio = prompt_usage_ratio_from_provider_meta(provider_meta)
            .map(|(ratio, _)| ratio)
            .unwrap_or_else(|| value as f64 / context_window);
        return Some(PromptUsageResolution {
            effective_prompt_tokens: value,
            usage_ratio,
            estimated_prompt_tokens: None,
            source,
        });
    }
    prompt_usage_ratio_from_provider_meta(provider_meta).map(|(value, source)| {
        PromptUsageResolution {
            effective_prompt_tokens: (value * context_window)
                .round()
                .clamp(0.0, u64::MAX as f64) as u64,
            usage_ratio: value,
            estimated_prompt_tokens: None,
            source,
        }
    })
}

/// 从最新一组消息的工具事件倒序取最后一个带真实用量的调用事件。
///
/// 用量 8 元组与 `core_provider_calls.rs` 的 `usage_value_to_usage_octuple` 同一契约（`u[0]` 为输入）。
/// 工具事件不再写 `usage` 对象——两套并行口径早晚会打架，所以这里只认 `u`。
///
/// 返回 (prompt_tokens, context_window)；`u` 里没有窗口，第二个恒为 `None`，
/// 由调用方决定回退（展示侧用 API 配置窗口，落盘侧用会话选中配置的窗口）。
/// 这里不猜窗口：猜出来的占用率比没有更糟。
fn resolve_tool_call_usage(tool_call: &[Value]) -> Option<(u64, Option<u64>)> {
    tool_call.iter().rev().find_map(|event| {
        let prompt_tokens = event
            .get("u")
            .and_then(Value::as_array)
            .and_then(|quad| quad.first())
            .and_then(Value::as_u64)
            .filter(|value| *value > 0)?;
        Some((prompt_tokens, None))
    })
}

fn prompt_usage_resolution_from_tool_events(
    tool_call: &Option<Vec<Value>>,
    selected_api: &ApiConfig,
) -> Option<PromptUsageResolution> {
    let (prompt_tokens, event_window) = resolve_tool_call_usage(tool_call.as_deref()?)?;
    let event_window = event_window.unwrap_or(u64::from(selected_api.context_window_tokens.max(1)));
    Some(PromptUsageResolution {
        effective_prompt_tokens: prompt_tokens,
        usage_ratio: prompt_tokens as f64 / (event_window as f64).max(1.0),
        estimated_prompt_tokens: None,
        source: "assistant_tool_event_prompt_tokens",
    })
}

fn abstract_message_projection_cache(
) -> &'static Mutex<std::collections::HashMap<String, AbstractMessageProjectionCacheEntry>> {
    static CACHE: OnceLock<
        Mutex<std::collections::HashMap<String, AbstractMessageProjectionCacheEntry>>,
    > = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn stable_revision_hash(parts: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish()
}

fn stable_revision_hash_json<T: Serialize>(value: &T) -> u64 {
    match serde_json::to_string(value) {
        Ok(text) => stable_revision_hash(&[text.as_str()]),
        Err(err) => stable_revision_hash(&[format!("serde_error:{err}").as_str()]),
    }
}

fn flatten_system_prompt_blocks(blocks: &[String]) -> String {
    let normalized = blocks
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    build_system_prompt_text_uncached(&normalized)
}

fn abstract_message_projection_semantic_kind(message: &ChatMessage, agent_id: &str) -> String {
    if is_context_compaction_message(message, &message.role) {
        let kind = message
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("message_meta").or_else(|| meta.get("messageMeta")))
            .and_then(|meta| meta.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("context_compaction");
        return kind.to_string();
    }
    if remote_im_contact_key_from_message(message).is_some() {
        return "remote_im".to_string();
    }
    if message.tool_call.as_ref().map(|items| !items.is_empty()).unwrap_or(false) {
        return "tool_carrier".to_string();
    }
    let Some(prompt_role) = prompt_role_for_message(message, agent_id) else {
        return "non_prompt".to_string();
    };
    if prompt_role == "assistant" && message.role == "user" {
        return "system_persona_message".to_string();
    }
    "standard".to_string()
}

fn build_abstract_message_projection(
    message: &ChatMessage,
    agent_id: &str,
) -> AbstractConversationMessageProjection {
    let mut text_part_count = 0usize;
    let mut image_part_count = 0usize;
    let mut audio_part_count = 0usize;
    let mut attachment_refs = Vec::<String>::new();
    for part in &message.parts {
        match part {
            MessagePart::Text { .. } => text_part_count += 1,
            MessagePart::Image { name, .. } => {
                image_part_count += 1;
                if let Some(name) = name.as_ref().map(|value| value.trim()).filter(|value| !value.is_empty()) {
                    attachment_refs.push(name.to_string());
                }
            }
            MessagePart::Audio { name, .. } => {
                audio_part_count += 1;
                if let Some(name) = name.as_ref().map(|value| value.trim()).filter(|value| !value.is_empty()) {
                    attachment_refs.push(name.to_string());
                }
            }
            MessagePart::Attachment { path, mime, name } => {
                if message_attachment_kind(mime) == "image" {
                    image_part_count += 1;
                } else if message_attachment_kind(mime) == "audio" {
                    audio_part_count += 1;
                }
                attachment_refs.push(if name.trim().is_empty() {
                    path.clone()
                } else {
                    name.clone()
                });
            }
        }
    }
    if let Some(meta) = message.provider_meta.as_ref() {
        attachment_refs.extend(provider_meta_attachment_relative_paths(meta));
    }
    AbstractConversationMessageProjection {
        stable_message_id: message.id.clone(),
        created_at: message.created_at.clone(),
        role: message.role.clone(),
        prompt_role: prompt_role_for_message(message, agent_id),
        semantic_kind: abstract_message_projection_semantic_kind(message, agent_id),
        speaker_agent_id: message.speaker_agent_id.clone(),
        text_part_count,
        extra_text_block_count: message.extra_text_blocks.len(),
        image_part_count,
        audio_part_count,
        attachment_refs,
        tool_call_count: message.tool_call.as_ref().map(|items| items.len()).unwrap_or(0),
        mcp_call_count: message.mcp_call.as_ref().map(|items| items.len()).unwrap_or(0),
        has_provider_meta: message.provider_meta.is_some(),
    }
}

impl ConversationPromptService {
    fn trusted_prompt_usage_from_real_usage(
        &self,
        usage: PromptUsageResolution,
    ) -> Option<TrustedPromptUsage> {
        if usage.estimated_prompt_tokens.is_some() {
            return None;
        }
        Some(TrustedPromptUsage {
            effective_prompt_tokens: usage.effective_prompt_tokens,
            context_usage_ratio: usage.usage_ratio,
            estimated: false,
        })
    }

    fn trusted_prompt_usage_from_tokens(
        &self,
        effective_prompt_tokens: u64,
        selected_api: &ApiConfig,
        estimated: bool,
    ) -> Option<TrustedPromptUsage> {
        if effective_prompt_tokens == 0 {
            return None;
        }
        Some(TrustedPromptUsage {
            effective_prompt_tokens,
            context_usage_ratio: effective_prompt_tokens as f64
                / f64::from(selected_api.context_window_tokens.max(1)),
            estimated,
        })
    }

    fn prompt_usage_from_runtime_usage(
        &self,
        usage: TrustedPromptUsage,
        trusted_source: &'static str,
    ) -> PromptUsageResolution {
        PromptUsageResolution {
            effective_prompt_tokens: usage.effective_prompt_tokens,
            usage_ratio: usage.context_usage_ratio,
            estimated_prompt_tokens: usage.estimated.then_some(usage.effective_prompt_tokens),
            source: if usage.estimated {
                "estimated_prompt_tokens"
            } else {
                trusted_source
            },
        }
    }

    fn prime_runtime_trusted_prompt_usage(
        &self,
        runtime_context: &mut RuntimeContext,
        conversation: &Conversation,
        prepared: &PreparedPrompt,
        selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
    ) -> PromptUsageResolution {
        if let Some(usage) = runtime_context.trusted_prompt_usage {
            return self.prompt_usage_from_runtime_usage(usage, "trusted_prompt_usage");
        }
        if let Some(usage) = self.latest_real_prompt_usage(conversation, selected_api) {
            runtime_context.trusted_prompt_usage =
                self.trusted_prompt_usage_from_real_usage(usage);
            return usage;
        }
        let usage =
            self.resolve_prompt_usage_from_estimate(prepared, selected_api, tool_definitions);
        runtime_context.trusted_prompt_usage = self.trusted_prompt_usage_from_tokens(
            usage.effective_prompt_tokens,
            selected_api,
            true,
        );
        usage
    }

    /// 把本轮播种的用量交给工具循环用的共享槽。
    ///
    /// 时机很重要：三道压缩闸门里有两条（状态 5 续调前、状态 6 即时）读的是这份共享值，
    /// 播种必须发生在第一次闸门之前——放到整轮跑完之后再写，写进的是一份已经没人再读的
    /// 槽，整轮闸门只能拿本地估算判断。
    ///
    /// 不覆盖已有的真实值：共享槽里已经躺着一份模型报过的真实用量时，本轮播种的估算
    /// （历史里最新一组消息没有真实用量时就会是估算）不许把它盖掉。
    fn seed_shared_trusted_prompt_usage(
        &self,
        trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
        runtime_context: &RuntimeContext,
    ) {
        let Some(incoming) = runtime_context.trusted_prompt_usage else {
            return;
        };
        let mut guard = cache_lock_recover("trusted_prompt_usage", trusted_prompt_usage);
        if guard.map(|existing| !existing.estimated).unwrap_or(false) {
            return;
        }
        *guard = Some(incoming);
    }

    /// 只给测试用的便捷包装：丢掉「base 是否来自共享槽」这个附加答案。
    ///
    /// 生产侧一律调带 `_tagged` 的版本，状态 5 续调前要用那个信号决定增量是否叠加。
    #[cfg(test)]
    fn resolve_shared_trusted_prompt_usage_or_estimate(
        &self,
        trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
        prepared: &PreparedPrompt,
        selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
    ) -> PromptUsageResolution {
        self.resolve_shared_trusted_prompt_usage_or_estimate_tagged(
            trusted_prompt_usage,
            prepared,
            selected_api,
            tool_definitions,
        )
        .0
    }

    /// 同一次解析，额外回答「base 是不是来自共享槽」。
    ///
    /// 状态 5 续调前要用这个信号决定「本轮新增工具结果的增量要不要加」：槽里有值时 base 来自
    /// 上一次请求的真实/估算用量，里面一个本轮工具结果都没有，增量是唯一能把它算进去的途径；
    /// 槽里没值时 base 是 `prepared` 的整包估算，工具结果已经在里面，再加一遍就是重复计算。
    ///
    /// 判据不能退回去看 `source`：`source == "estimated_prompt_tokens"` 同时覆盖「槽没值的整包估算」
    /// 与「槽里存的是上一次估算值」两种情况，后者仍然需要加增量。
    fn resolve_shared_trusted_prompt_usage_or_estimate_tagged(
        &self,
        trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
        prepared: &PreparedPrompt,
        selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
    ) -> (PromptUsageResolution, bool) {
        let guard = cache_lock_recover("trusted_prompt_usage", trusted_prompt_usage);
        if let Some(usage) = *guard {
            return (
                self.prompt_usage_from_runtime_usage(usage, "trusted_prompt_usage"),
                true,
            );
        }
        drop(guard);
        (
            self.resolve_prompt_usage_from_estimate(prepared, selected_api, tool_definitions),
            false,
        )
    }

    /// 在既有用量上叠加一段估算增量（工具结果这类「还没有被任何一次请求计过」的文本）。
    ///
    /// 增量为 0 时原样返回，连 `source` 都不改：没有增量就不该把真实用量标成估算值。
    fn add_estimated_prompt_tokens_to_usage(
        &self,
        usage: PromptUsageResolution,
        additional_tokens: u64,
        selected_api: &ApiConfig,
        source: &'static str,
    ) -> PromptUsageResolution {
        if additional_tokens == 0 {
            return usage;
        }
        let effective_prompt_tokens = usage
            .effective_prompt_tokens
            .saturating_add(additional_tokens);
        PromptUsageResolution {
            effective_prompt_tokens,
            usage_ratio: effective_prompt_tokens as f64
                / f64::from(selected_api.context_window_tokens.max(1)),
            estimated_prompt_tokens: Some(effective_prompt_tokens),
            source,
        }
    }

    fn refresh_shared_trusted_prompt_usage(
        &self,
        trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
        provider_prompt_tokens: Option<u64>,
        selected_api: &ApiConfig,
    ) {
        let Some(next) = provider_prompt_tokens
            .filter(|value| *value > 0)
            .and_then(|value| self.trusted_prompt_usage_from_tokens(value, selected_api, false))
        else {
            return;
        };
        let mut guard = cache_lock_recover("trusted_prompt_usage", trusted_prompt_usage);
        *guard = Some(next);
    }

    fn update_runtime_trusted_prompt_usage_from_request(
        &self,
        runtime_context: &mut RuntimeContext,
        provider_prompt_tokens: Option<u64>,
        estimated_prompt_tokens: Option<u64>,
        selected_api: &ApiConfig,
    ) {
        let next = provider_prompt_tokens
            .filter(|value| *value > 0)
            .and_then(|value| self.trusted_prompt_usage_from_tokens(value, selected_api, false))
            .or_else(|| {
                estimated_prompt_tokens
                    .filter(|value| *value > 0)
                    .and_then(|value| self.trusted_prompt_usage_from_tokens(value, selected_api, true))
            });
        if let Some(next) = next {
            runtime_context.trusted_prompt_usage = Some(next);
        }
    }

    fn store_shared_prompt_usage_resolution(
        &self,
        trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
        usage: &PromptUsageResolution,
        selected_api: &ApiConfig,
    ) {
        let Some(next) = self.trusted_prompt_usage_from_tokens(
            usage.effective_prompt_tokens,
            selected_api,
            usage.estimated_prompt_tokens.is_some(),
        ) else {
            return;
        };
        let mut guard = cache_lock_recover("trusted_prompt_usage", trusted_prompt_usage);
        *guard = Some(next);
    }

    fn latest_real_prompt_usage(
        &self,
        conversation: &Conversation,
        selected_api: &ApiConfig,
    ) -> Option<PromptUsageResolution> {
        for message in conversation.messages.iter().rev() {
            if is_context_compaction_message(message, &message.role) {
                return None;
            }
            if message.role.trim() != "assistant" {
                continue;
            }
            // 只取最新一组消息：meta 优先，其次工具事件倒序取最后有效；
            // 组内没有真实用量 → None，不往前翻更早的消息（缺值时走本地估算）。
            let from_meta = message
                .provider_meta
                .as_ref()
                .and_then(|meta| prompt_usage_resolution_from_provider_meta(meta, selected_api));
            let from_events =
                prompt_usage_resolution_from_tool_events(&message.tool_call, selected_api);
            return from_meta.or(from_events);
        }
        None
    }

    fn estimate_prepared_prompt_tokens(
        &self,
        prepared: &PreparedPrompt,
        _selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
    ) -> u64 {
        let mut total = 0.0f64;
        let preamble_tokens = estimated_tokens_for_text(&prepared.preamble);
        total += preamble_tokens;
        let mut history_overhead = 0.0f64;
        let mut history_text = 0.0f64;
        let mut history_tool_calls = 0.0f64;
        for hm in &prepared.history_messages {
            history_overhead += 4.0;  // 每条消息格式化开销
            history_text += estimated_tokens_for_text(&hm.text);
            for block in &hm.extra_text_blocks {
                history_text += estimated_tokens_for_text(block);
            }
            if let Some(v) = hm.user_time_text.as_deref() {
                history_text += estimated_tokens_for_text(v);
            }
            // reasoning_content 是输出，不算输入 token
            if let Some(calls) = hm.tool_calls.as_ref() {
                // 只算 function.name + function.arguments，不算 call_id/id/type
                for call in calls {
                    if let Some(function) = call.get("function") {
                        if let Some(name) = function.get("name").and_then(|v| v.as_str()) {
                            history_tool_calls += estimated_tokens_for_text(name);
                        }
                        if let Some(arguments) = function.get("arguments").and_then(|v| v.as_str()) {
                            history_tool_calls += estimated_tokens_for_text(arguments);
                        }
                    }
                }
            }
        }
        total += history_overhead + history_text + history_tool_calls;
        runtime_log_debug(format!(
            "[聊天] 前置={:.0} 历史数={} 开销={:.0} 文本={:.0} 工具调用数={:.0} 累计总数={:.0}",
            preamble_tokens,
            prepared.history_messages.len(),
            history_overhead,
            history_text,
            history_tool_calls,
            total,
        ));
        for text_block in prepared_prompt_latest_user_text_blocks(prepared) {
            total += estimated_tokens_for_text(&text_block);
        }
        total += prepared.latest_images.len() as f64 * 280.0;
        total += prepared.latest_audios.len() as f64 * 320.0;

        // 工具开销：整份工具定义序列化一次再编码，不逐条累加。
        // 去重由装配层保证（`resolve_legal_runtime_tools` 已按 name 收口），这里不再重复。
        let mut tool_tokens = 0.0f64;
        if !tool_definitions.is_empty() {
            match serde_json::to_string(tool_definitions) {
                Ok(serialized) => tool_tokens = estimated_tokens_for_text(&serialized),
                Err(err) => runtime_log_warn(format!(
                    "[聊天] 工具定义序列化失败，工具开销不计入估算 数量={} 原因={err}",
                    tool_definitions.len()
                )),
            }
        }
        total += tool_tokens;
        runtime_log_debug(format!(
            "[聊天] 工具数={} 工具用量={tool_tokens:.0}",
            tool_definitions.len()
        ));

        total.ceil().max(0.0).min(u64::MAX as f64) as u64
    }

    fn resolve_prompt_usage_from_estimate(
        &self,
        prepared: &PreparedPrompt,
        selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
    ) -> PromptUsageResolution {
        let context_window = f64::from(selected_api.context_window_tokens.max(1));
        let estimated_prompt_tokens =
            self.estimate_prepared_prompt_tokens(prepared, selected_api, tool_definitions);
        PromptUsageResolution {
            effective_prompt_tokens: estimated_prompt_tokens,
            usage_ratio: estimated_prompt_tokens as f64 / context_window,
            estimated_prompt_tokens: Some(estimated_prompt_tokens),
            source: "estimated_prompt_tokens",
        }
    }

    fn resolve_prompt_usage(
        &self,
        prepared: &PreparedPrompt,
        selected_api: &ApiConfig,
        tool_definitions: &[ProviderToolDefinition],
        conversation: &Conversation,
    ) -> PromptUsageResolution {
        if let Some(usage) = self.latest_real_prompt_usage(conversation, selected_api) {
            return usage;
        }
        self.resolve_prompt_usage_from_estimate(prepared, selected_api, tool_definitions)
    }

    fn build_prompt_revisions(
        &self,
        conversation: &Conversation,
        core_prompt: &str,
        environment_prompt: &str,
        abstract_messages: &[AbstractConversationMessageProjection],
    ) -> ConversationPromptRevisions {
        let conversation_revision = stable_revision_hash_json(&serde_json::json!({
            "conversation_id": conversation.id,
            "updated_at": conversation.updated_at,
            "message_count": conversation.messages.len(),
            "abstract_messages": abstract_messages,
        }));
        let prompt_revision = stable_revision_hash(&[core_prompt, environment_prompt]);
        ConversationPromptRevisions {
            conversation_revision,
            prompt_revision,
        }
    }

    fn get_or_build_abstract_message_projection(
        &self,
        state: Option<&AppState>,
        conversation: &Conversation,
        agent: &AgentProfile,
    ) -> Vec<AbstractConversationMessageProjection> {
        let cache_key = format!(
            "scope={}|conversation_id={}|agent_id={}",
            prompt_cache_scope_key(state),
            conversation.id.trim(),
            agent.id.trim()
        );
        let source_messages = match find_last_context_compaction_index(&conversation.messages, &agent.id)
        {
            Some(boundary) => &conversation.messages[boundary..],
            None => conversation.messages.as_slice(),
        };
        let projection_revision = stable_revision_hash_json(&serde_json::json!({
            "updated_at": conversation.updated_at,
            "messages": source_messages,
        }));
        {
            let cache = cache_lock_recover(
                "abstract_message_projection_cache",
                abstract_message_projection_cache(),
            );
            if let Some(entry) = cache.get(&cache_key) {
                if entry.revision == projection_revision {
                    return entry.messages.clone();
                }
            }
        }
        let messages = source_messages
            .iter()
            .map(|message| build_abstract_message_projection(message, &agent.id))
            .collect::<Vec<_>>();
        let mut cache = cache_lock_recover(
            "abstract_message_projection_cache",
            abstract_message_projection_cache(),
        );
        cache.insert(
            cache_key,
            AbstractMessageProjectionCacheEntry {
                revision: projection_revision,
                messages: messages.clone(),
            },
        );
        messages
    }

    fn build_prompt_snapshot(
        &self,
        state: Option<&AppState>,
        mode_label: &str,
        conversation: &Conversation,
        agent: &AgentProfile,
        agents: &[AgentProfile],
        ui_language: &str,
        selected_api: Option<&ApiConfig>,
        fixed_system_prompt_text: &str,
        user_profile_memory_block: Option<&str>,
        terminal_block: Option<&str>,
        system_preamble_blocks: &[String],
        chat_overrides: Option<&ChatPromptOverrides>,
    ) -> ConversationPromptSnapshot {
        let agent_snapshot =
            get_or_build_agent_system_prompt_snapshot(state, agent, agents, ui_language);
        let prompt_origin_scope = chat_overrides
            .and_then(|overrides| {
                runtime_tool_origin_scope_from_activation_sources(
                    &overrides.remote_im_activation_sources,
                )
            })
            .or_else(|| {
                state.map(|app_state| {
                    runtime_tool_origin_scope_from_conversation(app_state, conversation)
                })
            })
            .unwrap_or(RuntimeToolOriginScope::Unknown);
        let mut prompt_runtime_policy = RuntimeToolPolicy::from_conversation(Some(conversation));
        if prompt_origin_scope != RuntimeToolOriginScope::Unknown {
            prompt_runtime_policy.origin_scope = prompt_origin_scope;
        }
        // 工具陈列统一收进一个 <tools> 容器；容器外的段落按原顺序留在 prompt_rule_blocks 里。
        let mut prompt_rule_blocks = Vec::<String>::new();
        prompt_rule_blocks.push(build_system_reminder_rule_block());
        prompt_rule_blocks.push(build_memory_rag_rule_block());
        let mut tool_entries = Vec::<(String, String)>::new();
        let mut deferred_tool_entries = Vec::<(String, String)>::new();
        let mut timer_entries = Vec::<(String, String)>::new();
        let mut browser_entries = Vec::<(String, String)>::new();
        let mut code_execution_entries = Vec::<(String, String)>::new();
        for (rule_id, text) in agent_snapshot.agent_tool_rule_blocks.iter().cloned() {
            match rule_id.as_str() {
                // timer / browser / code_execution 还要按会话运行态再筛一次，先单独收着；它们可能有多条陈列。
                "timer" => timer_entries.push((rule_id, text)),
                "browser" => browser_entries.push((rule_id, text)),
                "code_execution" => code_execution_entries.push((rule_id, text)),
                _ => deferred_tool_entries.push((rule_id, text)),
            }
        }
        if builtin_tool_prompt_rule_allowed_in_runtime(
            "timer",
            prompt_runtime_policy.origin_scope,
            prompt_runtime_policy.conversation_resolved,
            prompt_runtime_policy.local_conversation,
            prompt_runtime_policy.delegate_conversation,
            prompt_runtime_policy.remote_reply_delegate,
            prompt_runtime_policy.contact_send_files_allowed,
            prompt_runtime_policy.deep_recall_delegate,
        ) {
            tool_entries.extend(timer_entries);
        }
        // 浏览器工具只在本地会话挂载（LocalConversation 档），规则块跟着同一判据走：
        // 远程会话看不到浏览器面板，也不该背这套浏览器规则。
        if builtin_tool_prompt_rule_allowed_in_runtime(
            "browser",
            prompt_runtime_policy.origin_scope,
            prompt_runtime_policy.conversation_resolved,
            prompt_runtime_policy.local_conversation,
            prompt_runtime_policy.delegate_conversation,
            prompt_runtime_policy.remote_reply_delegate,
            prompt_runtime_policy.contact_send_files_allowed,
            prompt_runtime_policy.deep_recall_delegate,
        ) {
            tool_entries.extend(browser_entries);
        }
        // code_execution 只在本地主会话挂载（LocalMainChatOnly 档），
        // 追问、队员与远程会话不该背这套 Python 脚本规则。
        if prompt_runtime_policy.main_chat_conversation
            && builtin_tool_prompt_rule_allowed_in_runtime(
                "code_execution",
                prompt_runtime_policy.origin_scope,
                prompt_runtime_policy.conversation_resolved,
                prompt_runtime_policy.local_conversation,
                prompt_runtime_policy.delegate_conversation,
                prompt_runtime_policy.remote_reply_delegate,
                prompt_runtime_policy.contact_send_files_allowed,
                prompt_runtime_policy.deep_recall_delegate,
            )
        {
            tool_entries.extend(code_execution_entries);
        }
        if builtin_tool_prompt_rule_allowed_in_runtime(
            "deeprecall",
            prompt_runtime_policy.origin_scope,
            prompt_runtime_policy.conversation_resolved,
            prompt_runtime_policy.local_conversation,
            prompt_runtime_policy.delegate_conversation,
            prompt_runtime_policy.remote_reply_delegate,
            prompt_runtime_policy.contact_send_files_allowed,
            prompt_runtime_policy.deep_recall_delegate,
        ) {
            for text in build_builtin_tool_rule_block("deeprecall", ToolRuleOptions::default()) {
                tool_entries.push(("deeprecall".to_string(), text));
            }
        }
        if builtin_tool_prompt_rule_allowed_in_origin("goal", prompt_origin_scope) {
            for text in build_builtin_tool_rule_block("goal", ToolRuleOptions::default()) {
                tool_entries.push(("goal".to_string(), text));
            }
        }
        let plan_tool_enabled = builtin_tool_prompt_rule_allowed_in_runtime(
            "plan",
            prompt_runtime_policy.origin_scope,
            prompt_runtime_policy.conversation_resolved,
            prompt_runtime_policy.local_conversation,
            prompt_runtime_policy.delegate_conversation,
            prompt_runtime_policy.remote_reply_delegate,
            prompt_runtime_policy.contact_send_files_allowed,
            prompt_runtime_policy.deep_recall_delegate,
        );
        tool_entries.extend(build_question_and_planning_rule_blocks(
            state,
            conversation,
            plan_tool_enabled,
        ));
        if builtin_tool_prompt_rule_allowed_in_origin("update_todo", prompt_origin_scope) {
            for text in build_builtin_tool_rule_block("update_todo", ToolRuleOptions::default()) {
                tool_entries.push(("update_todo".to_string(), text));
            }
        }
        // 章节标记只在本地主会话挂载，规则块跟着同一判据走。
        if conversation.conversation_kind.trim() == CONVERSATION_KIND_CHAT
            && !conversation_is_remote_im_contact(conversation)
            && builtin_tool_prompt_rule_allowed_in_origin("mark_chapter", prompt_origin_scope)
        {
            for text in build_builtin_tool_rule_block("mark_chapter", ToolRuleOptions::default()) {
                tool_entries.push(("mark_chapter".to_string(), text));
            }
        }
        // 看板只在本地主会话挂载，规则块跟着同一判据走：
        // 远程会话虽然也可能是队长，但它没有本地看板，不该背这套规则。
        if conversation.conversation_kind.trim() == CONVERSATION_KIND_CHAT
            && !conversation_is_remote_im_contact(conversation)
            && builtin_tool_prompt_rule_allowed_in_origin("kanban", prompt_origin_scope)
        {
            for text in build_builtin_tool_rule_block("kanban", ToolRuleOptions::default()) {
                tool_entries.push(("kanban".to_string(), text));
            }
        }
        tool_entries.extend(deferred_tool_entries);
        let meme_rule_enabled = builtin_tool_ids_for_prompt_rule("meme")
            .into_iter()
            .any(|tool_id| {
                agent_builtin_tool_enabled(Some(agent), tool_id)
            });
        if meme_rule_enabled
            && builtin_tool_prompt_rule_allowed_in_origin("meme", prompt_origin_scope)
        {
            for text in meme_prompt_rule_block(state, agent.id.trim()) {
                tool_entries.push(("meme".to_string(), text));
            }
        }
        let contact_prompt_rule_enabled = (conversation_is_remote_im_contact(conversation)
            || chat_overrides
                .and_then(|overrides| {
                    resolve_bound_remote_im_activation_source(&overrides.remote_im_activation_sources)
                })
                .is_some())
            && builtin_tool_prompt_rule_allowed_in_origin("contact_tools", prompt_origin_scope);
        if contact_prompt_rule_enabled {
            for text in tool_rule_lines(
                "本轮绑定了联系人、要给他回文字、发本地图片或发非图片文件时用。不要把本地路径、文件链接、工具调用描述或「是否回复」的判断写进给联系人的正文。非图片文件要走 contact_send_files，把真实本地路径或 HTTP(S) URL 放进 file_paths；图片用 ![简述](绝对路径)，系统会识别并发送。普通文字答复直接写在本轮最终回复里，系统会在本轮结束后自动发给绑定联系人。",
            ) {
                tool_entries.push(("contact_tools".to_string(), text));
            }
        }
        let (tool_rule_extra_blocks, runtime_extra_blocks, im_extra_blocks) =
            split_system_preamble_blocks(system_preamble_blocks);
        // 工具陈列拼成唯一的 <tools> 容器，插在系统提醒与记忆块之后（此时前面只有这两块）；
        // 队伍身份、技能索引等段落仍排在容器后面。
        if let Some(container) = build_tools_container_block(&tool_entries) {
            prompt_rule_blocks.push(container);
        }
        // 队伍身份只注入一份：队员拿自己的规则块，其余会话才拿队长块，两者互斥。
        // 讨论会话没有独立提示词块（会破坏本地会话共享前缀缓存）：其说明以系统消息
        // 形式写入会话历史，提示词文件保持不动。
        let team_block = state.and_then(|app_state| {
            team_member_prompt_rule_block(app_state, conversation)
                .or_else(|| team_leader_prompt_rule_block(app_state, conversation))
        });
        if let Some(team_block) = team_block {
            prompt_rule_blocks.push(team_block);
        }
        prompt_rule_blocks.extend(tool_rule_extra_blocks);
        let environment_snapshot = get_or_build_conversation_environment_prompt_snapshot(
            state,
            conversation,
            mode_label,
            terminal_block,
            &runtime_extra_blocks,
            &im_extra_blocks,
        );

        let mut core_prompt_blocks = Vec::<String>::new();
        let fixed = fixed_system_prompt_text.trim();
        if !fixed.is_empty() {
            core_prompt_blocks.push(fixed.to_string());
        }
        if let Some(model_block) = driving_model_prompt_block(selected_api) {
            core_prompt_blocks.push(model_block);
        }
        core_prompt_blocks.extend(
            prompt_rule_blocks
                .into_iter()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
        );
        if let Some(profile_block) = user_profile_memory_block
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            core_prompt_blocks.push(profile_block.to_string());
        }
        let core_prompt = flatten_system_prompt_blocks(&core_prompt_blocks);
        let environment_prompt = flatten_system_prompt_blocks(
            &environment_snapshot
                .runtime_blocks
                .into_iter()
                .chain(environment_snapshot.im_rule_blocks)
                .collect::<Vec<_>>(),
        );
        let abstract_messages =
            self.get_or_build_abstract_message_projection(state, conversation, agent);
        let revisions = self.build_prompt_revisions(
            conversation,
            &core_prompt,
            &environment_prompt,
            &abstract_messages,
        );
        ConversationPromptSnapshot {
            conversation_id: conversation.id.clone(),
            agent_id: agent.id.clone(),
            revisions,
            core_prompt,
            environment_prompt,
            abstract_messages,
        }
    }

    fn resolve_terminal_block(
        &self,
        state: Option<&AppState>,
        conversation: &Conversation,
        selected_api: Option<&ApiConfig>,
        terminal_block_override: Option<&str>,
        stage_logger: Option<&dyn Fn(&str)>,
    ) -> Option<String> {
        if let Some(block) = terminal_block_override
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(block.to_string());
        }
        let block = match (state, selected_api) {
            (Some(state), Some(selected_api)) => {
                terminal_prompt_trusted_roots_block(state, selected_api, Some(conversation))
            }
            _ => None,
        };
        if block.is_some() {
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.terminal_block_ready");
            }
        }
        block
    }

    fn build_internal_system_preamble_blocks(
        &self,
        state: Option<&AppState>,
        conversation: &Conversation,
        agent: &AgentProfile,
        ui_language: &str,
        overrides: &ChatPromptOverrides,
        stage_logger: Option<&dyn Fn(&str)>,
    ) -> Vec<String> {
        let mut blocks = Vec::<String>::new();
        if let Some(state) = state {
            blocks.push(build_hidden_skill_snapshot_block_for_agent(
                state,
                conversation,
                Some(agent),
            ));
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.skill_snapshot_ready");
            }
            blocks.push(build_resident_skill_fulltext_block(state, conversation, agent));
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.resident_skills_ready");
            }
            blocks.push(build_optional_skill_reference_block(state, conversation, agent));
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.optional_skills_ready");
            }
            let remote_contact_type = resolve_human_interface_remote_contact_type(
                Some(state),
                conversation,
                &overrides.remote_im_activation_sources,
            );
            blocks.push(build_human_interface_environment_block(
                remote_contact_type.as_deref(),
                RuntimeToolPolicy::from_conversation(Some(conversation))
                    .tool_unavailable_reason("question")
                    .is_none(),
            ));
            if remote_contact_type.is_some() && conversation_is_remote_im_contact(conversation) {
                if let Some(contact) = conversation_service_v2().find_remote_im_contact_by_conversation(state, conversation).ok().flatten()
                    .filter(|contact| contact.platform == RemoteImPlatform::QqOfficial)
                {
                    let guidance = effective_remote_im_channel_response_guidance(state, &contact);
                    if !guidance.is_empty() {
                        blocks.push(format!("<qq_response_guidance>\n{guidance}\n</qq_response_guidance>"));
                    }
                }
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.interface_ready");
            }
            if let Some(workspace_agents_block) =
                build_workspace_agents_md_block(conversation, state)
            {
                blocks.push(workspace_agents_block);
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.workspace_agents_ready");
            }
            if let Some(downloads_block) =
                build_remote_im_contact_downloads_block(conversation, state)
            {
                blocks.push(downloads_block);
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.remote_im_contact_downloads_ready");
            }
            if overrides.todo_tool_enabled {
                let wrap_up_enabled = RuntimeToolPolicy::from_conversation(Some(conversation))
                    .tool_unavailable_reason("wrap_up")
                    .is_none();
                blocks.push(build_todo_guide_block(wrap_up_enabled));
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.todo_guide_ready");
            }
            if let Some(runtime_block) = build_remote_im_activation_runtime_block(
                &overrides.remote_im_activation_sources,
                ui_language,
            ) {
                blocks.push(runtime_block);
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.im_runtime_ready");
            }
            // MCP 按需加载目录：服名 + 官方服描述 + 工具名清单常驻，参数先藏。
            if let Some(mcp_block) = build_mcp_directory_block(state, agent) {
                blocks.push(mcp_block);
            }
            if let Some(log_stage) = stage_logger {
                log_stage("prepare_context.mcp_directory_ready");
            }
        }
        blocks
    }

    fn build_latest_user_payload(
        &self,
        _mode: PromptBuildMode,
        _state: Option<&AppState>,
        _conversation: &Conversation,
        agent: &AgentProfile,
        overrides: &ChatPromptOverrides,
        prepared: &PreparedPrompt,
        stage_logger: Option<&dyn Fn(&str)>,
    ) -> (
        String,
        String,
        Vec<String>,
        Vec<String>,
        LatestUserExtraBlocksMode,
    ) {
        let Some(intent) = overrides.latest_user_intent.as_ref() else {
            return (
                prepared.latest_user_text.clone(),
                prepared.latest_user_meta_text.clone(),
                prepared.latest_user_extra_blocks.clone(),
                prepared.latest_user_trailing_blocks.clone(),
                LatestUserExtraBlocksMode::ReplaceIfNonEmpty,
            );
        };
        match intent {
            LatestUserPayloadIntent::ChatRequest {
                attachment_relative_paths,
            } => {
                let trailing_blocks = build_attachments_block(attachment_relative_paths)
                    .into_iter()
                    .collect::<Vec<_>>();
                if let Some(log_stage) = stage_logger {
                    log_stage("prepare_context.attachment_hints_ready");
                }
                (
                    prepared.latest_user_text.clone(),
                    prepared.latest_user_meta_text.clone(),
                    Vec::new(),
                    trailing_blocks,
                    LatestUserExtraBlocksMode::Append,
                )
            }
            LatestUserPayloadIntent::SummaryContext {
                scene,
                user_alias,
            } => {
                let mut prompt_blocks = vec![
                    build_summary_context_system_remind_block(*scene),
                    build_summary_context_requirement_block(*scene),
                    build_summary_context_memory_block(*scene, agent, user_alias),
                ];
                prompt_blocks.push(build_summary_context_json_contract_block(*scene));
                (
                    prompt_blocks
                        .into_iter()
                        .map(|block| block.trim().to_string())
                        .filter(|block| !block.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                    String::new(),
                    Vec::new(),
                    Vec::new(),
                    LatestUserExtraBlocksMode::ReplaceIfNonEmpty,
                )
            }
            LatestUserPayloadIntent::Explicit {
                text,
                meta_text,
                extra_blocks,
            } => (
                text.clone(),
                meta_text.clone(),
                extra_blocks.clone(),
                Vec::new(),
                LatestUserExtraBlocksMode::ReplaceIfNonEmpty,
            ),
        }
    }

    fn finalize_system_prompt(
        &self,
        state: Option<&AppState>,
        mode_label: &str,
        conversation: &Conversation,
        agent: &AgentProfile,
        agents: &[AgentProfile],
        selected_api: Option<&ApiConfig>,
        ui_language: &str,
        fixed_system_prompt_text: &str,
        user_profile_memory_block: Option<&str>,
        terminal_block_override: Option<&str>,
        overrides: &ChatPromptOverrides,
        stage_logger: Option<&dyn Fn(&str)>,
    ) -> String {
        // key 故意不含工作区文件的状态（AGENTS.md 的 mtime / 大小等）：缓存不在每轮检测
        // 文件变化，只在 `mark_prompt_cache_rebuild_*` 标脏时重建。往这个 key 里塞文件状态
        // 等于每轮都 stat 一遍，那就没有缓存了。详见 `system_prompt_text_cache` 的注释。
        let final_cache_key = format!(
            "scope={}|conversation_id={}|agent={}|model={}",
            prompt_cache_scope_key(state),
            conversation.id.trim(),
            agent.id.trim(),
            selected_api_prompt_model_name(selected_api).unwrap_or_default(),
        );
        let mut rebuild_reason = "cache_miss";
        {
            let cache = cache_lock_recover("system_prompt_text_cache", system_prompt_text_cache());
            if let Some(entry) = cache.get(&final_cache_key) {
                if entry.dirty_state.is_clean() {
                    if let Some(log_stage) = stage_logger {
                        log_stage("prepare_context.prompt_system_cache_hit");
                    }
                    return entry.text.clone();
                }
                rebuild_reason = entry.dirty_state.rebuild_reason();
            }
        }
        runtime_log_info(format!(
            "[聊天] 开始重建 会话={} 人格={} 原因={}",
            conversation.title.trim(),
            agent.name.trim(),
            rebuild_reason
        ));
        let terminal_block = self.resolve_terminal_block(
            state,
            conversation,
            selected_api,
            terminal_block_override,
            stage_logger,
        );
        let system_preamble_blocks = self.build_internal_system_preamble_blocks(
            state,
            conversation,
            agent,
            ui_language,
            overrides,
            stage_logger,
        );
        let snapshot = self.build_prompt_snapshot(
            state,
            mode_label,
            conversation,
            agent,
            agents,
            ui_language,
            selected_api,
            fixed_system_prompt_text,
            user_profile_memory_block,
            terminal_block.as_deref(),
            &system_preamble_blocks,
            Some(overrides),
        );
        let prompt_text = flatten_system_prompt_blocks(&vec![
            snapshot.core_prompt.clone(),
            snapshot.environment_prompt.clone(),
        ]);
        let mut cache = cache_lock_recover("system_prompt_text_cache", system_prompt_text_cache());
        cache.insert(
            final_cache_key,
            FinalSystemPromptCacheEntry {
                conversation_id: conversation.id.trim().to_string(),
                agent_id: agent.id.trim().to_string(),
                text: prompt_text.clone(),
                dirty_state: FinalSystemPromptDirtyState::default(),
            },
        );
        if let Some(log_stage) = stage_logger {
            log_stage("prepare_context.prompt_system_cache_rebuilt");
        }
        prompt_text
    }

    fn build_conversation_payload(
        &self,
        enriched_conversation: &Conversation,
        source_conversation: &Conversation,
        agent: &AgentProfile,
        agents: &[AgentProfile],
        state: Option<&AppState>,
        data_path: Option<&PathBuf>,
        recall_memories: Option<&[MemoryEntry]>,
        prompt_user_name: &str,
        ui_language: &str,
        latest_user_index: Option<usize>,
    ) -> PreparedConversationPromptPayload {
        let _ = self.get_or_build_abstract_message_projection(
            state,
            enriched_conversation,
            agent,
        );
        build_conversation_prompt_payload(
            enriched_conversation,
            source_conversation,
            agent,
            agents,
            state,
            data_path,
            recall_memories,
            prompt_user_name,
            ui_language,
            latest_user_index,
        )
    }

    fn build_prepared_prompt_for_mode(
        &self,
        mode: PromptBuildMode,
        conversation: &Conversation,
        agent: &AgentProfile,
        agents: &[AgentProfile],
        user_name: &str,
        user_intro: &str,
        ui_language: &str,
        data_path: Option<&PathBuf>,
        _last_archive_summary: Option<&str>,
        terminal_block_override: Option<String>,
        chat_overrides: Option<ChatPromptOverrides>,
        state: Option<&AppState>,
        stage_logger: Option<&dyn Fn(&str)>,
        selected_api: Option<&ApiConfig>,
        resolved_api: Option<&ResolvedApiConfig>,
    ) -> Result<PreparedPrompt, String> {
        match mode {
            PromptBuildMode::Chat => {
                let mut prepared = build_prompt_with_stage_logger(
                    conversation,
                    agent,
                    agents,
                    user_name,
                    user_intro,
                    ui_language,
                    data_path,
                    state,
                    stage_logger,
                    resolved_api,
                )?;
                let overrides = chat_overrides.unwrap_or_default();
                prepared.preamble = self.finalize_system_prompt(
                    state,
                    "chat",
                    conversation,
                    agent,
                    agents,
                    selected_api,
                    ui_language,
                    &prepared.preamble,
                    None,
                    terminal_block_override.as_deref(),
                    &overrides,
                    stage_logger,
                );
                if let Some(log_stage) = stage_logger {
                    log_stage("prepare_context.prompt_system_finalize_ready");
                }
                let (
                    latest_user_text,
                    latest_user_meta_text,
                    latest_user_extra_blocks,
                    latest_user_trailing_blocks,
                    latest_user_extra_blocks_mode,
                ) =
                    self.build_latest_user_payload(
                        PromptBuildMode::Chat,
                        state,
                        conversation,
                        agent,
                        &overrides,
                        &prepared,
                        stage_logger,
                    );
                apply_chat_latest_user_payload(
                    &mut prepared,
                    latest_user_text,
                    latest_user_meta_text,
                    &latest_user_extra_blocks,
                    &latest_user_trailing_blocks,
                    latest_user_extra_blocks_mode,
                    overrides.latest_images,
                    overrides.latest_audios,
                );
                Ok(prepared)
            }
            PromptBuildMode::Delegate => {
                let mut prepared = build_delegate_prompt_with_stage_logger(
                    conversation,
                    agent,
                    agents,
                    ui_language,
                    data_path,
                    state,
                    stage_logger,
                    resolved_api,
                )?;
                let overrides = chat_overrides.unwrap_or_default();
                prepared.preamble = self.finalize_system_prompt(
                    state,
                    "delegate",
                    conversation,
                    agent,
                    agents,
                    selected_api,
                    ui_language,
                    &prepared.preamble,
                    None,
                    terminal_block_override.as_deref(),
                    &overrides,
                    stage_logger,
                );
                if let Some(log_stage) = stage_logger {
                    log_stage("prepare_context.prompt_system_finalize_ready");
                }
                let (
                    latest_user_text,
                    latest_user_meta_text,
                    latest_user_extra_blocks,
                    latest_user_trailing_blocks,
                    latest_user_extra_blocks_mode,
                ) =
                    self.build_latest_user_payload(
                        PromptBuildMode::Delegate,
                        state,
                        conversation,
                        agent,
                        &overrides,
                        &prepared,
                        stage_logger,
                    );
                apply_chat_latest_user_payload(
                    &mut prepared,
                    latest_user_text,
                    latest_user_meta_text,
                    &latest_user_extra_blocks,
                    &latest_user_trailing_blocks,
                    latest_user_extra_blocks_mode,
                    overrides.latest_images,
                    overrides.latest_audios,
                );
                Ok(prepared)
            }
        }
    }

    fn build_tool_safety_review_prepared_prompt(
        &self,
        language: &str,
        tool_name: &str,
        context: &Value,
    ) -> PreparedPrompt {
        PreparedPrompt {
            preamble: tool_safety_review_system_prompt(language),
            history_messages: Vec::new(),
            latest_user_text: build_tool_safety_review_user_prompt(tool_name, context),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        }
    }

    fn build_vision_description_prepared_prompt(
        &self,
        image: &BinaryPart,
    ) -> PreparedPrompt {
        let mime = image.mime.trim();
        PreparedPrompt {
            preamble: "[SYSTEM PROMPT]\n你是图像理解助手。请读取图片中的关键信息并输出简洁中文描述，保留有价值的文本、数字、UI元素与上下文。".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "请识别这张图片并给出可用于后续对话的文本描述。".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: vec![PreparedBinaryPayload {
                mime: if mime.is_empty() {
                    "image/png".to_string()
                } else {
                    mime.to_string()
                },
                content: image.bytes_base64.clone(),
                saved_path: image.saved_path.clone(),
                label: "图片#1".to_string(),
                source_dimensions: None,
                prepared_dimensions: None,
            }],
            latest_audios: Vec::new(),
        }
    }
}
