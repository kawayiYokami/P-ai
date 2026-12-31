/// 请求段的只读上下文。
///
/// 这些值整轮不变且都是引用或小 Copy，故只借不搬：一旦它们也进 `ToolLoopState`，
/// 同一份配置就会出现两个来源，状态机接管后会分不清谁是权威。
struct ToolLoopRequestCtx<'a> {
    api_config: &'a ResolvedApiConfig,
    adapter_kind: genai::adapter::AdapterKind,
    model_name: &'a str,
    selected_api: &'a ApiConfig,
    tool_abort_state: Option<&'a AppState>,
    usage_conversation_id: Option<&'a str>,
    provider_session_id: &'a str,
    remote_forward: bool,
    chat_session_key: &'a str,
    on_delta: &'a tauri::ipc::Channel<AssistantDeltaEvent>,
    request_max_attempts: u32,
    client: &'a genai::Client,
    options: &'a genai::chat::ChatOptions,
}

impl ToolLoopRequestCtx<'_> {
    // 回退时使用刷新后的供应商配置，但不改变本轮会话标识。
    fn non_stream_options(&self, api_config: &ResolvedApiConfig) -> genai::chat::ChatOptions {
        build_provider_genai_chat_options(
            api_config,
            self.adapter_kind,
            true,
            Some(self.provider_session_id),
            false,
        )
    }
}

/// 请求段的结果。
///
/// `Stopped` 表示整段请求被结束信号中止：这一轮按正常完结收束，不产生错误、
/// 不进候选模型的内容判定、不再发起下一次请求。ModelReply 由驱动方按当时的
/// 累积量构造，请求段只负责声明「停了」——累积量只有驱动方持有全貌。
enum RequestRoundOutcome {
    Completed(GenaiToolLoopRoundOutput),
    Stopped,
}

