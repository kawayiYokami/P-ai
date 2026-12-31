const INTERNAL_MAX_TOOL_LOOP_ROUNDS: usize = 10000;
const REPEATED_TOOL_CALL_BLOCK_THRESHOLD: usize = 3;

/// 统计请求构成的三类字符数（系统提示词 / 工具 schema / 正文消息），
/// 供前端词元账单按字符比例分配真实 usage 展示。
/// system/tools 属于固定成本：压缩不释放。
fn genai_request_context_chars(
    system_prompt: Option<&str>,
    tools: &[genai::chat::Tool],
    messages: &[genai::chat::ChatMessage],
) -> (usize, usize, usize) {
    let system_chars = system_prompt
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().count())
        .unwrap_or(0);
    let tools_chars = if tools.is_empty() {
        0
    } else {
        serde_json::to_string(tools)
            .map(|value| value.chars().count())
            .unwrap_or(0)
    };
    let message_chars = messages
        .iter()
        .flat_map(|message| message.content.parts())
        .map(|part| match part {
            genai::chat::ContentPart::Text(text) => text.chars().count(),
            genai::chat::ContentPart::ToolCall(tool_call) => tool_call
                .fn_arguments
                .to_string()
                .chars()
                .count(),
            genai::chat::ContentPart::ToolResponse(tool_response) => {
                tool_response.content.chars().count()
            }
            _ => 0,
        })
        .sum();
    (system_chars, tools_chars, message_chars)
}

/// 按字符比例把真实 prompt_tokens 分配到三类，供前端词元账单展示。
fn genai_request_context_breakdown_patch(
    system_chars: usize,
    tools_chars: usize,
    message_chars: usize,
    prompt_tokens: u64,
) -> Option<Value> {
    let total_chars = system_chars + tools_chars + message_chars;
    if total_chars == 0 || prompt_tokens == 0 {
        return None;
    }
    let split = |chars: usize| -> u64 {
        if chars == 0 {
            return 0;
        }
        (u128::from(chars as u64) * u128::from(prompt_tokens) / u128::from(total_chars as u64)) as u64
    };
    let system_tokens = split(system_chars);
    let tools_tokens = split(tools_chars);
    let message_tokens = split(message_chars);
    Some(serde_json::json!({
        "contextBreakdown": {
            "systemTokens": system_tokens,
            "toolsTokens": tools_tokens,
            "messageTokens": message_tokens,
        }
    }))
}

struct GenaiToolLoopRoundOutput {
    turn_text: String,
    turn_reasoning: String,
    reasoning_delta_emitted: bool,
    turn_tool_calls: Vec<genai::chat::ToolCall>,
    trusted_input_tokens: Option<u64>,
    usage: Option<Value>,
    assistant_provider_meta: Option<Value>,
}

/// 工具轮次内的请求层 Ok 重试判定：纯空轮次（无文本、无推理、无工具调用）才重发
/// 同一请求。有文本直接走后续流程；仅推理不重试（与 ModelReply 层的
/// ReasoningOnly 口径一致：推理 delta 会补发给前端，重来一遍就是重复）；
/// 带工具调用的轮次直接走执行。
fn genai_tool_loop_round_should_retry(round: &GenaiToolLoopRoundOutput) -> bool {
    round.turn_text.trim().is_empty()
        && round.turn_reasoning.trim().is_empty()
        && round.turn_tool_calls.is_empty()
}

/// 工具轮次内的零 delta 门禁上报：本轮只要向前端推送过任何文本或推理 delta，
/// 就不再重发。调用处的 send_*_delta_event 内部会过滤空内容，因此这里用
/// turn 非空或推理已推送派生，结果精确。
fn tool_loop_round_pushed_any(turn_text: &str, reasoning_delta_emitted: bool) -> bool {
    !turn_text.is_empty() || reasoning_delta_emitted
}

#[derive(Debug, Clone)]
struct PreparedToolCall {
    tool_call_id: String,
    tool_name: String,
    tool_args: String,
}

#[derive(Debug)]
struct ExecutedToolCall {
    tool_call_id: String,
    tool_name: String,
    tool_args: String,
    tool_result: ProviderToolResult,
}

#[derive(Debug)]
struct PreparedToolCallBatch {
    calls: Vec<PreparedToolCall>,
}

/// 成功执行后会改变「本会话该挂哪些工具」的判定输入，必须作废本轮装配。
///
/// 装配一轮只做一次，而 `get_tool` 会把一个折叠的 MCP 工具放进下一轮的工具表；
/// 不重建，模型在同一次调度里看不到刚拿到的那件工具。
fn tool_result_invalidates_tool_assembly(tool_name: &str) -> bool {
    tool_name.trim().eq_ignore_ascii_case(GETTOOL_TOOL_NAME)
}

fn tool_result_history_event(
    tool_call_id: &str,
    content: String,
    metadata: &ProviderToolMetadata,
) -> Value {
    let mut event = serde_json::json!({
        "role": "tool",
        "tool_call_id": tool_call_id,
        "content": content,
    });
    if let Ok(value) = serde_json::to_value(metadata) {
        if value.as_object().is_some_and(|object| !object.is_empty()) {
            if let Some(object) = event.as_object_mut() {
                object.insert("metadata".to_string(), value);
            }
        }
    }
    event
}

include!("tool_loop/repeat_guard.rs");
include!("tool_loop/tool_output_store.rs");

/// 解包工具参数到结构化 JSON 值：模型可能把整个 tool_call arguments 错误地包成字符串
/// （write 等长内容常见），使 arguments 形如 `"{\"path\":...}"`。逐层解包，最多 3 层防极端嵌套。
fn unwrap_tool_arguments_value(value: &Value) -> Value {
    const MAX_TOOL_ARGUMENTS_UNWRAP_LAYERS: usize = 3;
    let mut current = value.clone();
    for _ in 0..MAX_TOOL_ARGUMENTS_UNWRAP_LAYERS {
        match current {
            Value::String(raw) => match serde_json::from_str::<Value>(&raw) {
                Ok(parsed) => current = parsed,
                Err(_) => return Value::String(raw),
            },
            _ => return current,
        }
    }
    current
}

fn unwrap_tool_call_arguments(fn_arguments: &Value) -> String {
    match unwrap_tool_arguments_value(fn_arguments) {
        // 无法解包成结构化值：保留原始 arguments 字符串（避免 JSON 序列化再加引号）
        Value::String(_) => match fn_arguments {
            Value::String(raw) => raw.clone(),
            other => other.to_string(),
        },
        value => value.to_string(),
    }
}

/// 判定工具调用参数是否可执行：有限层解包后必须为 JSON 对象。
/// 非法 JSON / 非 object（截断文本、裸字符串、数组等）一律视为非法，拒绝执行。
fn tool_call_arguments_are_executable(tool_call: &genai::chat::ToolCall) -> bool {
    unwrap_tool_arguments_value(&tool_call.fn_arguments).is_object()
}

/// 非法工具调用在模型上下文中转为普通文本（保留原始参数，不产生结构化 ToolCall）。
fn invalid_tool_call_text(tool_call: &genai::chat::ToolCall) -> String {
    let args = unwrap_tool_call_arguments(&tool_call.fn_arguments);
    if args.trim().is_empty() {
        format!("工具调用失败（参数非法，未执行）: {}", tool_call.fn_name)
    } else {
        format!(
            "工具调用失败（参数非法，未执行）: {}\n参数: {}",
            tool_call.fn_name, args
        )
    }
}

/// 非法工具调用对应的结果文本：只陈述失败事实，不静默补 {}，不伪造执行结果。
fn invalid_tool_result_text(tool_call: &genai::chat::ToolCall) -> String {
    format!(
        "工具结果: 工具 {} 因参数非法未执行，未产生结果。",
        tool_call.fn_name
    )
}

/// 组装回放给模型的 assistant 工具调用部件：合法参数规范成对象 ToolCall，
/// 非法/非 object 参数转成普通文本（保留原始参数），避免结构化调用触发供应商 400。
fn assistant_tool_call_part(mut tool_call: genai::chat::ToolCall) -> genai::chat::ContentPart {
    let unwrapped = unwrap_tool_arguments_value(&tool_call.fn_arguments);
    if !unwrapped.is_object() {
        runtime_log_debug(format!(
            "[工具] 非法参数转为文本，不结构化回放 工具={}",
            tool_call.fn_name
        ));
        return genai::chat::ContentPart::from_text(invalid_tool_call_text(&tool_call));
    }
    tool_call.fn_arguments = unwrapped;
    genai::chat::ContentPart::ToolCall(tool_call)
}

