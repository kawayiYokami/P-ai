// ==================== 工具执行段（两套循环共用） ====================
//
// 流式与非流式两套工具循环的「拿到本轮工具调用之后的执行段」逐行相同，
// 差异只有一句日志文案（这里由 streaming 参数区分）。共用一份实现，
// 避免两条路径各自漂移。
//
// 不要因为两条调用看起来像就再合并请求段：实测 diff 两段源码（流式
// tool_loop.rs:1072-1401 与非流式 :1881-2210，各 330 行）只有 1 处差异，
// 就是上面那句日志文案；请求段则真有差异（流式收 SSE chunk + 中途取消赛跑，
// 非流式整段一次等完、无等待点、不查停止判据），那部分必须保持两套。

/// 一次工具执行的结局：决定工具循环接下来怎么走。
pub(crate) enum ToolExecutionRoundOutcome {
    /// 工具跑完，可以继续下一轮请求。
    Continue,
    /// 本轮调度到此结束（用户打断 / 引导闭合 / 延迟结果 / 远程联系人收口）。
    Finished(ModelReply),
    /// 工具轮中途压缩命中：结束本次调度，由外层重开一次新的调度（不是状态边）。
    RestartAfterCompaction,
}

/// 执行本轮模型要求的一批工具调用，并给出这一轮的结局。
///
/// 判据、顺序、日志字段与原先写死在两套循环里的段落一致；参数名沿用原局部名，
/// 便于逐行对照。跨轮活着的东西（消息、工具历史、重复调用守卫、装配失效标记等）
/// 一律通过可变引用带进来，不在函数内保存。
#[allow(clippy::too_many_arguments)]
async fn run_tool_execution_round(
    tool_abort_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    selected_api: &ApiConfig,
    resolved_api: &ResolvedApiConfig,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    tool_assembly: &RuntimeToolAssembly,
    tool_repeat_guard: &mut ToolRepeatGuard,
    desktop_notice_sent: &mut bool,
    todo_reminder: &mut TodoReminderGuard,
    tool_assembly_stale: &mut bool,
    tools_disabled_for_context_exhaustion: &mut bool,
    messages: &mut Vec<genai::chat::ChatMessage>,
    tool_history_events: &mut Vec<Value>,
    pending_tool_group_result_persists: &mut Vec<
        tauri::async_runtime::JoinHandle<Result<(), String>>,
    >,
    turn_text: &str,
    turn_tool_calls: Vec<genai::chat::ToolCall>,
    turn_reasoning: &str,
    round_usage: Option<&Value>,
    reasoning_delta_emitted: bool,
    full_assistant_text: &mut String,
    full_activity_reasoning_text: &mut String,
    final_assistant_provider_meta_override: &mut Option<Value>,
    trusted_input_tokens: Option<u64>,
    streaming: bool,
) -> Result<ToolExecutionRoundOutcome, String> {
    let mut deferred_outcome = None::<DeferredToolLoopOutcome>;
    let mut stop_after_remote_im_done_in_turn = false;
    let mut guided_close_requested = false;
    let assistant_tool_group_history_event = assistant_tool_group_history_event_value(
        &turn_text,
        &turn_tool_calls,
        &turn_reasoning,
        round_usage,
    );
    let assistant_tool_group_stream_event =
        assistant_tool_group_stream_event_value(&turn_text, &turn_tool_calls);
    if !reasoning_delta_emitted && !turn_reasoning.trim().is_empty() {
        send_reasoning_delta_event(on_delta, turn_reasoning.trim());
    }
    send_assistant_tool_event(on_delta, &assistant_tool_group_stream_event);
    tool_history_events.push(assistant_tool_group_history_event.clone());

    let mut invalid_tool_calls = Vec::<genai::chat::ToolCall>::new();
    let prepared_turn_tool_calls = turn_tool_calls
        .into_iter()
        .filter_map(|tool_call| {
            // 非法/非 object 参数：拒绝执行，仅记录失败事实并转文本回放。
            if !tool_call_arguments_are_executable(&tool_call) {
                invalid_tool_calls.push(tool_call);
                None
            } else {
                Some(prepared_tool_call_from_genai(tool_call))
            }
        })
        .collect::<Vec<_>>();
    let mut round_completed_tool_result_events = Vec::<Value>::new();
    // 本轮被用户打断、还没返回结果的调用；已完成的结果仍然照常交付并落库。
    let mut round_aborted_call_ids = Vec::<String>::new();
    // 组内错误：先把已完成结果交付并落库，再把它原样上抛。
    let mut round_group_error = None::<String>;
    for batch in split_prepared_tool_calls_into_execution_batches(
        &tool_assembly.tools,
        &tool_assembly.tool_definitions,
        prepared_turn_tool_calls,
    ) {
        let mut executable_calls = Vec::<PreparedToolCall>::new();
        let mut extra_notes = std::collections::HashMap::<String, String>::new();
        let mut batch_repeat_signatures = std::collections::HashSet::new();
        for call in batch.calls {
            // 模型即将操作电脑：本轮调度内首次调用 operate 时发一次系统通知（由调度器控制，无全局状态）。
            if !*desktop_notice_sent && call.tool_name == "operate" {
                *desktop_notice_sent = true;
                if let Some(state) = tool_abort_state {
                    if let Ok(args) = serde_json::from_str::<Value>(&call.tool_args) {
                        if let Some(script) = args.get("script").and_then(Value::as_str) {
                            notify_desktop_operation_started(state, script, usage_conversation_id);
                        }
                    }
                }
            }
            let repeat_streak = register_tool_repeat_attempt_once_per_batch(
                tool_repeat_guard,
                &mut batch_repeat_signatures,
                &call.tool_name,
                &call.tool_args,
            );
            if repeat_streak > REPEATED_TOOL_CALL_BLOCK_THRESHOLD {
                let note = repeated_tool_call_note_message(
                    &call.tool_name,
                    &call.tool_args,
                    repeat_streak,
                );
                runtime_log_info(format!(
                    "[聊天] 工具循环检测到重复调用 工具={} 连续次数={} 阈值={} 参数={}",
                    call.tool_name, repeat_streak, REPEATED_TOOL_CALL_BLOCK_THRESHOLD, call.tool_args
                ));
                // 只提示、不拦截：这次调用照常执行，提示追加到真实产出的末尾。
                extra_notes.insert(call.tool_call_id.clone(), note);
            }
            // 任务清单提醒：本轮第 3 次工具调用、且本轮没调过 `update_todo`、
            // 且当前会话清单为空时，在这条回执末尾追一句。只追一次，不拦工具。
            if let Some(note) = observe_todo_reminder(
                todo_reminder,
                tool_abort_state,
                usage_conversation_id,
                &call.tool_name,
            ) {
                extra_notes.insert(call.tool_call_id.clone(), note);
            }
            executable_calls.push(call);
        }

        let executable_call_ids = executable_calls
            .iter()
            .map(|call| (call.tool_call_id.clone(), call.tool_name.clone()))
            .collect::<Vec<_>>();
        // 预写失败等于崩溃保护没生效：此时继续执行工具，工具副作用将无从追溯。
        // 直接中止本轮调度，把错误回报给前端，由用户决定是否重试。
        for (tool_call_id, tool_name) in &executable_call_ids {
            persist_pending_tool_group_result(
                tool_abort_state,
                auto_compaction_context,
                selected_api,
                chat_session_key,
                &assistant_tool_group_history_event,
                tool_call_id,
                tool_name,
            )?;
        }
        let executed_group = execute_prepared_tool_call_group(
            tool_abort_state,
            chat_session_key,
            usage_conversation_id,
            &tool_assembly.tools,
            on_delta,
            auto_compaction_context.and_then(|ctx| ctx.request_id.as_deref()),
            executable_calls,
        )
        .await;
        round_aborted_call_ids = executed_group.aborted_call_ids.clone();
        // 组内出现错误不等于整组作废：已完成的结果照常交付，错误等这批处理完再原样上抛。
        round_group_error = executed_group.error.clone();

        for executed_tool_call in executed_group.executed {
            let ExecutedToolCall {
                tool_call_id,
                tool_name,
                tool_args,
                mut tool_result,
            } = executed_tool_call;
            // 附加提示只追加、不拦截执行：这次照常跑，提示接在真实产出末尾。
            // 来源有两个——重复调用提示、任务清单提醒，都是「补一句话」，不改产出本身。
            if let Some(note) = extra_notes.remove(&tool_call_id) {
                if !tool_result.output.trim().is_empty() {
                    tool_result.output.push_str("\n\n");
                }
                tool_result.output.push_str(&note);
            }
            if !tool_result.is_error && tool_result_invalidates_tool_assembly(&tool_name) {
                // 工具名单或队伍名册变了：本轮装配作废，下一轮请求前重建。
                *tool_assembly_stale = true;
            }
            let projection = project_provider_tool_result(tool_abort_state, &tool_name, &tool_result);
            let mut tool_result_event = tool_result_history_event(
                &tool_call_id,
                projection.text.clone(),
                &projection.metadata,
            );
            if let (Some(state), Some(cid)) = (tool_abort_state, usage_conversation_id) {
                if runtime_tool_by_name(&tool_assembly.tools, &tool_name).is_some_and(|tool| tool.is_mcp_tool()) {
                    attach_mcp_result_images(&state.data_path, cid, &tool_result, &mut tool_result_event).await;
                }
            }
            send_assistant_tool_result_event(on_delta, &tool_result_event);
            insert_before_trailing_user_history_events(
                tool_history_events,
                tool_result_event.clone(),
            );
            // 判定前不写临时账本；仅内存累积本轮事件。
            round_completed_tool_result_events.push(tool_result_event);
            // 一次工具调用只留这一条 info：调了什么、成没成。参数与结果详情在 debug。
            runtime_log_info(format!(
                "执行工具 工具={} 结果={}",
                tool_name,
                if tool_result.is_error { "失败" } else { "成功" }
            ));

            if tool_loop_should_close_for_guided_queue(tool_abort_state, usage_conversation_id) {
                if streaming {
                    runtime_log_info(format!(
                        "[聊天] 工具轮次完成后闭合当前调度 工具={}",
                        tool_name
                    ));
                } else {
                    runtime_log_info(format!(
                        "[聊天] 工具轮次完成后闭合当前非流式调度 工具={}",
                        tool_name
                    ));
                }
                guided_close_requested = true;
            }

            if deferred_outcome.is_none() {
                deferred_outcome =
                    deferred_tool_loop_outcome_from_result(&tool_name, &tool_args, &tool_result);
            }
            if let Some(plan_state) =
                plan_tool_result_state(&tool_name, &tool_args, &tool_result)
            {
                if plan_state.action.eq_ignore_ascii_case("complete") {
                    *final_assistant_provider_meta_override = Some(serde_json::json!({
                        "messageKind": "plan_complete",
                        "message_meta": {
                            "kind": "plan_complete",
                        }
                    }));
                }
            }
            if should_stop_after_contact_tool(&tool_name, &tool_result) {
                stop_after_remote_im_done_in_turn = true;
            }

            let (tool_result_for_model, screenshot_forward) =
                enrich_screenshot_tool_result_with_cache(&tool_name, &tool_result, &projection.text);
            insert_before_trailing_user_messages(
                messages,
                genai::chat::ChatMessage::from(
                    genai::chat::ToolResponse::new(tool_call_id, tool_result_for_model),
                ),
            );
            if let Some(message) = runtime_tool_result_followup_message(
                &tool_name,
                &tool_result,
                screenshot_forward.is_none(),
            ) {
                messages.push(message);
            }
            if let Some((payload, artifact_id)) = screenshot_forward {
                let notice = screenshot_forward_notice(&payload, &tool_name);
                let cached = screenshot_artifact_cache_get(&artifact_id).unwrap_or(
                    ScreenshotArtifactEntry {
                        images: payload.images.clone(),
                        created_seq: 0,
                    },
                );
                let mut forwarded_parts =
                    vec![genai::chat::ContentPart::from_text(notice)];
                forwarded_parts.extend(cached.images.iter().map(|image| {
                    genai::chat::ContentPart::from_binary_base64(
                        image.mime.clone(),
                        image.base64.clone(),
                        None,
                    )
                }));
                messages.push(genai::chat::ChatMessage::user(
                    genai::chat::MessageContent::from_parts(forwarded_parts),
                ));
                tool_history_events.push(serde_json::json!({
                    "role": "user",
                    "content": "[desktop screenshot forwarded as user image]",
                    "screenshotArtifactId": artifact_id,
                    "screenshotArtifactMaxRetained": SCREENSHOT_ARTIFACT_MAX_ITEMS,
                    "screenshotImageCount": cached.images.len()
                }));
                // 判定前不写临时账本。
            }
        }
        if !round_aborted_call_ids.is_empty() || round_group_error.is_some() {
            // 用户已经打断、或组内调用没有结果返回：这批里剩下的调用不再补执行，
            // 后续批次也不再开跑，已完成结果交给收尾统一落库。
            break;
        }
    }

    // 非法参数调用本轮不执行：成对转文本回放给模型，并记录失败事实（不静默 {}、不伪造结果）。
    for tool_call in invalid_tool_calls {
        let failure_text = invalid_tool_result_text(&tool_call);
        insert_before_trailing_user_messages(
            messages,
            genai::chat::ChatMessage::user(failure_text.clone()),
        );
        let failure_event = tool_result_history_event(
            &tool_call.call_id,
            failure_text,
            &ProviderToolMetadata::default(),
        );
        send_assistant_tool_result_event(on_delta, &failure_event);
        insert_before_trailing_user_history_events(
            tool_history_events,
            failure_event.clone(),
        );
        // 与合法结果一致：纳入本轮持久化与压缩闸门统计，保证存储与展示一致。
        round_completed_tool_result_events.push(failure_event);
    }

    // 打断或组内错误：已完成的调用结果照常落库，只给没返回的调用补结束事实，然后中止本轮调度。
    if !round_aborted_call_ids.is_empty() || round_group_error.is_some() {
        persist_completed_tool_result_events(
            tool_abort_state,
            auto_compaction_context,
            selected_api,
            trusted_input_tokens,
            chat_session_key,
            &assistant_tool_group_history_event,
            &round_completed_tool_result_events,
        )?;
        for tool_call_id in &round_aborted_call_ids {
            persist_user_aborted_tool_group_result(
                tool_abort_state,
                auto_compaction_context,
                selected_api,
                chat_session_key,
                &assistant_tool_group_history_event,
                tool_call_id,
            )
            .map_err(|err| {
                format!(
                    "写入用户打断的工具结果失败，已终止本轮调度，tool_call_id={tool_call_id}，error={err}"
                )
            })?;
        }
        // 后面还没轮到的批次一条结果都没有，补一条未执行状态：
        // 组事件已经把它们的 call id 写进历史，不补就是没有 result 的孤儿调用。
        persist_unexecuted_tool_group_results(
            tool_abort_state,
            auto_compaction_context,
            selected_api,
            trusted_input_tokens,
            chat_session_key,
            &assistant_tool_group_history_event,
            &round_completed_tool_result_events,
            &round_aborted_call_ids,
        )?;
        // 组内错误原样上抛：它可能不是中止，改写成中止串会让用户以为是自己按了停止。
        if let Some(group_error) = round_group_error {
            return Err(group_error);
        }
        runtime_log_info(format!(
            "[聊天][停止观测] 打断结果落盘完成 trace_ms={} 补未执行={}",
            stop_trace_ms(),
            round_aborted_call_ids.len()
        ));
        // 用户打断：这一轮到此结束，不是失败。把已经收到的正文交出去，正常返回，
        // 接着走现成的完结路线——落盘、广播完成、置空闲、释放占位、续跑，一样不少。
        // 没收到任何正文时不写消息，这与「模型什么都没说」同一种收尾。
        if !turn_text.is_empty() {
            if !full_assistant_text.trim().is_empty() {
                full_assistant_text.push_str("\n\n");
            }
            full_assistant_text.push_str(turn_text);
        }
        runtime_log_info(format!(
            "[聊天] 工具执行被用户打断，按正常结束返回 未返回调用数={} 正文长度={}",
            round_aborted_call_ids.len(),
            full_assistant_text.chars().count()
        ));
        return Ok(ToolExecutionRoundOutcome::Finished(ModelReply {
            assistant_text: std::mem::take(full_assistant_text),
            final_response_text: turn_text.to_string(),
            activity_reasoning_text: std::mem::take(full_activity_reasoning_text),
            assistant_provider_meta: final_assistant_provider_meta_override.clone(),
            tool_history_events: std::mem::take(tool_history_events),
            suppress_assistant_message: false,
            trusted_input_tokens,
            // 本轮用量已随上面的工具事件落盘（u），正文再写会与本组尾巴的求和重复。
            usage: None,
        }));
    }

    // 工具整轮执行完毕瞬间判定：判定前未写正式历史/临时账本。
    let round_history_start = tool_history_events
        .iter()
        .rposition(|event| {
            event
                .get("tool_calls")
                .and_then(Value::as_array)
                .is_some_and(|calls| !calls.is_empty())
        })
        .unwrap_or(0);
    let round_history_events = tool_history_events[round_history_start..].to_vec();
    match apply_compaction_preserved_gate_after_tool_round(
        tool_abort_state,
        auto_compaction_context,
        selected_api,
        resolved_api,
        on_delta,
        chat_session_key,
        pending_tool_group_result_persists,
        trusted_input_tokens,
        turn_text,
        turn_reasoning,
        &assistant_tool_group_history_event,
        &round_history_events,
        &round_completed_tool_result_events,
    )
    .await?
    {
        ToolRoundCompactionGate::RestartAfterCompaction => {
            // 压缩不是状态边：结束本次调度，由外层从状态 3 重开一次新调度。
            return Ok(ToolExecutionRoundOutcome::RestartAfterCompaction);
        }
        ToolRoundCompactionGate::ContextExhausted => {
            *tools_disabled_for_context_exhaustion = true;
            insert_before_trailing_user_messages(
                messages,
                genai::chat::ChatMessage::user(CONTEXT_EXHAUSTED_CLOSE_PROMPT),
            );
        }
        ToolRoundCompactionGate::Continue => {}
    }
    // 直写或上下文耗尽收口后同步临时账本。控制提示只在本次请求里，不进账本。
    sync_completed_tool_history_cache(
        tool_abort_state,
        chat_session_key,
        tool_history_events,
    );

    if guided_close_requested {
        if let (Some(state), Some(cid)) = (tool_abort_state, usage_conversation_id) {
            if let Err(err) = update_conversation_todos_and_emit(state, cid, Vec::new())
            {
                runtime_log_warn(format!(
                    "[工具循环] 引导打断清空 todo 失败 会话={} 错误={}",
                    cid, err
                ));
            }
        }
        return Ok(ToolExecutionRoundOutcome::Finished(
            tool_loop_guided_close_reply(
                std::mem::take(full_activity_reasoning_text),
                std::mem::take(tool_history_events),
                trusted_input_tokens,
            ),
        ));
    }

    if let Some(outcome) = deferred_outcome {
        return Ok(ToolExecutionRoundOutcome::Finished(
            finalize_deferred_tool_loop_outcome(
                outcome,
                std::mem::take(full_activity_reasoning_text),
                std::mem::take(tool_history_events),
                trusted_input_tokens,
            ),
        ));
    }

    if stop_after_remote_im_done_in_turn {
        return Ok(ToolExecutionRoundOutcome::Finished(
            finalize_remote_im_stop_model_reply(
                full_assistant_text,
                std::mem::take(full_activity_reasoning_text),
                final_assistant_provider_meta_override.clone(),
                std::mem::take(tool_history_events),
                trusted_input_tokens,
            ),
        ));
    }

    Ok(ToolExecutionRoundOutcome::Continue)
}