/// 跑一轮模型请求（含空轮次重发），返回本轮模型输出。
///
/// 对 `state` 只读：本轮产出的累积由调用方在拿到结果后统一合入，
/// 失败尝试的内容不污染跨轮累积。
async fn request_round_stream(
    ctx: &ToolLoopRequestCtx<'_>,
    state: &ToolLoopState,
    round_index: usize,
    round_started_at: std::time::Instant,
    prefix_text_boundary: bool,
    shape: RoundRequestShape,
) -> Result<RequestRoundOutcome, String> {
    runtime_log_debug(format!(
        "[聊天] 阶段=tool_loop.round_model_request.start 模式=stream 轮次={} 模型={} 模型配置={}",
        round_index + 1,
        ctx.model_name,
        ctx.selected_api.id,
    ));
    push_tool_loop_round_start(
        ctx.tool_abort_state,
        ctx.chat_session_key,
        ctx.selected_api.name.as_str(),
        ctx.model_name,
        if state.tools_disabled_for_context_exhaustion {
            None
        } else {
            runtime_tool_names_for_log(&state.tool_assembly)
        },
    );
    // 并发闸门在外层持有，重试退避期间保持占用、不释放：
    // 一次模型调用（含重试等待）占用一个名额。
    let _provider_concurrency_guard = maybe_acquire_provider_concurrency_guard(
        ctx.tool_abort_state,
        ctx.api_config,
        ctx.model_name,
    )
    .await?;
    // 零 delta 门禁 + 空轮次重发同一请求：推过任何 delta（文本/推理）就不再重试；
    // 有工具调用的轮次直接走执行；纯空轮次原样重发，不重跑之前轮次的工具。
    let request_future = retry_request_once(
        ctx.request_max_attempts,
        genai_tool_loop_round_should_retry,
        || async {
            let mut pushed_any = false;
            // 内层块即原来的单轮请求体：所有 `?` 与 `return Err` 都收敛到内层，
            // 门禁量只在闭包局部维护，随元组返回，不借用外部。
            let outcome = async {
                let mut emit_text_boundary_before_next_chunk = prefix_text_boundary;
                let mut turn_text = String::new();
                let mut turn_reasoning = String::new();
                let mut reasoning_delta_emitted = false;
                let mut turn_tool_calls = Vec::<genai::chat::ToolCall>::new();
                let mut round_trusted_input_tokens = None;
                let mut round_usage = None;
                let mut round_assistant_provider_meta = None::<Value>;

                // 每次尝试换下一个 key：key 在 target/spec 里。复用现有构造
                // 只取 spec（顺带产出的 client 丢弃，client 本身不带 key）。
                let attempt_api_key = consume_api_key_for_request(ctx.api_config);
                let attempt_service_target = build_provider_genai_service_target(
                    ctx.api_config,
                    ctx.adapter_kind,
                    ctx.model_name,
                    attempt_api_key.clone(),
                );
                let (_, attempt_model_spec) = build_provider_genai_client_and_model_spec_from_target(
                    ctx.api_config,
                    ctx.model_name,
                    attempt_api_key,
                    attempt_service_target,
                )?;
                let stream_guard = StreamFailureGuard::new(
                    ctx.tool_abort_state.map(|app_state| app_state.data_path.clone()),
                    ctx.usage_conversation_id.map(str::to_string),
                );
                let round_options = stream_guard.attach(ctx.options.clone());
                let mut redaction;
                let mut received_text = false;
                let mut stream = {
                    let mut request =
                        round_request_chat_request(state, shape, ctx.adapter_kind, "genai_tool_loop_stream");
                    redaction = mask_chat_request(
                        &mut request, ctx.tool_abort_state, ctx.usage_conversation_id, ctx.remote_forward,
                    )?;
                    let exec_stream = ctx.client.exec_chat_stream(
                        attempt_model_spec.clone(),
                        request,
                        Some(&round_options),
                    );
                    tokio::pin!(exec_stream);
                    let build_stream_error =
                        |err: genai::Error| format!("GenAI 流式请求构建失败：{err}");
                    let stop_conversation_id = ctx
                        .usage_conversation_id
                        .map(str::trim)
                        .filter(|value| !value.is_empty());
                    let connected = match (ctx.tool_abort_state, stop_conversation_id) {
                        (Some(app_state), Some(stop_cid)) => {
                            // 建连也必须能被结束：provider 不接、不回时，裸 await 会一直挂到超时，
                            // 用户按了停止却毫无反应。本轮被点名就不等了。
                            let stop_ids =
                                inflight_round_request_ids_by_conversation(app_state, stop_cid);
                            match race_with_chat_stop(app_state, &stop_ids, &mut exec_stream).await
                            {
                                Some(result) => result,
                                None => {
                                    runtime_log_info(format!(
                                        "[聊天] 建连阶段本轮已被点名，不再发请求 会话={}",
                                        stop_cid
                                    ));
                                    return Ok(GenaiToolLoopRoundOutput {
                                        turn_text: String::new(),
                                        turn_reasoning: String::new(),
                                        reasoning_delta_emitted: false,
                                        turn_tool_calls: Vec::new(),
                                        trusted_input_tokens: None,
                                        usage: None,
                                        assistant_provider_meta: None,
                                    });
                                }
                            }
                        }
                        _ => (&mut exec_stream).await,
                    };
                    connected.map_err(build_stream_error)?.stream
                };
                let batcher = DeltaBatcher::new(ctx.on_delta);

                // 结束信号：读到就按「流已结束」处理，已收到的增量就是本轮正文。
                let stop_check_conversation_id = ctx
                    .usage_conversation_id
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                loop {
                    // 模型停顿时分片的增量不能一直卡在缓冲里：等下一个分片超时就先发出去。
                    let chunk = match tokio::time::timeout(DELTA_FLUSH_WINDOW, stream.next()).await
                    {
                        Ok(Some(chunk)) => chunk,
                        Ok(None) => break,
                        Err(_) => {
                            batcher.flush();
                            continue;
                        }
                    };
                    if let (Some(app_state), Some(stop_cid)) =
                        (ctx.tool_abort_state, stop_check_conversation_id)
                    {
                        if round_stop_requested(app_state, &state.round_stop_ids) {
                            runtime_log_info(format!(
                                "[聊天] 流式读到本轮被点名，按流结束处理 会话={}",
                                stop_cid
                            ));
                            break;
                        }
                    }
                    match chunk {
                        Ok(genai::chat::ChatStreamEvent::Start) => {}
                        Ok(genai::chat::ChatStreamEvent::Heartbeat) => {}
                        Ok(genai::chat::ChatStreamEvent::Chunk(mut text)) => {
                            received_text |= !text.content.is_empty();
                            if let Some(session) = &mut redaction {
                                text.content = session.push(&text.content);
                            }
                            if emit_text_boundary_before_next_chunk && !text.content.is_empty() {
                                push_text_delta_event(&batcher, "\n");
                                emit_text_boundary_before_next_chunk = false;
                            }
                            push_text_delta_event(&batcher, &text.content);
                            turn_text.push_str(&text.content);
                        }
                        Ok(genai::chat::ChatStreamEvent::ReasoningChunk(reasoning)) => {
                            if !reasoning.content.is_empty() {
                                turn_reasoning.push_str(&reasoning.content);
                                push_reasoning_delta_event(&batcher, &reasoning.content);
                                reasoning_delta_emitted = true;
                            }
                        }
                        Ok(genai::chat::ChatStreamEvent::ThoughtSignatureChunk(_)) => {}
                        Ok(genai::chat::ChatStreamEvent::ToolCallChunk(_)) => {}
                        Ok(genai::chat::ChatStreamEvent::End(end)) => {
                            round_trusted_input_tokens = end
                                .captured_usage
                                .as_ref()
                                .and_then(|usage| usage.prompt_tokens)
                                .and_then(|value| u64::try_from(value).ok())
                                .filter(|value| *value > 0);
                            round_usage =
                                end.captured_usage.as_ref().and_then(genai_usage_to_log_value);
                            round_assistant_provider_meta = genai_response_id_provider_meta(
                                end.captured_response_id.as_deref(),
                            );
                            if let Some(usage) = round_usage.as_ref() {
                                let usage_provider_key =
                                    usage_provider_key_from_api_config(ctx.api_config);
                                add_provider_usage_delta_to_conversation(
                                    ctx.tool_abort_state,
                                    ctx.usage_conversation_id,
                                    Some(usage_provider_key.as_str()),
                                    Some(ctx.model_name),
                                    usage,
                                );
                            }
                            if !received_text && turn_text.is_empty() {
                                if let Some(captured_texts) = end
                                    .captured_content
                                    .as_ref()
                                    .map(|content| content.texts())
                                    .filter(|texts| !texts.is_empty())
                                {
                                    let joined = restore_chat_text(&redaction, join_model_text_blocks(captured_texts));
                                    turn_text = joined.clone();
                                    if emit_text_boundary_before_next_chunk && !joined.is_empty() {
                                        push_text_delta_event(&batcher, "\n");
                                        emit_text_boundary_before_next_chunk = false;
                                    }
                                    push_text_delta_event(&batcher, &joined);
                                }
                            }
                            if turn_reasoning.is_empty() {
                                if let Some(captured_reasoning) = end
                                    .captured_reasoning_content
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|value| !value.is_empty())
                                {
                                    turn_reasoning = captured_reasoning.to_string();
                                    push_reasoning_delta_event(&batcher, captured_reasoning);
                                    reasoning_delta_emitted = true;
                                }
                            }
                            if let Some(captured_content) = end.captured_content.as_ref() {
                                turn_tool_calls = captured_content
                                    .tool_calls()
                                    .into_iter()
                                    .cloned()
                                    .collect::<Vec<_>>();
                            }
                        }
                        Err(err) => {
                            stream_guard.note_stream_error(&err);
                            // 传输中断 / 块解析失败多半是供应商不规范：当作流正常结束，
                            // 已收到的增量照常保留，只留 warning；空回复会由既有重试接住。
                            if is_stream_anomaly(&err) {
                                runtime_log_warn(format!(
                                    "[聊天] 流式异常，按正常结束收口 任务=tool_loop.round_model_request 轮次={} 已收正文长度={} 原因={}",
                                    round_index + 1,
                                    turn_text.len(),
                                    err
                                ));
                                break;
                            }
                            // 零 delta 门禁上报：本闭包只在 turn 非空或推理已推时才真正
                            // 推过（推正文/思考时内部过滤空内容），派生值精确。
                            pushed_any =
                                tool_loop_round_pushed_any(&turn_text, reasoning_delta_emitted);
                            return Err(format!("GenAI 流式处理失败：{err}"));
                        }
                    }
                }
                if let Some(session) = &mut redaction {
                    let tail = session.finish();
                    if !tail.is_empty() {
                        if emit_text_boundary_before_next_chunk {
                            push_text_delta_event(&batcher, "
");
                        }
                        push_text_delta_event(&batcher, &tail);
                        turn_text.push_str(&tail);
                    }
                }
                batcher.flush();
                pushed_any = tool_loop_round_pushed_any(&turn_text, reasoning_delta_emitted);
                Ok::<GenaiToolLoopRoundOutput, String>(GenaiToolLoopRoundOutput {
                    turn_text,
                    turn_reasoning,
                    reasoning_delta_emitted,
                    turn_tool_calls,
                    trusted_input_tokens: round_trusted_input_tokens,
                    usage: round_usage,
                    assistant_provider_meta: round_assistant_provider_meta,
                })
            }
            .await;
            (outcome, pushed_any)
        },
    );
    // 整段请求（含重试循环）与结束信号赛跑：命中就把整段丢掉，本轮正常完结、不重试。
    // 请求还没发出、正在退避等待、正在等连接，都在这一步结束，不会再有下一次发起。
    let round_output = match ctx.tool_abort_state {
        Some(app_state) if !state.round_stop_ids.is_empty() => {
            match race_with_chat_stop(app_state, &state.round_stop_ids, request_future).await {
                Some(output) => output,
                None => {
                    runtime_log_info(format!(
                        "[聊天] 本轮请求被结束信号中止，按正常完结收束 会话={}",
                        ctx.usage_conversation_id.unwrap_or("(none)")
                    ));
                    // 停止：这一轮到此为止，直接按正常完结返回。
                    // 不产生任何错误、不进入候选模型的内容判定、不再发起下一次请求。
                    return Ok(RequestRoundOutcome::Stopped);
                }
            }
        }
        _ => request_future.await,
    };
    runtime_log_info(format!(
        "[聊天] 阶段=tool_loop.round_model_request.finish 模式=stream 轮次={} 模型={} 模型配置={} 状态={} 耗时={}ms",
        round_index + 1,
        ctx.model_name,
        ctx.selected_api.id,
        if round_output.is_ok() { "完成" } else { "失败" },
        round_started_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    ));
    // 模型健康度：一次 `request_round` 就是一次真实请求尝试（内部重试仍属同一次尝试）。
    // 入口计数与出口记结果必须同址配对，拆开就成「入口在这儿、出口在那儿」，漏记难查。
    // 统计是旁路：任何一步失败都不许影响请求结果。
    {
        let health_provider_key = usage_provider_key_from_api_config(ctx.api_config);
        match &round_output {
            Ok(_) => model_health_record_success(&health_provider_key, ctx.model_name),
            Err(err) => model_health_record_failure(&health_provider_key, ctx.model_name, err),
        }
        if let Some(app_state) = ctx.tool_abort_state {
            model_health_maybe_schedule_flush(app_state);
        }
    }
    let round_output = round_output?;
    Ok(RequestRoundOutcome::Completed(round_output))
}