fn tool_loop_round_tool_calls_json(tool_calls: &[genai::chat::ToolCall]) -> Vec<Value> {
    tool_calls
        .iter()
        .map(|tool_call| {
            serde_json::json!({
                "id": tool_call.call_id.clone(),
                "call_id": tool_call.call_id.clone(),
                "type": "function",
                "function": {
                    "name": tool_call.fn_name.clone(),
                    "arguments": unwrap_tool_call_arguments(&tool_call.fn_arguments),
                }
            })
        })
        .collect::<Vec<_>>()
}

fn tool_loop_assistant_message(
    turn_text: &str,
    turn_tool_calls: &[genai::chat::ToolCall],
    turn_reasoning: &str,
) -> genai::chat::ChatMessage {
    let mut assistant_parts = turn_tool_calls
        .first()
        .and_then(|tool_call| tool_call.thought_signatures.as_ref())
        .into_iter()
        .flatten()
        .cloned()
        .map(genai::chat::ContentPart::ThoughtSignature)
        .collect::<Vec<_>>();
    if !turn_text.is_empty() {
        assistant_parts.push(genai::chat::ContentPart::from_text(turn_text.to_string()));
    }
    assistant_parts.extend(
        turn_tool_calls
            .iter()
            .cloned()
            .map(assistant_tool_call_part),
    );
    genai::chat::ChatMessage::assistant(genai::chat::MessageContent::from_parts(
        assistant_parts,
    ))
    .with_reasoning_content(Some(turn_reasoning.trim().to_string()))
}

fn tool_loop_round_response_value(
    turn_text: &str,
    turn_reasoning: &str,
    turn_tool_calls: &[genai::chat::ToolCall],
    usage: Option<&Value>,
) -> Value {
    let mut response = serde_json::json!({
        "assistantText": turn_text,
        "reasoningContent": turn_reasoning,
        "toolCalls": tool_loop_round_tool_calls_json(turn_tool_calls)
    });
    if let Some(usage) = usage {
        if let Some(map) = response.as_object_mut() {
            map.insert("usage".to_string(), usage.clone());
        }
    }
    response
}

// 调度事件：工具循环每一轮模型请求开始。逐轮打点，LogTab 才能按轮拆开。
fn push_tool_loop_round_start(
    state: Option<&AppState>,
    chat_session_key: &str,
    provider_name: &str,
    model_name: &str,
    available_tools: Option<Value>,
) {
    let Some(state) = state else {
        return;
    };
    let mut detail = serde_json::json!({
        "modelName": model_name,
        "providerName": provider_name,
    });
    if let Some(tools) = available_tools {
        if let Some(map) = detail.as_object_mut() {
            map.insert("availableTools".to_string(), tools);
        }
    }
    let _ = schedule_event_push_to_latest_run(
        state,
        chat_session_key,
        "model_round_start",
        0,
        None,
        detail,
    );
}

// 调度事件：工具循环每一轮模型响应结束。只带该轮自己的正文/思考/工具，不做累计。
fn push_tool_loop_round_log(
    state: Option<&AppState>,
    chat_session_key: &str,
    model_name: &str,
    response: Value,
    elapsed_ms: u64,
) {
    let Some(state) = state else {
        return;
    };
    let assistant_text = response
        .get("assistantText")
        .and_then(Value::as_str)
        .unwrap_or("");
    let reasoning_text = response
        .get("reasoningContent")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tool_calls = response.get("toolCalls").and_then(Value::as_array);
    let tool_call_count = tool_calls.map(Vec::len).unwrap_or(0);
    let mut detail = serde_json::json!({
        "modelName": model_name,
        "elapsedMs": elapsed_ms,
        "assistantTextLength": assistant_text.chars().count(),
        "reasoningLength": reasoning_text.chars().count(),
        "toolCallCount": tool_call_count,
    });
    if let Some(obj) = detail.as_object_mut() {
        if !assistant_text.trim().is_empty() {
            obj.insert("textPreview".to_string(), serde_json::json!(assistant_text));
        }
        if !reasoning_text.trim().is_empty() {
            obj.insert("reasoningPreview".to_string(), serde_json::json!(reasoning_text));
        }
        if let Some(usage) = response.get("usage") {
            obj.insert("usage".to_string(), usage.clone());
        }
        if let Some(calls) = tool_calls {
            let mut names: Vec<String> = Vec::new();
            for call in calls {
                if let Some(name) = log_tool_call_name(call) {
                    push_unique_log_name(&mut names, name);
                }
            }
            if !names.is_empty() {
                obj.insert("toolCallNames".to_string(), log_tool_call_names_value(names));
            }
        }
    }
    let _ = schedule_event_push_to_latest_run(
        state,
        chat_session_key,
        "model_round_end",
        0,
        Some(true),
        detail,
    );
}

#[derive(Debug, Clone)]
struct ToolLoopAutoCompactionContext {
    conversation_id: String,
    request_id: Option<String>,
    assistant_message_id: Option<String>,
    prompt_mode: PromptBuildMode,
    agent: AgentProfile,
    agents: Vec<AgentProfile>,
    user_name: String,
    user_intro: String,
    ui_language: String,
    chat_overrides: Option<ChatPromptOverrides>,
    trusted_prompt_usage: std::sync::Arc<std::sync::Mutex<Option<TrustedPromptUsage>>>,
    /// 本轮的发起原因是不是「刚压缩完、被重开」。
    round_after_context_compaction: bool,
    /// 写入前闸门命中压缩时，把压缩保留消息交回外层调度。
    compaction_preserved_messages:
        std::sync::Arc<std::sync::Mutex<Option<CompactionPreservedMessages>>>,
}

/// 逐轮中间外发所需的最小信息。单独一个参数，不走压缩上下文：
/// smart_judge 这类动态边界的轮次压缩是禁用的（上下文为 None），正文照样要每轮发出。
#[derive(Clone)]
struct RemoteImRoundSendTarget {
    activation_source: RemoteImActivationSource,
}

fn tool_loop_transient_tool_history_message(events: &[Value]) -> Option<ChatMessage> {
    if events.is_empty() {
        return None;
    }
    Some(ChatMessage {
        id: "tool_loop_transient_tool_history".to_string(),
        role: "assistant".to_string(),
        created_at: String::new(),
        speaker_agent_id: None,
        parts: vec![MessagePart::Text {
            text: String::new(),
                reasoning_content: None,
            }],
        extra_text_blocks: Vec::new(),
        provider_meta: None,
        tool_call: Some(events.to_vec()),
        mcp_call: None,
        meme_annotations: None,
    })
}

fn append_tool_loop_transient_history_to_prepared(
    prepared: &mut PreparedPrompt,
    transient_tool_history: &[Value],
) {
    let Some(message) = tool_loop_transient_tool_history_message(transient_tool_history) else {
        return;
    };
    prepared.history_messages.extend(
        build_prepared_history_messages_from_tool_history(
            &message,
            MessageToolHistoryView::PromptReplay,
        ),
    );
    normalize_prepared_history_messages_in_place(prepared);
}

fn tool_loop_guided_close_reply(
    activity_reasoning_text: String,
    tool_history_events: Vec<Value>,
    trusted_input_tokens: Option<u64>,
) -> ModelReply {
    ModelReply {
        assistant_text: String::new(),
        final_response_text: String::new(),
        activity_reasoning_text,
        assistant_provider_meta: Some(serde_json::json!({
            "dispatchCloseReason": "guided_queue_ready"
        })),
        tool_history_events,
        suppress_assistant_message: false,
        trusted_input_tokens,
        usage: None,
    }
}

#[derive(Debug, Clone)]
enum DeferredToolLoopOutcome {
    PlanPresent(TerminalToolResultMessage),
}

fn deferred_tool_loop_outcome_from_result(
    tool_name: &str,
    tool_args: &str,
    tool_result: &ProviderToolResult,
) -> Option<DeferredToolLoopOutcome> {
    terminal_plan_present_result(tool_name, tool_args, tool_result)
        .map(DeferredToolLoopOutcome::PlanPresent)
}

fn finalize_deferred_tool_loop_outcome(
    outcome: DeferredToolLoopOutcome,
    full_activity_reasoning_text: String,
    tool_history_events: Vec<Value>,
    trusted_input_tokens: Option<u64>,
) -> ModelReply {
    match outcome {
        DeferredToolLoopOutcome::PlanPresent(plan_result) => {
            ModelReply {
                assistant_text: plan_result.assistant_text.clone(),
                final_response_text: plan_result.assistant_text,
                activity_reasoning_text: full_activity_reasoning_text,
                assistant_provider_meta: plan_result.provider_meta,
                tool_history_events,
                suppress_assistant_message: false,
                trusted_input_tokens,
                usage: None,
            }
        }
    }
}

