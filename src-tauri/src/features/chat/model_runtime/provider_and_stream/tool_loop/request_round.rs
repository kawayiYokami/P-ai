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
async fn request_round(
    ctx: &ToolLoopRequestCtx<'_>,
    state: &ToolLoopState,
    round_index: usize,
    round_started_at: std::time::Instant,
    prefix_text_boundary: bool,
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
                    let mut request = genai::chat::ChatRequest::from_messages(
                        sanitize_genai_messages_before_request(
                            state.messages.clone(),
                            "genai_tool_loop_stream",
                        ),
                    );
                    if let Some(system) = state
                        .system_prompt
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        request = request.with_system(system.to_string());
                    }
                    if !state.tools_disabled_for_context_exhaustion && !state.genai_tools.is_empty()
                    {
                        request = request.with_tools(state.genai_tools.clone());
                    }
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

                // 结束信号：读到就按「流已结束」处理，已收到的增量就是本轮正文。
                let stop_check_conversation_id = ctx
                    .usage_conversation_id
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                while let Some(chunk) = stream.next().await {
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
                                send_text_delta_event(ctx.on_delta, "\n");
                                emit_text_boundary_before_next_chunk = false;
                            }
                            send_text_delta_event(ctx.on_delta, &text.content);
                            turn_text.push_str(&text.content);
                        }
                        Ok(genai::chat::ChatStreamEvent::ReasoningChunk(reasoning)) => {
                            if !reasoning.content.is_empty() {
                                turn_reasoning.push_str(&reasoning.content);
                                send_reasoning_delta_event(ctx.on_delta, &reasoning.content);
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
                                        send_text_delta_event(ctx.on_delta, "\n");
                                        emit_text_boundary_before_next_chunk = false;
                                    }
                                    send_text_delta_event(ctx.on_delta, &joined);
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
                                    send_reasoning_delta_event(ctx.on_delta, captured_reasoning);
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
                            // send 过（send_*_delta_event 内部过滤空内容），派生值精确。
                            pushed_any =
                                tool_loop_round_pushed_any(&turn_text, reasoning_delta_emitted);
                            return Err(format!("GenAI 流式处理失败：{err}"));
                        }
                    }
                }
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
    let round_output = round_output?;
    Ok(RequestRoundOutcome::Completed(round_output))
}