// ==================== 降级：请求形态与非流式兜底 ====================

/// 本轮请求的消息形态。
///
/// 降级重试只换形态，其他一切（工具装配、轮次计数、累积量）都不动：
/// 同一个状态机实例、同一份累积结果，不允许因为降级分叉出第二套工具循环。
#[derive(Clone, Copy, PartialEq, Eq)]
enum RoundRequestShape {
    /// 原样发送。
    Original,
    /// 去掉图片（上游报不支持图片输入）。
    WithoutImages,
    /// 把 system 前导并入首条 user（上游报不允许 system message）。
    SystemMovedToUser,
}

/// 按形态构造本轮的 ChatRequest。
fn round_request_chat_request(
    state: &ToolLoopState,
    shape: RoundRequestShape,
    adapter_kind: genai::adapter::AdapterKind,
    log_tag: &str,
) -> genai::chat::ChatRequest {
    let mut messages = state.messages.clone();
    let mut system_prompt = state.system_prompt.clone();
    match shape {
        RoundRequestShape::Original => {}
        RoundRequestShape::WithoutImages => {
            for message in messages.iter_mut() {
                let parts = std::mem::take(&mut message.content).into_parts();
                if !parts.iter().any(is_image_content_part) {
                    message.content = genai::chat::MessageContent::from_parts(parts);
                    continue;
                }
                let kept = parts
                    .into_iter()
                    .filter(|part| !is_image_content_part(part))
                    .collect::<Vec<_>>();
                message.content = genai::chat::MessageContent::from_parts(kept);
            }
        }
        RoundRequestShape::SystemMovedToUser => {
            if let Some(system) = system_prompt
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                move_system_text_into_first_user(&mut messages, system);
                system_prompt = None;
            }
        }
    }
    let mut request = genai::chat::ChatRequest::from_messages(
        sanitize_genai_messages_before_request(messages, log_tag),
    );
    if let Some(system) = system_prompt
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        request = request.with_system(system.to_string());
    }
    if !state.tools_disabled_for_context_exhaustion && !state.genai_tools.is_empty() {
        request = request.with_tools(state.genai_tools.clone());
    }
    // 断点必须打在最终形态上：降级变换与 sanitize 之后再打，否则会被后面的
    // 消息重排冲掉。非 Anthropic 协议在这里直接返回，请求一字不改。
    apply_anthropic_cache_breakpoints(&mut request, adapter_kind);
    request
}

