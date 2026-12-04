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
    chat_session_key: &'a str,
    on_delta: &'a tauri::ipc::Channel<AssistantDeltaEvent>,
    request_max_attempts: u32,
    client: &'a genai::Client,
    options: &'a genai::chat::ChatOptions,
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
                let mut stream = {
                    let request =
                        round_request_chat_request(state, shape, "genai_tool_loop_stream");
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
                        Ok(genai::chat::ChatStreamEvent::Chunk(text)) => {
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
                            if turn_text.is_empty() {
                                if let Some(captured_texts) = end
                                    .captured_content
                                    .as_ref()
                                    .map(|content| content.texts())
                                    .filter(|texts| !texts.is_empty())
                                {
                                    let joined = join_model_text_blocks(captured_texts);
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
                            // 零 delta 门禁上报：本闭包只在 turn 非空或推理已推时才真正
                            // 推过（推正文/思考时内部过滤空内容），派生值精确。
                            pushed_any =
                                tool_loop_round_pushed_any(&turn_text, reasoning_delta_emitted);
                            return Err(format!("GenAI 流式处理失败：{err}"));
                        }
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
    request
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
        let request = round_request_chat_request(state, shape, "genai_tool_loop_non_stream");
        let options = build_provider_genai_chat_options(
            &api_config,
            ctx.adapter_kind,
            true,
            true,
            ctx.usage_conversation_id,
            false,
        );
        let response = client
            .exec_chat(model_spec, request, Some(&options))
            .await
            .map_err(|err| format!("GenAI 非流式请求失败：{err}"))?;
        let turn_text = join_model_text_blocks(response.content.texts());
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