// ==================== 任务清单提醒 ====================

/// 第几次工具调用起提醒建清单。3 次是经验值：一上手就催，会把「先查一眼再判断」
/// 也变成建清单的负担；再晚，模型已经跑出去很远，清单也说不清要做什么。
const TODO_REMINDER_TOOL_CALL_THRESHOLD: u32 = 3;

/// 提醒文案：一句话、祈使，直接说要做什么。回执里多写几句就没人读了。
/// 工具名沿用 `TODO_TOOL_NAME`（`features/system/tools/todo_mcp.rs`），不另立同名常量。
fn todo_reminder_note() -> String {
    format!(
        "你已连续调用 {TODO_REMINDER_TOOL_CALL_THRESHOLD} 次工具却没有建任务清单，先用 `{TODO_TOOL_NAME}` 把要做的事列出来。"
    )
}

/// 第 N 次工具调用时判断要不要在这条回执末尾追建清单提醒。
///
/// 三个条件同时成立才提醒：计数到达阈值、本轮没调过 `update_todo`、当前会话清单为空。
/// 命中即置位，本轮不再追——第 4、5 次重复同一句话只会把模型带偏。
///
/// 会话元数据读不到时按「不提醒」处理：宁可少催一次，也不基于猜测去催模型。
fn observe_todo_reminder(
    guard: &mut TodoReminderGuard,
    tool_abort_state: Option<&AppState>,
    usage_conversation_id: Option<&str>,
    tool_name: &str,
) -> Option<String> {
    if tool_name == TODO_TOOL_NAME {
        // 它自己那次不计数：调过它恰恰是「正在维护清单」的证据。
        guard.update_todo_called = true;
        return None;
    }
    guard.counted_tool_calls += 1;
    if guard.reminded_once
        || guard.update_todo_called
        || guard.counted_tool_calls < TODO_REMINDER_TOOL_CALL_THRESHOLD
    {
        return None;
    }
    guard.reminded_once = true;
    let (Some(state), Some(conversation_id)) = (tool_abort_state, usage_conversation_id) else {
        return None;
    };
    let todos_empty = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .map(|meta| meta.current_todos.is_empty())
        .unwrap_or(false);
    if !todos_empty {
        return None;
    }
    Some(todo_reminder_note())
}