/// Anthropic 显式缓存断点的硬上限：一次请求最多 4 个，超了 API 直接 400。
const ANTHROPIC_MAX_CACHE_BREAKPOINTS: usize = 4;

/// 给 Anthropic 请求打显式缓存断点：tools 末尾 → system 末尾 → messages 末尾。
///
/// 为什么必须显式打：Anthropic 的 Messages API 不做隐式缓存，没有 `cache_control`
/// 就每轮按全价重算几十 K 的 system 与工具定义。请求级 `ChatOptions::with_cache_control`
/// 不能用——适配器只在「没有任何消息级/工具级断点」时才落一个点，且只落 system 末尾
/// （`adapter_shared.rs:414`），历史消息依然进不了缓存。
///
/// 顺序固定 tools → system → messages，按顺序扣预算：tools 独立布点，system 缺失
/// （`SystemMovedToUser` 降级）时不浪费预算，最后的 messages 断点覆盖对话增量。
///
/// 只认 `AdapterKind::Anthropic`，其余协议一个字节不动。
fn apply_anthropic_cache_breakpoints(
    request: &mut genai::chat::ChatRequest,
    adapter_kind: genai::adapter::AdapterKind,
) {
    if !matches!(adapter_kind, genai::adapter::AdapterKind::Anthropic) {
        return;
    }
    let mut used = anthropic_cache_breakpoint_count(request);
    if used >= ANTHROPIC_MAX_CACHE_BREAKPOINTS {
        runtime_log_warn(format!(
            "[聊天] 跳过 任务=Anthropic缓存断点 原因=调用方已用满上限 {} 个",
            ANTHROPIC_MAX_CACHE_BREAKPOINTS
        ));
        return;
    }

    // 1. tools 末尾：工具 schema 稳定且体积大，单独布一个点，system 缺失或降级时
    //    工具定义也不会掉出缓存。
    if used < ANTHROPIC_MAX_CACHE_BREAKPOINTS {
        if let Some(last_tool) = request.tools.as_mut().and_then(|tools| tools.last_mut()) {
            last_tool.cache_control = Some(genai::chat::CacheControl::Ephemeral);
            used += 1;
        }
    }

    // 2. system 末尾。Anthropic 的 system 断点只认消息级 `MessageOptions`：顶层
    //    `ChatRequest.system` 在适配器里固定不带 cache_control（`adapter_shared.rs:135`
    //    的 NOTE），所以把顶层 system 转成一条 System 角色消息再打点，由适配器收进
    //    `systems` 并序列化成带断点的 text block。
    if used < ANTHROPIC_MAX_CACHE_BREAKPOINTS {
        if let Some(system) = request
            .system
            .take()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            let mut message = genai::chat::ChatMessage::system(system);
            message.options = Some(
                genai::chat::MessageOptions::default()
                    .with_cache_control(genai::chat::CacheControl::Ephemeral),
            );
            request.messages.insert(0, message);
            used += 1;
        }
    }

    // 3. messages 末尾：打在最后一条会真的进 Anthropic `messages` 数组的消息上。
    //    System 角色会被适配器归到 systems，不算历史；空内容打点会生成空块，跳过。
    if used < ANTHROPIC_MAX_CACHE_BREAKPOINTS {
        let target = request.messages.iter_mut().rev().find(|message| {
            !matches!(message.role, genai::chat::ChatRole::System)
                && !message.content.parts().is_empty()
        });
        if let Some(message) = target {
            message.options = Some(
                genai::chat::MessageOptions::default()
                    .with_cache_control(genai::chat::CacheControl::Ephemeral),
            );
        }
    }
}