include!("tool_loop/tool_event_projection.rs");

fn tool_loop_active_conversation_snapshot(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<Conversation>, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(None);
    }
    match conversation_service_v2().get_conversation_prompt_context(state, conversation_id) {
        Ok(conversation) => Ok(Some(conversation)),
        Err(err) if err.contains("CONV_NOT_FOUND") || err.contains("not found") || err.contains("不存在") => Ok(None),
        Err(err) => Err(err),
    }
}

fn build_tool_loop_prepared_for_continuation(
    state: &AppState,
    context: &ToolLoopAutoCompactionContext,
    selected_api: &ApiConfig,
    resolved_api: &ResolvedApiConfig,
    transient_tool_history: &[Value],
) -> Result<Option<(Conversation, PreparedPrompt)>, String> {
    let Some(conversation) =
        tool_loop_active_conversation_snapshot(state, &context.conversation_id)?
    else {
        return Ok(None);
    };
    let mut prepared = build_prepared_prompt_for_mode(
        context.prompt_mode,
        &conversation,
        &context.agent,
        &context.agents,
        &context.user_name,
        &context.user_intro,
        &context.ui_language,
        Some(&state.data_path),
        None,
        None,
        context.chat_overrides.clone(),
        Some(state),
        Some(selected_api),
        Some(resolved_api),
    )?;
    append_tool_loop_transient_history_to_prepared(&mut prepared, transient_tool_history);
    Ok(Some((conversation, prepared)))
}

include!("tool_loop/remote_im_tools.rs");
include!("tool_loop/tool_arg_clean.rs");
include!("tool_loop/tool_result_handling.rs");
include!("tool_loop/runtime_execution.rs");
include!("tool_loop/compaction.rs");
include!("tool_loop/tool_execution_round.rs");
include!("tool_loop/tool_loop_state.rs");
include!("tool_loop/request_round.rs");
include!("tool_loop/tool_loop_runtime.rs");
/// 只构造工具循环运行时，不驱动它。
///
/// 状态机自己驱动状态 5/6 时（主聊天单行道）需要在这里拿运行时；
/// 外部入口走 `run_genai_tool_loop`，那个函数构造完再自己驱动。
pub(crate) async fn build_genai_tool_loop_runtime(
    app_config: &AppConfig,
    agent: &AgentProfile,
    api_config: &ResolvedApiConfig,
    model_name: &str,
    prepared: PreparedPrompt,
    tool_assembly: RuntimeToolAssembly,
    adapter_kind: genai::adapter::AdapterKind,
    selected_api: &ApiConfig,
    resolved_api: &ResolvedApiConfig,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    tool_abort_state: Option<&AppState>,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    provider_session_id: &str,
    request_max_attempts: u32,
) -> Result<ToolLoopRuntime, String> {
    ToolLoopRuntime::build(
        app_config,
        agent,
        api_config,
        model_name,
        prepared,
        tool_assembly,
        adapter_kind,
        selected_api,
        resolved_api,
        auto_compaction_context,
        round_send_target,
        on_delta,
        max_tool_iterations,
        tool_abort_state,
        chat_session_key,
        usage_conversation_id,
        provider_session_id,
        request_max_attempts,
    )
    .await
}

/// 构造工具循环运行时并装入轮次，交给状态 5/6 驱动。
///
/// 状态 3 钩子准备好上下文之后调它，之后的主循环自己从「发起流式」走到收口；
/// `run_genai_tool_loop` 也复用它，外部入口的行为不变。
pub(crate) async fn attach_genai_tool_loop_runtime(
    round: &mut DispatchRound,
    app_config: &AppConfig,
    agent: &AgentProfile,
    api_config: &ResolvedApiConfig,
    model_name: &str,
    prepared: PreparedPrompt,
    tool_assembly: RuntimeToolAssembly,
    adapter_kind: genai::adapter::AdapterKind,
    selected_api: &ApiConfig,
    resolved_api: &ResolvedApiConfig,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    tool_abort_state: Option<&AppState>,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    provider_session_id: &str,
    request_max_attempts: u32,
) -> Result<(), String> {
    let runtime = build_genai_tool_loop_runtime(
        app_config,
        agent,
        api_config,
        model_name,
        prepared,
        tool_assembly,
        adapter_kind,
        selected_api,
        resolved_api,
        auto_compaction_context,
        round_send_target,
        on_delta,
        max_tool_iterations,
        tool_abort_state,
        chat_session_key,
        usage_conversation_id,
        provider_session_id,
        request_max_attempts,
    )
    .await?;
    // 整批工具循环的构造只做一次：每次进状态 5 都重建会把会话历史冲掉。
    round.attach_tool_loop(runtime)
}









#[cfg(test)]
mod tool_loop_tests {
    use super::*;

    fn finished_call(tool_call_id: &str, tool_name: &str) -> ExecutedToolCall {
        ExecutedToolCall {
            tool_call_id: tool_call_id.to_string(),
            tool_name: tool_name.to_string(),
            tool_args: "{}".to_string(),
            tool_result: ProviderToolResult {
                output: "ok".to_string(),
                metadata: ProviderToolMetadata::default(),
                parts: vec![ProviderToolResultPart::Text {
                    text: "ok".to_string(),
                }],
                is_error: false,
            },
        }
    }

    fn empty_round_output() -> GenaiToolLoopRoundOutput {
        GenaiToolLoopRoundOutput {
            turn_text: String::new(),
            turn_reasoning: String::new(),
            reasoning_delta_emitted: false,
            turn_tool_calls: Vec::new(),
            trusted_input_tokens: None,
            usage: None,
            assistant_provider_meta: None,
        }
    }

    fn tool_call_round_output() -> GenaiToolLoopRoundOutput {
        GenaiToolLoopRoundOutput {
            turn_text: String::new(),
            turn_reasoning: String::new(),
            reasoning_delta_emitted: false,
            turn_tool_calls: vec![genai::chat::ToolCall {
                call_id: "call-1".to_string(),
                fn_name: "read_file".to_string(),
                fn_arguments: serde_json::json!({}),
                thought_signatures: None,
            }],
            trusted_input_tokens: None,
            usage: None,
            assistant_provider_meta: None,
        }
    }

    // 纯空轮次才重发同一请求（验收 4 的轮次层判定）。
    #[test]
    fn empty_round_should_retry_same_request() {
        assert!(genai_tool_loop_round_should_retry(&empty_round_output()));
    }

    // 有文本的轮次直接走后续流程，不重发。
    #[test]
    fn round_with_text_should_not_retry() {
        let mut round = empty_round_output();
        round.turn_text = "结论".to_string();
        assert!(!genai_tool_loop_round_should_retry(&round));
    }

    // 仅推理的轮次不重试：推理 delta 已经推给前端，重来一遍就是重复。
    #[test]
    fn reasoning_only_round_should_not_retry() {
        let mut round = empty_round_output();
        round.turn_reasoning = "先想一步".to_string();
        round.reasoning_delta_emitted = true;
        assert!(!genai_tool_loop_round_should_retry(&round));
    }

    // 带工具调用的轮次直接走执行，不重发。
    #[test]
    fn round_with_tool_calls_should_not_retry() {
        assert!(!genai_tool_loop_round_should_retry(&tool_call_round_output()));
    }

    // 零 delta 门禁上报：推过文本或推理 delta 才为 true，空内容不算推送。
    #[test]
    fn pushed_gate_reports_only_real_deltas() {
        assert!(!tool_loop_round_pushed_any("", false));
        assert!(tool_loop_round_pushed_any("半截", false));
        assert!(tool_loop_round_pushed_any("", true));
        assert!(tool_loop_round_pushed_any("半截", true));
    }

    #[test]
    fn aborting_group_keeps_finished_tool_results() {
        let snapshot = vec![
            ("read_file".to_string(), "call-a".to_string()),
            ("write_file".to_string(), "call-b".to_string()),
        ];
        let outcomes = vec![
            GroupCallOutcome::Finished(Ok(finished_call("call-a", "read_file"))),
            GroupCallOutcome::Aborted,
        ];

        let group = collect_group_outcomes(outcomes, &snapshot);
        assert_eq!(group.executed.len(), 1);
        assert_eq!(group.executed[0].tool_call_id, "call-a");
        assert_eq!(group.aborted_call_ids, vec!["call-b".to_string()]);
        assert!(group.error.is_none());
    }