/// 数一遍请求里已经存在的断点，避免叠加超出上限。
fn anthropic_cache_breakpoint_count(request: &genai::chat::ChatRequest) -> usize {
    let tool_breakpoints = request
        .tools
        .as_ref()
        .map(|tools| {
            tools
                .iter()
                .filter(|tool| tool.cache_control.is_some())
                .count()
        })
        .unwrap_or(0);
    let message_breakpoints = request
        .messages
        .iter()
        .filter(|message| {
            message
                .options
                .as_ref()
                .is_some_and(|options| options.cache_control.is_some())
        })
        .count();
    tool_breakpoints + message_breakpoints
}

fn is_image_content_part(part: &genai::chat::ContentPart) -> bool {
    matches!(
        part,
        genai::chat::ContentPart::Binary(binary) if binary.content_type.starts_with("image/")
    )
}

fn round_messages_have_image(state: &ToolLoopState) -> bool {
    state
        .messages
        .iter()
        .any(|message| message.content.parts().iter().any(is_image_content_part))
}

/// 把 system 文本并到首条 user 的最前面。
///
/// responses 族里 system 走 `instructions`，部分中转/网关不接受；降级方案就是不再发
/// system，把它作为 user 文本的引导段落，语义不变。
fn move_system_text_into_first_user(
    messages: &mut [genai::chat::ChatMessage],
    system: &str,
) {
    let Some(message) = messages
        .iter_mut()
        .find(|message| matches!(message.role, genai::chat::ChatRole::User))
    else {
        return;
    };
    let mut parts = std::mem::take(&mut message.content).into_parts();
    parts.insert(
        0,
        genai::chat::ContentPart::Text(format!("{system}\n\n")),
    );
    message.content = genai::chat::MessageContent::from_parts(parts);
}

/// 非流式单轮请求：只替换「这一轮怎么拿到模型输出」，工具执行仍由状态 6 负责。
///
/// 用于两种情形：运行内已标记该地址不支持流式；或流式请求被上游按格式错误拒绝。
async fn request_round_non_stream(
    ctx: &ToolLoopRequestCtx<'_>,
    state: &ToolLoopState,
    round_index: usize,
    round_started_at: std::time::Instant,
    prefix_text_boundary: bool,
    shape: RoundRequestShape,
) -> Result<GenaiToolLoopRoundOutput, String> {
    // 并发闸门与流式同口径：一次模型调用（含退避等待）占用一个名额。
    let _provider_concurrency_guard = maybe_acquire_provider_concurrency_guard(
        ctx.tool_abort_state,
        ctx.api_config,
        ctx.model_name,
    )
    .await?;
    // 非流式一次请求就出整段结果，停下只需在发起前判一次。
    if let Some(app_state) = ctx.tool_abort_state {
        if round_stop_requested(app_state, &state.round_stop_ids) {
            runtime_log_info(format!(
                "[聊天] 非流式请求前本轮已被点名，不再发请求 会话={}",
                ctx.usage_conversation_id.unwrap_or("(none)")
            ));
            return Ok(GenaiToolLoopRoundOutput {
                turn_text: String::new(),
                turn_reasoning: String::new(),
                reasoning_delta_emitted: false,
                turn_tool_calls: Vec::new(),
                trusted_input_tokens: None,
                usage: None,
                assistant_provider_meta: None,
            });
        }
    }
    let output = async {
        // 每次请求重取 key：resolve 刷新 codex/grok 令牌，consume 推进 key 游标。
        let api_config = resolve_request_api_config(ctx.api_config).await?;
        let request_api_key = consume_api_key_for_request(&api_config);
        let service_target = build_provider_genai_service_target(
            &api_config,
            ctx.adapter_kind,
            ctx.model_name,
            request_api_key.clone(),
        );
        let (client, model_spec) = build_provider_genai_client_and_model_spec_from_target(
            &api_config,
            ctx.model_name,
            request_api_key,
            service_target,
        )?;
        let mut request = round_request_chat_request(state, shape, ctx.adapter_kind, "genai_tool_loop_non_stream");
        let redaction = mask_chat_request(
            &mut request, ctx.tool_abort_state, ctx.usage_conversation_id, ctx.remote_forward,
        )?;
        let options = ctx.non_stream_options(&api_config);
        let response = client
            .exec_chat(model_spec, request, Some(&options))
            .await
            .map_err(|err| format!("GenAI 非流式请求失败：{err}"))?;
        let turn_text = restore_chat_text(&redaction, join_model_text_blocks(response.content.texts()));
        let turn_reasoning = response.reasoning_content.unwrap_or_default();
        let turn_tool_calls = response
            .content
            .tool_calls()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let usage = genai_usage_to_log_value(&response.usage);
        if let Some(usage) = usage.as_ref() {
            let usage_provider_key = usage_provider_key_from_api_config(&api_config);
            add_provider_usage_delta_to_conversation(
                ctx.tool_abort_state,
                ctx.usage_conversation_id,
                Some(usage_provider_key.as_str()),
                Some(ctx.model_name),
                usage,
            );
        }
        let trusted_input_tokens = response
            .usage
            .prompt_tokens
            .and_then(|value| u64::try_from(value).ok())
            .filter(|value| *value > 0);
        let assistant_provider_meta =
            genai_response_id_provider_meta(response.response_id.as_deref());
        // 没有增量可推：整段文本一次交给前端，界面照样有产出，不会静默。
        let reasoning_delta_emitted = !turn_reasoning.trim().is_empty();
        if !turn_text.is_empty() {
            if prefix_text_boundary {
                send_text_delta_event(ctx.on_delta, "\n");
            }
            send_text_delta_event(ctx.on_delta, &turn_text);
        }
        if reasoning_delta_emitted {
            send_reasoning_delta_event(ctx.on_delta, &turn_reasoning);
        }
        Ok::<GenaiToolLoopRoundOutput, String>(GenaiToolLoopRoundOutput {
            turn_text,
            turn_reasoning,
            reasoning_delta_emitted,
            turn_tool_calls,
            trusted_input_tokens,
            usage,
            assistant_provider_meta,
        })
    }
    .await;
    runtime_log_info(format!(
        "[聊天] 阶段=tool_loop.round_model_request.finish 模式=non_stream 轮次={} 模型={} 模型配置={} 状态={} 耗时={}ms",
        round_index + 1,
        ctx.model_name,
        ctx.selected_api.id,
        if output.is_ok() { "完成" } else { "失败" },
        round_started_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    ));
    // 模型健康度：与流式路径同址配对，旁路统计失败不影响请求结果。
    {
        let health_provider_key = usage_provider_key_from_api_config(ctx.api_config);
        match &output {
            Ok(_) => model_health_record_success(&health_provider_key, ctx.model_name),
            Err(err) => model_health_record_failure(&health_provider_key, ctx.model_name, err),
        }
        if let Some(app_state) = ctx.tool_abort_state {
            model_health_maybe_schedule_flush(app_state);
        }
    }
    output
}

/// 跑一轮模型请求：流式优先，按上游错误在**同一个状态机实例内**降级重试。
///
/// 降级只换「怎么把请求发出去」，不换工具循环：工具执行仍回状态 6，轮次计数与累积量
/// 都留在调用方，所以这里不许出现第二套循环。
async fn request_round(
    ctx: &ToolLoopRequestCtx<'_>,
    state: &ToolLoopState,
    round_index: usize,
    round_started_at: std::time::Instant,
    prefix_text_boundary: bool,
) -> Result<RequestRoundOutcome, String> {
    let supports_non_stream =
        request_format_supports_non_stream_fallback(ctx.selected_api.request_format);
    // 运行内已标记该地址不支持流式：直接非流式，不再白跑一次注定失败的流式请求。
    if supports_non_stream
        && provider_streaming_disabled(
            ctx.tool_abort_state,
            ctx.selected_api.request_format,
            &ctx.api_config.base_url,
            ctx.model_name,
        )
    {
        runtime_log_info(format!(
            "[聊天] 地址={} 已在本次运行内禁用流式，本轮直接非流式请求 模型={}",
            ctx.api_config.base_url, ctx.model_name
        ));
        let output = request_round_non_stream(
            ctx,
            state,
            round_index,
            round_started_at,
            prefix_text_boundary,
            RoundRequestShape::Original,
        )
        .await?;
        return Ok(RequestRoundOutcome::Completed(output));
    }

    let first = request_round_stream(
        ctx,
        state,
        round_index,
        round_started_at,
        prefix_text_boundary,
        RoundRequestShape::Original,
    )
    .await;
    let err = match first {
        Ok(outcome) => {
            if supports_non_stream {
                // 流式成功说明该地址可用：清掉禁用标记，避免永久降级。
                if let Err(clear_err) = provider_clear_streaming_disabled(
                    ctx.tool_abort_state,
                    ctx.selected_api.request_format,
                    &ctx.api_config.base_url,
                    ctx.model_name,
                ) {
                    runtime_log_warn(format!(
                        "[聊天] 清理流式降级缓存失败 地址={} 模型={} 原因={}",
                        ctx.api_config.base_url, ctx.model_name, clear_err
                    ));
                }
            }
            return Ok(outcome);
        }
        Err(err) => err,
    };

    // 降级 1：上游不接受流式 payload → 标记本次运行内禁用流式，本轮改非流式重发。
    // 图片不支持是另一条降级（下面第 3 条），不能混进这里，否则去图路径永远走不到。
    if supports_non_stream
        && !is_image_unsupported_error(&err)
        && is_streaming_request_payload_format_error(&err)
    {
        if let Err(mark_err) = provider_mark_streaming_disabled(
            ctx.tool_abort_state,
            ctx.selected_api.request_format,
            &ctx.api_config.base_url,
            ctx.model_name,
        ) {
            runtime_log_warn(format!(
                "[聊天] 标记本次运行内非流式 base_url 失败 地址={} 原因={}",
                ctx.api_config.base_url, mark_err
            ));
        }
        runtime_log_warn(format!(
            "[聊天] 流式失败，已在本次运行内切换非流式重试 地址={} 模型={} 原因={}",
            ctx.api_config.base_url, ctx.model_name, err
        ));
        let output = request_round_non_stream(
            ctx,
            state,
            round_index,
            round_started_at,
            prefix_text_boundary,
            RoundRequestShape::Original,
        )
        .await?;
        return Ok(RequestRoundOutcome::Completed(output));
    }

    // 降级 2：responses 族不接受 system message → 记缓存 + 并入 user 后重试一次。
    if ctx.selected_api.request_format.is_openai_responses_family()
        && is_system_message_not_allowed_error(&err)
    {
        if let Err(mark_err) =
            provider_mark_system_message_user_fallback(ctx.tool_abort_state, &ctx.api_config.base_url)
        {
            runtime_log_warn(format!(
                "[聊天] 标记本次运行内 system->user 降级失败 地址={} 原因={}",
                ctx.api_config.base_url, mark_err
            ));
        }
        runtime_log_warn(format!(
            "[聊天] 检测到上游不支持 system message，已切换 system->user 降级重试 地址={} 模型={} 原因={}",
            ctx.api_config.base_url, ctx.model_name, err
        ));
        return request_round_stream(
            ctx,
            state,
            round_index,
            round_started_at,
            prefix_text_boundary,
            RoundRequestShape::SystemMovedToUser,
        )
        .await;
    }

    // 降级 3：上游不接受图片 → 去图重试一次。
    if round_messages_have_image(state) && is_image_unsupported_error(&err) {
        runtime_log_warn(format!(
            "[聊天] 模型不支持图片输入，回退到纯文本请求 地址={} 模型={} 原因={}",
            ctx.api_config.base_url, ctx.model_name, err
        ));
        return request_round_stream(
            ctx,
            state,
            round_index,
            round_started_at,
            prefix_text_boundary,
            RoundRequestShape::WithoutImages,
        )
        .await;
    }

    Err(err)
}