    #[test]
    fn group_without_abort_reports_no_aborted_call() {
        let snapshot = vec![("read_file".to_string(), "call-a".to_string())];
        let outcomes = vec![GroupCallOutcome::Finished(Ok(finished_call(
            "call-a",
            "read_file",
        )))];

        let group = collect_group_outcomes(outcomes, &snapshot);
        assert_eq!(group.executed.len(), 1);
        assert!(group.aborted_call_ids.is_empty());
        assert!(group.error.is_none());
    }

    /// 组内一条失败、另一条成功：成功那条的结果必须仍然交付，错误只作为字段带出去。
    #[test]
    fn failing_group_keeps_finished_tool_results_and_carries_error() {
        let snapshot = vec![
            ("read_file".to_string(), "call-a".to_string()),
            ("team_send".to_string(), "call-b".to_string()),
        ];
        let outcomes = vec![
            GroupCallOutcome::Finished(Ok(finished_call("call-a", "read_file"))),
            GroupCallOutcome::Finished(Err(CHAT_ABORTED_BY_USER_ERROR.to_string())),
        ];

        let group = collect_group_outcomes(outcomes, &snapshot);
        assert_eq!(group.executed.len(), 1, "已完成的结果不能被整组错误吃掉");
        assert_eq!(group.executed[0].tool_call_id, "call-a");
        assert_eq!(
            group.error.as_deref(),
            Some(CHAT_ABORTED_BY_USER_ERROR),
            "错误要原样带出去，不能改写成别的文案"
        );
        assert_eq!(
            group.aborted_call_ids,
            vec!["call-b".to_string()],
            "以错误结束的调用也要记下来，否则它的占位永远停在「尚未返回结果」"
        );
    }

    /// 组事件带的是整轮调用：有结果的、被打断的都不进差集，只有没轮到的才补。
    #[test]
    fn unexecuted_tool_call_ids_only_keeps_calls_without_any_result() {
        let group_event = serde_json::json!({
            "role": "assistant",
            "tool_calls": [
                {"id": "call-a", "type": "function", "function": {"name": "read_file", "arguments": "{}"}},
                {"call_id": "call-b", "type": "function", "function": {"name": "team_send", "arguments": "{}"}},
                {"id": "call-c", "type": "function", "function": {"name": "shell", "arguments": "{}"}},
            ],
        });
        let completed = vec![serde_json::json!({
            "role": "tool",
            "tool_call_id": "call-a",
            "content": "ok"
        })];
        let aborted = vec!["call-b".to_string()];

        assert_eq!(
            unexecuted_tool_call_ids(&group_event, &completed, &aborted),
            vec!["call-c".to_string()],
            "已完成的与已打断的都不该被补成未执行"
        );
        assert_eq!(
            unexecuted_tool_call_ids(&group_event, &completed, &[]),
            vec!["call-b".to_string(), "call-c".to_string()],
            "没有打断记录时，除已完成外的调用都算未执行"
        );
    }

    /// 组内一条被中止、另一条跑完：执行器本身也要把跑完那条的结果交出来。
    struct AbortRuntimeTool;

    impl RuntimeToolDyn for AbortRuntimeTool {
        fn name(&self) -> String {
            "team_send".to_string()
        }

        fn is_mcp_tool(&self) -> bool {
            false
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(async { Err(CHAT_ABORTED_BY_USER_ERROR.to_string()) })
        }
    }

    #[tokio::test]
    async fn executor_keeps_finished_results_when_a_sibling_call_aborts() {
        let tools: Vec<Arc<dyn RuntimeToolDyn>> = vec![
            Arc::new(TestRuntimeTool {
                name: "read_file",
                mcp: false,
            }),
            Arc::new(AbortRuntimeTool),
        ];
        let on_delta = tauri::ipc::Channel::new(|_| Ok(()));
        let calls = vec![
            PreparedToolCall {
                tool_call_id: "call-a".to_string(),
                tool_name: "read_file".to_string(),
                tool_args: "{}".to_string(),
            },
            PreparedToolCall {
                tool_call_id: "call-b".to_string(),
                tool_name: "team_send".to_string(),
                tool_args: "{}".to_string(),
            },
        ];

        let group = execute_prepared_tool_call_group(
            None,
            "test-session",
            None,
            &tools,
            &on_delta,
            None,
            calls,
        )
        .await;

        assert_eq!(
            group.executed.len(),
            1,
            "同批里跑完的调用结果必须随组结果交付"
        );
        assert_eq!(group.executed[0].tool_call_id, "call-a");
        assert_eq!(group.error.as_deref(), Some(CHAT_ABORTED_BY_USER_ERROR));
        assert_eq!(group.aborted_call_ids, vec!["call-b".to_string()]);
    }

    /// 会一直挂着的工具：验证打断不等它，而是当场交付「被用户打断」。
    struct HangingRuntimeTool;

    impl RuntimeToolDyn for HangingRuntimeTool {
        fn name(&self) -> String {
            "hang_forever".to_string()
        }

        fn is_mcp_tool(&self) -> bool {
            false
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(async {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                Ok(ProviderToolResult::text("太晚了"))
            })
        }
    }