#[cfg(test)]
mod anthropic_cache_breakpoint_tests {
    use super::*;
    use genai::adapter::AdapterKind;
    use genai::chat::{ChatMessage, ChatRole, Tool};

    fn cache_control_of(message: &ChatMessage) -> Option<genai::chat::CacheControl> {
        message
            .options
            .as_ref()
            .and_then(|options| options.cache_control.clone())
    }

    fn tool_with_cache(name: &str, cached: bool) -> Tool {
        let mut tool = Tool::new(name);
        if cached {
            tool.cache_control = Some(genai::chat::CacheControl::Ephemeral);
        }
        tool
    }

    fn sample_messages() -> Vec<ChatMessage> {
        vec![
            ChatMessage::user("第一个问题"),
            ChatMessage::assistant("第一个回答"),
            ChatMessage::user("第二个问题"),
        ]
    }

    /// Anthropic 下三个断点按 tools → system → messages 落位，总数不超过上限。
    ///
    /// 断言停在 `ChatRequest` 结构层：真实请求体里那三个 `{"type":"ephemeral"}`
    /// 由适配器私有函数 `cache_control_to_json`（`adapter_shared.rs:859`）生成，
    /// PAI 侧调不到它，最终请求体只能靠抓包复核。
    #[test]
    fn anthropic_request_should_cache_tools_system_and_message_tail() {
        let mut request = genai::chat::ChatRequest::from_messages(sample_messages())
            .with_system("系统提示正文".to_string())
            .with_tools(vec![
                tool_with_cache("first_tool", false),
                tool_with_cache("last_tool", false),
            ]);

        apply_anthropic_cache_breakpoints(&mut request, AdapterKind::Anthropic);

        // tools 末尾：只有最后一个工具带断点，缓存整段工具前缀。
        let tools = request.tools.as_ref().expect("tools 仍在");
        assert_eq!(tools.len(), 2);
        assert!(
            tools[0].cache_control.is_none(),
            "断点只打在工具列表末尾，中间的工具不加"
        );
        assert_eq!(
            tools[1].cache_control,
            Some(genai::chat::CacheControl::Ephemeral)
        );

        // system 末尾：顶层 system 被搬成首条 System 消息，且带断点。
        assert!(
            request.system.is_none(),
            "顶层 system 若还留着，适配器会给它一个不带断点的块，等于少一个断点"
        );
        assert_eq!(request.messages[0].role, ChatRole::System);
        assert_eq!(
            request.messages[0].content.joined_texts().as_deref(),
            Some("系统提示正文")
        );
        assert_eq!(
            cache_control_of(&request.messages[0]),
            Some(genai::chat::CacheControl::Ephemeral)
        );

        // messages 末尾：打在最后一条真实历史消息上。
        let last = request.messages.last().expect("最后一条消息");
        assert_eq!(last.role, ChatRole::User);
        assert_eq!(
            cache_control_of(last),
            Some(genai::chat::CacheControl::Ephemeral)
        );

        // 总数 = 3，且不超过硬上限。
        let total = anthropic_cache_breakpoint_count(&request);
        assert_eq!(total, 3, "三个断点：tools / system / messages 各一个");
        assert!(
            total <= ANTHROPIC_MAX_CACHE_BREAKPOINTS,
            "超出上限会被 Anthropic 直接 400"
        );
    }