    /// 工具挂着不返回，打断也必须在百毫秒内交付结果，而不是等它。
    #[tokio::test]
    async fn stop_during_tool_returns_within_100ms() {
        let state = crate::tests::test_chat_runtime_state();
        let conversation_id = "conversation-stop-during-tool";
        let tools: Vec<Arc<dyn RuntimeToolDyn>> = vec![Arc::new(HangingRuntimeTool)];
        let on_delta = tauri::ipc::Channel::new(|_| Ok(()));
        let calls = vec![PreparedToolCall {
            tool_call_id: "call-hang".to_string(),
            tool_name: "hang_forever".to_string(),
            tool_args: "{}".to_string(),
        }];

        let stop_state = state.clone();
        let stop_conversation = conversation_id.to_string();
        let chat_key = format!("agent-a::{conversation_id}");
        // 按真实链路登记：停止方按这一轮自己的号记进待停列表。
        register_inflight_chat_abort_handle(
            &state,
            &chat_key,
            "req-stop-during-tool",
            "assistant-stop-during-tool",
        )
        .expect("登记本轮");
        let stop_key = chat_key.clone();
        let stopper = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            request_stop_inflight_chat_round(&stop_state, &stop_key, &stop_conversation)
                .expect("发送结束信号");
        });

        let started = std::time::Instant::now();
        let group = execute_prepared_tool_call_group(
            Some(&state),
            "agent-a::conversation-stop-during-tool",
            Some(conversation_id),
            &tools,
            &on_delta,
            None,
            calls,
        )
        .await;
        let elapsed = started.elapsed();
        stopper.await.expect("停止任务不应 panic");

        assert!(
            elapsed < std::time::Duration::from_millis(100),
            "打断必须在百毫秒内返回，实际耗时 {:?}",
            elapsed
        );
        assert_eq!(
            group.aborted_call_ids,
            vec!["call-hang".to_string()],
            "挂住没返回的调用必须被标成打断"
        );
        assert!(group.executed.is_empty(), "挂住的工具不该产出结果");
    }

    struct TestRuntimeTool {
        name: &'static str,
        mcp: bool,
    }

    impl RuntimeToolDyn for TestRuntimeTool {
        fn name(&self) -> String {
            self.name.to_string()
        }

        fn is_mcp_tool(&self) -> bool {
            self.mcp
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(async { Ok(ProviderToolResult::text("ok")) })
        }
    }

    fn test_tool(name: &'static str, mcp: bool) -> Arc<dyn RuntimeToolDyn> {
        Arc::new(TestRuntimeTool { name, mcp })
    }

    fn resolved_api_for_gate() -> ResolvedApiConfig {
        ResolvedApiConfig {
            login_provider: String::new(),
            provider_id: None,
            provider_api_keys: Vec::new(),
            provider_key_cursor: 0,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            model: "gpt-4o-mini".to_string(),
            reasoning_effort: None,
            temperature: None,
            max_output_tokens: None,
            prompt_cache_key: None,
            extra_headers: Vec::new(),
            client_user_agent: None,
            codex_auth: None,
            codex_custom_api_key: None,
            codex_originator: None,
            codex_residency_requirement: None,
        }
    }

    #[tokio::test]
    async fn qq_guild_provider_headers_isolate_dispatch_but_keep_tool_and_usage_keys() {
        const CHAT: &str = "qq-board-test";
        let tool_key = inflight_chat_key("agent-test", Some(CHAT));
        let events = [crate::tests::qq_board_test_event("11", "查询本板块")];
        let mut sources = collect_remote_im_sources_matching(&events, &[true], |_| true);
        let prompt = qq_guild_round_prompt(CHAT, &events, &sources)
            .expect("合法频道输入")
            .expect("远端轮");
        let selected = ApiConfig {
            request_format: RequestFormat::Codex,
            ..Default::default()
        };
        let on_delta = tauri::ipc::Channel::new(|_| Ok(()));
        for assistant_id in ["dispatch-a", "dispatch-b"] {
            let provider_id = dispatch_provider_session_id(&sources, CHAT, assistant_id);
            let mut api = resolved_api_for_gate();
            api.request_format = RequestFormat::Codex;
            api.base_url = "https://example.invalid/v1".into();
            api.api_key = "synthetic".into();
            sync_codex_conversation_request_key(&mut api, provider_id);
            let mut runtime = build_genai_tool_loop_runtime(
                &AppConfig::default(),
                &default_agent(),
                &api,
                &api.model,
                prompt.clone(),
                empty_runtime_tool_assembly(Vec::new()),
                genai::adapter::AdapterKind::OpenAIResp,
                &selected,
                &api,
                None,
                None,
                &on_delta,
                3,
                None,
                &tool_key,
                Some(CHAT),
                provider_id,
                1,
            )
            .await
            .expect("仅构造运行时，不发请求");
            // 首次请求和工具续调使用同一个运行时；这里只取实际请求选项，不访问网络。
            for index in 0..2 {
                runtime.next_round_index = index;
                let ctx = runtime.request_ctx();
                assert_eq!(ctx.chat_session_key, "agent-test::qq-board-test");
                assert_eq!(ctx.usage_conversation_id, Some(CHAT));
                assert_eq!(ctx.provider_session_id, assistant_id);
                let fallback = ctx.non_stream_options(ctx.api_config);
                for options in [ctx.options, &fallback] {
                    assert_eq!(options.prompt_cache_key.as_deref(), Some(assistant_id));
                    let headers = options.extra_headers.as_ref().expect("供应商请求头");
                    for name in ["session-id", "thread-id", "x-client-request-id", "x-pai-session"] {
                        let mut found = false;
                        for (key, value) in headers {
                            if key.as_str().eq_ignore_ascii_case(name) {
                                assert_eq!(value.as_str(), assistant_id, "错误的 {name}");
                                found = true;
                            }
                        }
                        assert!(found, "缺少 {name}");
                    }
                }
            }
        }
        assert_eq!(dispatch_provider_session_id(&[], CHAT, "local"), CHAT);
        sources[0].remote_contact_type = "group".into();
        assert_eq!(dispatch_provider_session_id(&sources, CHAT, "qq-group"), CHAT);
        sources[0].remote_contact_type = "guild".into();
        sources[0].platform = RemoteImPlatform::Feishu;
        assert_eq!(dispatch_provider_session_id(&sources, CHAT, "other"), CHAT);
    }

    async fn run_gate_without_context(
        context_window_tokens: u32,
        trusted_input_tokens: u64,
    ) -> Result<ToolRoundCompactionGate, String> {
        let selected_api = ApiConfig {
            context_window_tokens,
            ..ApiConfig::default()
        };
        let resolved_api = resolved_api_for_gate();
        let on_delta = tauri::ipc::Channel::new(|_| Ok(()));
        let mut pending = Vec::new();
        apply_compaction_preserved_gate_after_tool_round(
            None,
            None,
            &selected_api,
            &resolved_api,
            &on_delta,
            "delegate-session",
            &mut pending,
            Some(trusted_input_tokens),
            "",
            "",
            &serde_json::json!({}),
            &[],
            &[serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-1",
                "content": "ok"
            })],
        )
        .await
    }

    #[test]
    fn missing_compaction_context_over_limit_closes_instead_of_error() {
        let gate = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(run_gate_without_context(1_000, 900))
            .expect("缺少调度上下文且超限时不应失败");
        assert_eq!(gate, ToolRoundCompactionGate::ContextExhausted);
    }

    #[test]
    fn under_limit_without_context_continues() {
        let gate = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(run_gate_without_context(10_000, 100))
            .expect("未超限时不应失败");
        assert_eq!(gate, ToolRoundCompactionGate::Continue);
    }

    #[test]
    fn over_limit_with_context_still_compacts() {
        assert_eq!(
            classify_tool_round_gate(true, true),
            ToolRoundGateIntent::CompactThenRestart
        );
        assert_eq!(
            classify_tool_round_gate(true, false),
            ToolRoundGateIntent::DisableToolsAndClose
        );
        assert_eq!(
            classify_tool_round_gate(false, false),
            ToolRoundGateIntent::WriteThrough
        );
    }

    #[test]
    fn exhausted_round_ignores_tools_and_missing_text_returns_notice() {
        assert_eq!(
            decide_context_exhausted_round("工作停在一半"),
            ContextExhaustedRoundAction::FinishWithReport
        );
        assert_eq!(
            decide_context_exhausted_round("   "),
            ContextExhaustedRoundAction::RequestReport
        );
        assert_eq!(
            CONTEXT_EXHAUSTED_CLOSE_PROMPT,
            "上下文已经耗尽。请立刻汇报，并说明工作未能彻底完成以及原因。不要再调用任何工具。"
        );
        assert_eq!(
            CONTEXT_EXHAUSTED_NO_REPORT_PROMPT,
            "上下文耗尽依然未能完成任务并且没有进行阶段性汇报"
        );
    }

    struct TimeoutReadMediaTool;

    impl RuntimeToolDyn for TimeoutReadMediaTool {
        fn name(&self) -> String {
            READ_MEDIA_TOOL_NAME.to_string()
        }

        fn is_mcp_tool(&self) -> bool {
            false
        }

        fn timeout_override(&self, _args_json: &str) -> Option<std::time::Duration> {
            Some(std::time::Duration::from_millis(1))
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(std::future::pending())
        }
    }

    struct InnerTimeoutReadMediaTool;

    impl RuntimeToolDyn for InnerTimeoutReadMediaTool {
        fn name(&self) -> String {
            READ_MEDIA_TOOL_NAME.to_string()
        }

        fn is_mcp_tool(&self) -> bool {
            false
        }

        fn timeout_override(&self, _args_json: &str) -> Option<std::time::Duration> {
            Some(std::time::Duration::from_secs(1))
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(async { Err("解析超时".to_string()) })
        }
    }

    #[tokio::test]
    async fn read_media_timeout_should_return_normal_tool_result() {
        let tools: Vec<Arc<dyn RuntimeToolDyn>> = vec![Arc::new(TimeoutReadMediaTool)];
        let result = call_runtime_tool_by_name(&tools, READ_MEDIA_TOOL_NAME, "{}")
            .await
            .expect("read_media timeout should be a tool result");

        assert_eq!(result.output, "解析超时");
        assert!(!result.is_error);
    }

    #[tokio::test]
    async fn read_media_inner_timeout_should_return_normal_tool_result() {
        let tools: Vec<Arc<dyn RuntimeToolDyn>> = vec![Arc::new(InnerTimeoutReadMediaTool)];
        let result = call_runtime_tool_by_name(&tools, READ_MEDIA_TOOL_NAME, "{}")
            .await
            .expect("read_media inner timeout should be a tool result");

        assert_eq!(result.output, "解析超时");
        assert!(!result.is_error);
    }

    #[test]
    fn read_media_timeout_should_follow_media_type() {
        assert_eq!(
            read_media_tool_timeout_override(r#"{"path":"C:\\tmp\\image.png"}"#),
            std::time::Duration::from_secs(READ_MEDIA_IMAGE_TOOL_TIMEOUT_SECS)
        );
        assert_eq!(
            read_media_tool_timeout_override(r#"{"path":"C:\\tmp\\audio.mp3"}"#),
            std::time::Duration::from_secs(READ_MEDIA_AUDIO_TOOL_TIMEOUT_SECS)
        );
        assert_eq!(
            read_media_tool_timeout_override(r#"{"path":"C:\\tmp\\video.mp4"}"#),
            std::time::Duration::from_secs(READ_MEDIA_VIDEO_TOOL_TIMEOUT_SECS)
        );
    }

    #[test]
    fn get_tool_should_invalidate_tool_assembly() {
        // 装配一轮只做一次：get_tool 之后折叠的 MCP 工具才进工具表；不失效装配，
        // 模型在本次调度里就永远看不到它刚拿到的那件工具。
        assert!(tool_result_invalidates_tool_assembly(GETTOOL_TOOL_NAME));
        // 只读工具与消息类工具不改判定输入，重建纯属浪费。
        for name in [
            "team_info",
            "team_read",
            "team_send",
            "team_model",
            "team_report",
            "read",
            "",
        ] {
            assert!(
                !tool_result_invalidates_tool_assembly(name),
                "{name} 不该触发装配重建"
            );
        }
    }

    #[test]
    fn stateful_builtin_tools_should_be_serial_tools() {
        let tools = vec![
            test_tool("exec", false),
            test_tool("config", false),
            test_tool("shell_exec", false),
            test_tool("write", false),
            test_tool("delete", false),
            test_tool("update", false),
            test_tool("move", false),
            test_tool("update_todo", false),
            test_tool("timer", false),
            test_tool("progress", false),
            test_tool("remember", false),
            test_tool("plan", false),
            test_tool("image_generate", false),
            test_tool("image_edit", false),
            test_tool("remote_im_send", false),
            test_tool("contact_send_files", false),
            test_tool("team_recruit", false),
            test_tool("read", false),
            test_tool("fetch", false),
            test_tool("websearch", false),
            test_tool("recall", false),
        ];
        let definitions = Vec::<ProviderToolDefinition>::new();

        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "exec"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "config"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "shell_exec"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "write"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "delete"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "update"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "move"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "update_todo"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "timer"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "progress"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "remember"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "plan"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "image_generate"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "image_edit"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "remote_im_send"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "contact_send_files"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "team_recruit"));
        assert!(!runtime_tool_call_requires_serial_execution(&tools, &definitions, "read"));
        assert!(!runtime_tool_call_requires_serial_execution(&tools, &definitions, "fetch"));
        assert!(!runtime_tool_call_requires_serial_execution(&tools, &definitions, "websearch"));
        assert!(!runtime_tool_call_requires_serial_execution(&tools, &definitions, "recall"));
        assert!(
            !runtime_tool_call_requires_serial_execution(&tools, &definitions, "code_execution"),
            "code_execution 允许并发，不能进入串行名单"
        );
    }

    fn prepared_test_call(id: &str, name: &str) -> PreparedToolCall {
        PreparedToolCall {
            tool_call_id: id.to_string(),
            tool_name: name.to_string(),
            tool_args: "{}".to_string(),
        }
    }

    #[test]
    fn serial_tool_should_split_parallel_batches() {
        let tools = vec![
            test_tool("read", false),
            test_tool("fetch", false),
            test_tool("exec", false),
            test_tool("update_todo", false),
            test_tool("mcp_lookup", true),
            test_tool("recall", false),
        ];
        let definitions = vec![ProviderToolDefinition::new(
            "mcp_lookup",
            "Search external data without changing state.",
            serde_json::json!({"type":"object"}),
        )];

        let batches = split_prepared_tool_calls_into_execution_batches(
            &tools,
            &definitions,
            vec![
                prepared_test_call("1", "read"),
                prepared_test_call("2", "fetch"),
                prepared_test_call("3", "exec"),
                prepared_test_call("4", "update_todo"),
                prepared_test_call("5", "mcp_lookup"),
                prepared_test_call("6", "recall"),
            ],
        );
        let grouped_ids = batches
            .into_iter()
            .map(|batch| {
                batch
                    .calls
                    .into_iter()
                    .map(|call| call.tool_call_id)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        assert_eq!(
            grouped_ids,
            vec![
                vec!["1".to_string(), "2".to_string()],
                vec!["3".to_string()],
                vec!["4".to_string()],
                vec!["5".to_string(), "6".to_string()],
            ]
        );
    }

    #[test]
    fn mcp_tools_with_mutating_file_or_shell_semantics_should_be_serial() {
        let tools = vec![
            test_tool("workspace_edit", true),
            test_tool("repo_lookup", true),
            test_tool("profile_lookup", true),
        ];
        let definitions = vec![
            ProviderToolDefinition::new(
                "workspace_edit",
                "Edit files in the workspace.",
                serde_json::json!({"type":"object"}),
            ),
            ProviderToolDefinition::new(
                "repo_lookup",
                "Search repository metadata.",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "file_path": { "type": "string" }
                    }
                }),
            ),
            ProviderToolDefinition::new(
                "profile_lookup",
                "Search profile settings without changing state.",
                serde_json::json!({"type":"object"}),
            ),
        ];

        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "workspace_edit"));
        assert!(runtime_tool_call_requires_serial_execution(&tools, &definitions, "repo_lookup"));
        assert!(!runtime_tool_call_requires_serial_execution(&tools, &definitions, "profile_lookup"));
    }

    #[test]
    fn plan_complete_should_not_become_terminal_outcome() {
        let tool_result = provider_tool_result_from_value("plan", serde_json::json!({
                "action": "complete",
                "path": "E:\\demo\\.pai\\plan\\plan.md",
                "should_stop_tool_loop": false,
                "active_plan_completed": true
            }));

        let deferred = deferred_tool_loop_outcome_from_result(
            "plan",
            r#"{"action":"complete","path":"E:\\demo\\.pai\\plan\\plan.md"}"#,
            &tool_result,
        );

        assert!(deferred.is_none());
    }

    #[test]
    fn auto_approved_plan_present_should_not_become_terminal_outcome() {
        let tool_result = provider_tool_result_from_value("plan", serde_json::json!({
                "action": "present",
                "path": "E:\\demo\\.pai\\plan\\plan.md",
                "should_stop_tool_loop": false,
                "auto_approved": true
            }));

        let deferred = deferred_tool_loop_outcome_from_result(
            "plan",
            r#"{"action":"present","path":"E:\\demo\\.pai\\plan\\plan.md"}"#,
            &tool_result,
        );

        assert!(deferred.is_none());
    }

    #[test]
    fn rejected_exec_result_should_remain_a_tool_result_instead_of_ending_the_round() {
        let tool_result = provider_tool_result_from_value("exec", serde_json::json!({
                "ok": false,
                "approved": false,
                "blockedReason": "absolute_path_not_granted",
                "message": "写入类命令只能作用于已配置工作目录；未纳管绝对路径仅允许读取。"
            }));

        assert!(terminal_plan_present_result(
            "exec",
            r#"{"command":"echo hi > E:\\outside.txt"}"#,
            &tool_result,
        )
        .is_none());

        let history_content = project_provider_tool_result(None, "exec", &tool_result).text;
        assert!(history_content.contains("Exit code: -1"));
        assert!(history_content.contains("已配置工作目录"));
        assert!(!history_content.contains("本轮调度已终止"));
    }

    #[test]
    fn guided_close_reply_should_be_visible_model_reply_with_tool_history() {
        let reply = tool_loop_guided_close_reply(
            String::new(),
            vec![serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "{\"ok\":true}"
            })],
            Some(12),
        );

        assert_eq!(
            model_reply_content_state(&reply),
            ModelReplyContentState::Visible
        );
        assert!(reply.assistant_text.is_empty());
        assert_eq!(reply.tool_history_events.len(), 1);
        assert_eq!(reply.trusted_input_tokens, Some(12));
        assert!(reply.assistant_provider_meta.is_some());
    }

    #[test]
    fn finalize_remote_im_stop_model_reply_should_keep_send_completion_text() {
        let reply = finalize_remote_im_stop_model_reply(
            "",
            String::new(),
            None,
            vec![serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "{\"ok\":true,\"action\":\"send\"}"
            })],
            None,
        );

        assert!(!reply.suppress_assistant_message);
        assert_eq!(reply.assistant_text, "已发送完成。");
        assert_eq!(reply.final_response_text, "已发送完成。");
        assert!(reply.usage.is_none(), "工具轮收口不写正文用量，避免与工具事件重复");
    }

    #[test]
    fn tool_loop_round_response_value_should_keep_reasoning_content() {
        let response = tool_loop_round_response_value("准备调用工具", "先读取目标文件确认结构", &[], None);

        assert_eq!(response["assistantText"].as_str(), Some("准备调用工具"));
        assert_eq!(
            response["reasoningContent"].as_str(),
            Some("先读取目标文件确认结构")
        );
        assert!(response["toolCalls"].as_array().is_some_and(|items| items.is_empty()));
    }

    #[test]
    fn unwrap_tool_call_arguments_should_unwrap_double_escaped_object() {
        // write 长内容：整个对象被模型包成字符串再转义
        let arg = serde_json::json!(
            "{\"path\":\"a.md\",\"content\":\"# 标题\\n内容 \\\"引号\\\"\"}"
        );
        let normalized = unwrap_tool_call_arguments(&arg);
        let parsed = serde_json::from_str::<serde_json::Value>(&normalized).unwrap();
        assert!(parsed.is_object());
        assert_eq!(parsed["path"], "a.md");
        assert!(parsed["content"].as_str().unwrap().contains("引号"));
    }

    #[test]
    fn unwrap_tool_call_arguments_should_keep_normal_object_unchanged() {
        let arg = serde_json::json!({"path": "a.rs"});
        assert_eq!(unwrap_tool_call_arguments(&arg), r#"{"path":"a.rs"}"#);
    }

    #[test]
    fn unwrap_tool_call_arguments_should_keep_unparsable_string() {
        let arg = serde_json::json!("not json at all");
        assert_eq!(unwrap_tool_call_arguments(&arg), "not json at all");
    }

    #[test]
    fn tool_loop_assistant_message_should_unwrap_double_escaped_tool_arguments() {
        let tool_call = genai::chat::ToolCall {
            call_id: "call_1".to_string(),
            fn_name: "write".to_string(),
            fn_arguments: serde_json::json!("{\"path\":\"a.md\",\"content\":\"# 标题\"}"),
            thought_signatures: None,
        };
        let message = tool_loop_assistant_message("", &[tool_call], "");
        let tool_call_part = message
            .content
            .parts()
            .iter()
            .find_map(|part| match part {
                genai::chat::ContentPart::ToolCall(tool_call) => Some(tool_call),
                _ => None,
            })
            .expect("tool call part");
        assert!(tool_call_part.fn_arguments.is_object());
        assert_eq!(tool_call_part.fn_arguments["path"], "a.md");
    }

    #[test]
    fn tool_loop_assistant_message_should_render_invalid_args_as_text_not_tool_call() {
        // 截断 JSON 对象文本（与真实故障 4de438c6 同类结构：content 未闭合）
        let truncated = "{\"path\": \"a.md\", \"content\": \"# 未闭合";
        let tool_call = genai::chat::ToolCall {
            call_id: "call_bad".to_string(),
            fn_name: "write".to_string(),
            fn_arguments: serde_json::json!(truncated),
            thought_signatures: None,
        };
        let message = tool_loop_assistant_message("", &[tool_call], "");
        let has_tool_call_part = message
            .content
            .parts()
            .iter()
            .any(|part| matches!(part, genai::chat::ContentPart::ToolCall(_)));
        assert!(
            !has_tool_call_part,
            "非法参数不得产生结构化 ToolCall（模型端会 400）"
        );
        let texts = message.content.texts();
        assert!(texts.iter().any(|t| t.contains("write") && t.contains(truncated)),
            "应转成保留原始参数与失败事实的文本，实际={:?}", texts);
    }

    #[test]
    fn tool_call_arguments_are_executable_should_reject_invalid_and_non_object() {
        let ok = |args: serde_json::Value| genai::chat::ToolCall {
            call_id: "c".to_string(),
            fn_name: "write".to_string(),
            fn_arguments: args,
            thought_signatures: None,
        };
        // 合法对象
        assert!(tool_call_arguments_are_executable(&ok(serde_json::json!({"path": "a.md"}))));
        // 合法 double-escaped 对象字符串
        assert!(tool_call_arguments_are_executable(&ok(serde_json::json!(
            "{\"path\":\"a.md\",\"content\":\"# 标题\"}"
        ))));
        // 截断 JSON：拒绝
        assert!(!tool_call_arguments_are_executable(&ok(serde_json::json!(
            "{\"path\": \"a.md\", \"content\": \"# 未闭合"
        ))));
        // 非 object（裸字符串 / 数组 / 数字）：拒绝
        assert!(!tool_call_arguments_are_executable(&ok(serde_json::json!("not json"))));
        assert!(!tool_call_arguments_are_executable(&ok(serde_json::json!([1, 2, 3]))));
        assert!(!tool_call_arguments_are_executable(&ok(serde_json::json!(42))));
    }

    #[test]
    fn unwrap_tool_call_arguments_should_bound_deep_unwrap_layers() {
        // 多层字符串包裹，解到上限层后停止，不会死循环
        let arg = serde_json::json!("\"\\\"deep\\\"\"");
        let normalized = unwrap_tool_call_arguments(&arg);
        // 解 3 层：最内层是字符串 "deep"，达到上限返回其序列化文本
        assert!(!normalized.is_empty());
    }

    #[test]
    fn tool_loop_assistant_message_should_preserve_gemini_thought_signatures() {
        let tool_calls = vec![genai::chat::ToolCall {
            call_id: "call-read-media".to_string(),
            fn_name: "read_media".to_string(),
            fn_arguments: serde_json::json!({"path": "image.png"}),
            thought_signatures: Some(vec!["gemini-signature".to_string()]),
        }];

        let message = tool_loop_assistant_message("我来读取图片", &tool_calls, "先检查图片内容");
        let parts = message.content.parts();

        assert!(matches!(
            parts.first(),
            Some(genai::chat::ContentPart::ThoughtSignature(signature)) if signature == "gemini-signature"
        ));
        assert!(matches!(
            parts.get(1),
            Some(genai::chat::ContentPart::Text(text)) if text == "我来读取图片"
        ));
        assert!(matches!(
            parts.get(2),
            Some(genai::chat::ContentPart::ToolCall(tool_call)) if tool_call.fn_name == "read_media"
        ));
    }

    #[test]
    fn assistant_tool_group_history_event_value_should_keep_reasoning_once_for_multiple_tools() {
        let tool_calls = vec![
            genai::chat::ToolCall {
                call_id: "call-a".to_string(),
                fn_name: "read".to_string(),
                fn_arguments: serde_json::json!({"path": "a.rs"}),
                thought_signatures: None,
            },
            genai::chat::ToolCall {
                call_id: "call-b".to_string(),
                fn_name: "read".to_string(),
                fn_arguments: serde_json::json!({"path": "b.rs"}),
                thought_signatures: None,
            },
        ];

        let event = assistant_tool_group_history_event_value(
            "三个并发 shell 跑完后我再汇总。",
            &tool_calls,
            "先同时读取两个文件",
            None,
        );

        assert_eq!(event["role"].as_str(), Some("assistant"));
        assert_eq!(
            event["content"].as_str(),
            Some("三个并发 shell 跑完后我再汇总。")
        );
        assert_eq!(event["reasoning_content"].as_str(), Some("先同时读取两个文件"));
        assert_eq!(event["tool_calls"].as_array().map(Vec::len), Some(2));
        assert_eq!(event["tool_calls"][0]["id"].as_str(), Some("call-a"));
        assert_eq!(event["tool_calls"][1]["id"].as_str(), Some("call-b"));
        assert!(event.get("u").is_none(), "无真实用量时不挂 u");
    }

    #[test]
    fn assistant_tool_group_history_event_value_should_carry_usage_quad() {
        let tool_calls = vec![genai::chat::ToolCall {
            call_id: "call-a".to_string(),
            fn_name: "read".to_string(),
            fn_arguments: serde_json::json!({"path": "a.rs"}),
            thought_signatures: None,
        }];
        let usage = serde_json::json!({
            "promptTokens": 4200,
            "completionTokens": 150,
            "totalTokens": 4350,
            "cachedTokens": 3000,
            "cacheCreationTokens": 5000,
            "cacheCreation5mTokens": 200,
            "cacheCreation1hTokens": 100,
            "reasoningTokens": 40,
        });
        let event = assistant_tool_group_history_event_value(
            "",
            &tool_calls,
            "",
            Some(&usage),
        );
        assert_eq!(
            event["u"],
            serde_json::json!([4200, 150, 4350, 3000, 5000, 200, 100, 40]),
            "u 必须原样保留 genai 的 8 个固定字段，不做合成或丢弃"
        );
        assert!(event.get("usage").is_none(), "旧的 usage 形状已被 u 取代");
    }

    #[test]
    fn usage_value_to_usage_octuple_should_use_zero_for_missing_fields() {
        let usage = serde_json::json!({
            "promptTokens": 10,
            "completionTokens": null,
        });
        assert_eq!(
            usage_value_to_usage_octuple(&usage),
            serde_json::json!([10, 0, 0, 0, 0, 0, 0, 0])
        );
    }

    #[test]
    fn usage_value_to_usage_octuple_should_preserve_ttl_breakdown_independently() {
        let usage = serde_json::json!({
            "promptTokens": 10,
            "cacheCreationTokens": null,
            "cacheCreation5mTokens": 200,
            "cacheCreation1hTokens": 100,
        });
        assert_eq!(
            usage_value_to_usage_octuple(&usage),
            serde_json::json!([10, 0, 0, 0, 0, 200, 100, 0]),
            "8 元组原样保留各字段，不做加法合成"
        );
    }

    #[test]
    fn latest_tool_result_estimate_should_only_count_current_tool_group() {
        let events = vec![
            serde_json::json!({
                "role": "assistant",
                "tool_calls": [{"id": "call-a"}]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-a",
                "content": "上一轮工具结果应该已经进入模型用量"
            }),
            serde_json::json!({
                "role": "assistant",
                "tool_calls": [{"id": "call-b"}]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-b",
                "content": "当前工具结果"
            }),
        ];

        let latest = estimate_latest_tool_result_content_tokens(&events);
        let all_results =
            estimated_tokens_for_text("上一轮工具结果应该已经进入模型用量当前工具结果")
                .ceil() as u64;

        assert!(latest > 0);
        assert!(latest < all_results);
    }

    #[test]
    fn assistant_tool_group_stream_event_value_should_not_include_reasoning_content() {
        let tool_calls = vec![genai::chat::ToolCall {
            call_id: "call-a".to_string(),
            fn_name: "read".to_string(),
            fn_arguments: serde_json::json!({"path": "a.rs"}),
            thought_signatures: None,
        }];

        let event = assistant_tool_group_stream_event_value(
            "三个并发 shell 跑完后我再汇总。",
            &tool_calls,
        );

        assert_eq!(event["role"].as_str(), Some("assistant"));
        assert!(event.get("reasoning_content").is_none());
        assert_eq!(event["tool_calls"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn insert_before_trailing_user_history_events_should_keep_tools_before_sidecars() {
        let mut events = vec![
            serde_json::json!({
                "role": "assistant",
                "tool_calls": [{"id": "call-a"}, {"id": "call-b"}]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-a",
                "content": "工具 A 结果"
            }),
            serde_json::json!({
                "role": "user",
                "content": "[desktop screenshot forwarded as user image]"
            }),
        ];

        insert_before_trailing_user_history_events(
            &mut events,
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-b",
                "content": "工具 B 结果"
            }),
        );

        assert_eq!(events[0]["role"].as_str(), Some("assistant"));
        assert_eq!(events[1]["tool_call_id"].as_str(), Some("call-a"));
        assert_eq!(events[2]["tool_call_id"].as_str(), Some("call-b"));
        assert_eq!(events[3]["role"].as_str(), Some("user"));
    }

    #[test]
    fn insert_before_trailing_user_messages_should_keep_tool_responses_before_sidecars() {
        let mut messages = vec![
            genai::chat::ChatMessage::assistant("assistant"),
            genai::chat::ChatMessage::from(genai::chat::ToolResponse::new(
                "call-a",
                "工具 A 结果",
            )),
            genai::chat::ChatMessage::user("sidecar"),
        ];

        insert_before_trailing_user_messages(
            &mut messages,
            genai::chat::ChatMessage::from(genai::chat::ToolResponse::new(
                "call-b",
                "工具 B 结果",
            )),
        );

        assert!(matches!(messages[0].role, genai::chat::ChatRole::Assistant));
        assert!(matches!(messages[1].role, genai::chat::ChatRole::Tool));
        assert!(matches!(messages[2].role, genai::chat::ChatRole::Tool));
        assert!(matches!(messages[3].role, genai::chat::ChatRole::User));
    }

    #[test]
    fn normalized_tool_args_signature_should_ignore_json_key_order() {
        let left = normalized_tool_args_signature(r#"{"b":2,"a":1}"#);
        let right = normalized_tool_args_signature(r#"{"a":1,"b":2}"#);

        assert_eq!(left, right);
    }

    #[test]
    fn tool_repeat_guard_should_block_after_three_identical_calls() {
        let mut guard = ToolRepeatGuard::default();
        let mut streak = 0usize;
        for _ in 0..4 {
            streak = register_tool_repeat_attempt(&mut guard, "read_file", r#"{"path":"a.txt"}"#);
        }

        assert_eq!(streak, 4);
        assert!(streak > REPEATED_TOOL_CALL_BLOCK_THRESHOLD);
    }

    #[test]
    fn tool_repeat_guard_should_count_identical_calls_once_per_batch() {
        let mut guard = ToolRepeatGuard::default();
        let mut batch_signatures = std::collections::HashSet::new();
        let mut streak = 0usize;
        for index in 0..4 {
            streak = register_tool_repeat_attempt_once_per_batch(
                &mut guard,
                &mut batch_signatures,
                "delegate",
                r#"{"agent_id":"deputy-agent","mode":"sync"}"#,
            );
            assert!(
                streak <= REPEATED_TOOL_CALL_BLOCK_THRESHOLD,
                "同批第 {} 个相同委托不应触发重复调用熔断",
                index + 1
            );
        }

        assert_eq!(streak, 1);
        assert_eq!(guard.same_call_streak, 1);
    }

    #[test]
    fn empty_tool_args_should_use_short_repeat_threshold() {
        assert!(tool_args_effectively_empty(""));
        assert!(tool_args_effectively_empty("{}"));
        assert!(tool_args_effectively_empty("[]"));
        assert!(tool_args_effectively_empty("null"));
        assert!(tool_args_effectively_empty("\"\""));
        assert!(!tool_args_effectively_empty(r#"{"query":"abc"}"#));

        let mut guard = ToolRepeatGuard::default();
        let first = register_tool_repeat_attempt(&mut guard, "akasha_search", "{}");
        let second = register_tool_repeat_attempt(&mut guard, "akasha_search", "{}");

        assert_eq!(first, 1);
        assert_eq!(second, 2);
        assert!(second <= REPEATED_TOOL_CALL_BLOCK_THRESHOLD);
    }

    #[test]
    fn tool_repeat_guard_should_reset_when_args_change() {
        let mut guard = ToolRepeatGuard::default();
        for _ in 0..4 {
            let _ = register_tool_repeat_attempt(&mut guard, "read_file", r#"{"path":"a.txt"}"#);
        }

        let streak = register_tool_repeat_attempt(&mut guard, "read_file", r#"{"path":"b.txt"}"#);

        assert_eq!(streak, 1);
    }

    #[test]
    fn tool_repeat_guard_should_reset_when_tool_changes() {
        let mut guard = ToolRepeatGuard::default();
        for _ in 0..4 {
            let _ = register_tool_repeat_attempt(&mut guard, "read_file", r#"{"path":"a.txt"}"#);
        }

        let streak = register_tool_repeat_attempt(&mut guard, "exec", r#"{"command":"dir"}"#);

        assert_eq!(streak, 1);
    }

    #[test]
    fn append_tool_loop_transient_history_to_prepared_should_expand_tool_events() {
        let mut prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "继续".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let events = vec![
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "先看当前窗口列表",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "xcap",
                        "arguments": "{\"method\":\"list_windows\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "{\"ok\":true}"
            }),
        ];

        append_tool_loop_transient_history_to_prepared(&mut prepared, &events);

        assert_eq!(prepared.history_messages.len(), 2);
        assert_eq!(prepared.history_messages[0].role, "assistant");
        assert!(prepared.history_messages[0].tool_calls.is_some());
        assert_eq!(
            prepared.history_messages[0].reasoning_content.as_deref(),
            Some("先看当前窗口列表")
        );
        assert_eq!(prepared.history_messages[1].role, "tool");
        assert_eq!(
            prepared.history_messages[1].tool_call_id.as_deref(),
            Some("call_1")
        );
    }

    #[test]
    fn append_tool_loop_transient_history_to_prepared_should_keep_reasoning_when_continuing_request(
    ) {
        let mut prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![PreparedHistoryMessage {
                role: "user".to_string(),
                text: "继续".to_string(),
                extra_text_blocks: Vec::new(),
                user_time_text: None,
                images: Vec::new(),
                audios: Vec::new(),
                tool_calls: None,
                tool_call_id: None,
                reasoning_content: None,
            }],
            latest_user_text: "再继续".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let events = vec![
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第1轮先看窗口",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "xcap",
                        "arguments": "{\"method\":\"list_windows\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "{\"ok\":true,\"windows\":3}"
            }),
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第2轮再截图确认",
                "tool_calls": [{
                    "id": "call_2",
                    "type": "function",
                    "function": {
                        "name": "xcap",
                        "arguments": "{\"method\":\"capture_active\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_2",
                "content": "{\"ok\":true,\"image\":\"cached\"}"
            }),
        ];

        append_tool_loop_transient_history_to_prepared(&mut prepared, &events);
        let request = build_genai_chat_request(&prepared)
            .expect("build_genai_chat_request should succeed");

        let assistant_reasonings = request
            .messages
            .iter()
            .filter(|message| matches!(message.role, genai::chat::ChatRole::Assistant))
            .flat_map(|message| message.content.reasoning_contents().into_iter())
            .map(str::to_string)
            .collect::<Vec<_>>();

        assert_eq!(
            assistant_reasonings,
            vec!["第1轮先看窗口".to_string(), "第2轮再截图确认".to_string()]
        );
    }
}