    /// 非 Anthropic 协议一个断点都不许有。
    #[test]
    fn non_anthropic_request_should_carry_no_cache_breakpoints() {
        for adapter_kind in [
            AdapterKind::OpenAI,
            AdapterKind::OpenAIResp,
            AdapterKind::Gemini,
            AdapterKind::Ollama,
        ] {
            let mut request = genai::chat::ChatRequest::from_messages(sample_messages())
                .with_system("系统提示正文".to_string())
                .with_tools(vec![tool_with_cache("only_tool", false)]);
            apply_anthropic_cache_breakpoints(&mut request, adapter_kind);

            assert_eq!(
                anthropic_cache_breakpoint_count(&request),
                0,
                "{adapter_kind:?} 下不能出现任何 cache_control"
            );
            assert!(
                request.system.is_some(),
                "{adapter_kind:?} 下顶层 system 必须原样保留"
            );
        }
    }

    /// `SystemMovedToUser` 降级后 system 为 `None`：预算只落 tools 与 messages。
    #[test]
    fn system_moved_to_user_should_only_cache_tools_and_messages() {
        let messages = vec![
            ChatMessage::user("系统提示正文\n\n第一个问题"),
            ChatMessage::assistant("第一个回答"),
            ChatMessage::user("第二个问题"),
        ];
        let mut request = genai::chat::ChatRequest::from_messages(messages)
            .with_tools(vec![tool_with_cache("only_tool", false)]);

        apply_anthropic_cache_breakpoints(&mut request, AdapterKind::Anthropic);

        assert!(request.system.is_none(), "降级形态本来就没有顶层 system");
        assert_eq!(
            request
                .messages
                .iter()
                .filter(|message| matches!(message.role, ChatRole::System))
                .count(),
            0,
            "不能凭空造出一条 System 消息"
        );
        assert_eq!(
            request
                .tools
                .as_ref()
                .and_then(|tools| tools.last())
                .and_then(|tool| tool.cache_control.clone()),
            Some(genai::chat::CacheControl::Ephemeral)
        );
        assert_eq!(
            cache_control_of(request.messages.last().expect("最后一条")),
            Some(genai::chat::CacheControl::Ephemeral)
        );
        assert_eq!(anthropic_cache_breakpoint_count(&request), 2);
    }

    /// 没有工具、没有历史消息时只打能得到的那几个点，不 panic、不造空块。
    #[test]
    fn empty_tools_or_messages_should_not_produce_breakpoints_or_empty_blocks() {
        // 只有 system：tools 与 messages 都缺席，只能打 system 一个点。
        let mut only_system = genai::chat::ChatRequest::from_messages(Vec::new())
            .with_system("系统提示正文".to_string());
        apply_anthropic_cache_breakpoints(&mut only_system, AdapterKind::Anthropic);
        assert_eq!(anthropic_cache_breakpoint_count(&only_system), 1);
        assert_eq!(
            only_system.messages.len(),
            1,
            "只多出 system 那一条，不补空消息"
        );
        assert!(only_system
            .messages
            .iter()
            .all(|message| !message.content.parts().is_empty()));

        // 只有工具：system 与 messages 缺席。
        let mut only_tools = genai::chat::ChatRequest::from_messages(Vec::new())
            .with_tools(vec![tool_with_cache("only_tool", false)]);
        apply_anthropic_cache_breakpoints(&mut only_tools, AdapterKind::Anthropic);
        assert_eq!(anthropic_cache_breakpoint_count(&only_tools), 1);
        assert!(only_tools.messages.is_empty(), "历史为空时不能凭空插消息");

        // 全空：什么都不打，也不 panic。
        let mut empty = genai::chat::ChatRequest::from_messages(Vec::new());
        apply_anthropic_cache_breakpoints(&mut empty, AdapterKind::Anthropic);
        assert_eq!(anthropic_cache_breakpoint_count(&empty), 0);
        assert!(empty.messages.is_empty());

        // 末尾是一条空内容的消息：跳过它，把点打在前一条有内容的消息上。
        let mut trailing_empty = genai::chat::ChatRequest::from_messages(vec![
            ChatMessage::user("有内容的问题"),
            ChatMessage::assistant(genai::chat::MessageContent::from_parts(Vec::new())),
        ]);
        apply_anthropic_cache_breakpoints(&mut trailing_empty, AdapterKind::Anthropic);
        assert_eq!(
            cache_control_of(&trailing_empty.messages[0]),
            Some(genai::chat::CacheControl::Ephemeral),
            "空内容消息不能承接断点，否则会生成空 text block"
        );
        assert!(
            cache_control_of(&trailing_empty.messages[1]).is_none(),
            "空内容消息本身不打点"
        );
    }

    /// 调用方已经用满上限时不再叠加，避免超过 4 个被 API 拒绝。
    #[test]
    fn existing_breakpoints_at_limit_should_not_be_exceeded() {
        let mut request = genai::chat::ChatRequest::from_messages(vec![
            ChatMessage::user("问题一").with_options(
                genai::chat::MessageOptions::default()
                    .with_cache_control(genai::chat::CacheControl::Ephemeral),
            ),
            ChatMessage::user("问题二").with_options(
                genai::chat::MessageOptions::default()
                    .with_cache_control(genai::chat::CacheControl::Ephemeral),
            ),
        ])
        .with_tools(vec![
            tool_with_cache("tool_a", true),
            tool_with_cache("tool_b", true),
        ]);

        apply_anthropic_cache_breakpoints(&mut request, AdapterKind::Anthropic);

        assert_eq!(
            anthropic_cache_breakpoint_count(&request),
            4,
            "已有 4 个断点时不得再加，超上限会被 API 400"
        );
        assert_eq!(request.messages.len(), 2, "也不许为了打点插新消息");
    }
}
