fn goal_continue_turn_for_conversation(
    conversation: &Conversation,
    goal_id: &str,
) -> usize {
    conversation
        .messages
        .iter()
        .filter(|message| {
            message
                .provider_meta
                .as_ref()
                .and_then(|meta| meta.get("messageKind"))
                .and_then(Value::as_str)
                .map(str::trim)
                == Some("goal_continue")
                && message
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("goalId"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    == Some(goal_id)
        })
        .count()
        + 1
}

fn build_goal_continue_message(
    goal: &ConversationGoalState,
    goal_turn: usize,
    now: String,
) -> ChatMessage {
    let hidden_prompt_text = render_goal_continue_hidden_prompt(goal, &now);
    ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now,
        speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
        parts: vec![MessagePart::Text {
            text: GOAL_CONTINUE_DISPLAY_TEXT.to_string(),
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(serde_json::json!({
            "messageKind": "goal_continue",
            "goalId": goal.goal_id,
            "goalTurn": goal_turn,
            "objective": goal.objective,
            "status": goal.status,
            "startedAt": goal.started_at,
            "hiddenPromptText": hidden_prompt_text,
        })),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    }
}

fn maybe_enqueue_goal_continue_after_idle(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() || !conversation_is_idle_for_goal_fallback(state, conversation_id)? {
        return Ok(false);
    }
    if goal_continue_is_suppressed(state, conversation_id)? {
        return Ok(false);
    }
    let conversation_meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(conversation_meta)
            if conversation_meta.status.trim() != "archived"
                && conversation_meta
                    .archived_at
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none() => conversation_meta,
        _ => return Ok(false),
    };
    let Some(goal) = conversation_meta
        .active_goal
        .as_ref()
        .filter(|goal| conversation_goal_is_active(goal))
        .cloned()
    else {
        return Ok(false);
    };
    let conversation = conversation_service_v2().get_conversation_prompt_context(state, conversation_id)?;
    if matches!(
        runtime_tool_origin_scope_from_conversation(state, &conversation),
        RuntimeToolOriginScope::RemoteGroup | RuntimeToolOriginScope::RemoteUnknown
    ) {
        runtime_log_info(format!(
            "[聊天] 跳过 任务=goal_continue 原因=远程群聊的应答委托禁止 Goal"
        ));
        return Ok(false);
    }
    let goal_turn = goal_continue_turn_for_conversation(&conversation, &goal.goal_id);
    let now = now_iso();
    let event_id = format!("goal-continue-{}", Uuid::new_v4());
    let request_id = format!("goal-continue-request-{}", Uuid::new_v4());
    let message = build_goal_continue_message(&goal, goal_turn, now.clone());
    let mut runtime_context = runtime_context_new("goal_continue", "active_goal");
    runtime_context.request_id = Some(request_id);
    runtime_context.dispatch_id = Some(format!("goal-continue-dispatch-{}", Uuid::new_v4()));
    runtime_context.origin_conversation_id = Some(conversation_id.to_string());
    runtime_context.target_conversation_id = Some(conversation_id.to_string());
    runtime_context.root_conversation_id = conversation
        .root_conversation_id
        .clone()
        .or_else(|| Some(conversation_id.to_string()));
    runtime_context.executor_agent_id = Some(conversation.agent_id.clone());
    let event = ChatPendingEvent {
        id: event_id,
        conversation_id: conversation_id.to_string(),
        created_at: now,
        created_at_ms: now_unix_ms(),
        source: ChatEventSource::System,
        queue_mode: ChatQueueMode::Normal,
        held: false,
        messages: vec![message],
        activate_assistant: true,
        assistant_message_id: None,
        session_info: ChatSessionInfo {
            agent_id: conversation.agent_id,
        },
        runtime_context: Some(runtime_context),
        sender_info: None,
    };
    let ingress = ingress_chat_event(state, event)?;
    runtime_log_info(format!(
        "[聊天] 开始 任务=goal_continue 目标轮次={}",
        goal_turn
    ));
    trigger_chat_event_after_ingress_with_delay(state, ingress, std::time::Duration::from_secs(1));
    Ok(true)
}

fn trigger_wheelchair_after_idle(
    state: &AppState,
    conversation_id: &str,
    result_is_ok: bool,
    fallback_agent_id: Option<String>,
) {
    if !result_is_ok {
        return;
    }
    let trimmed_id = conversation_id.trim();
    if trimmed_id.is_empty() {
        return;
    }
    let meta = conversation_service_v2()
        .get_conversation_meta(state, trimmed_id)
        .ok();
    if let Some(meta) = meta.as_ref() {
        if meta.is_delegate {
            return;
        }
        if meta.conversation_kind.trim() == CONVERSATION_KIND_DELEGATE {
            return;
        }
    }
    // 人格优先取会话元数据里的正式助理，事件里带的可能只是本轮临时执行者（远程联系人秘书会替换）。
    let fallback_trimmed = fallback_agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let meta_agent_id = meta
        .as_ref()
        .map(|item| item.agent_id.trim().to_string())
        .filter(|value| !value.is_empty());
    let Some(agent_id) = meta_agent_id.or(fallback_trimmed) else {
        return;
    };
    // 真正建委托前复查一次该会话有没有进行中的调度：只要有新一轮已经接上，
    // 本轮看到的对话就还不是最终态，等那一轮跑完再审。这比查残留队列更准。
    match conversation_is_idle_for_goal_fallback(state, trimmed_id) {
        Ok(true) => {}
        Ok(false) => {
            runtime_log_info(format!(
                "[聊天] 跳过 任务=发起委托 原因=该会话有进行中的调度"
            ));
            return;
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 跳过 任务=发起委托 原因=调度状态读取失败 错误={}",
                err
            ));
            return;
        }
    }
    if let Err(err) = start_wheelchair_delegate_after_reply(state, trimmed_id, &agent_id) {
        runtime_log_warn(format!(
            "[聊天] 委托发起失败 原因={}",
            err
        ));
    }
}

/// 会话真的停下来了：没有在跑的轮次（含正在进行的上下文整理）、没有待处理队列、
/// 没有待消费引导。
///
/// 三条必须同时成立。这是全仓唯一的「停下」判定点——任何需要知道「它是不是已经不干活了」
/// 的新逻辑都从这里读，不要在别处各判一次，否则同一件事会被重复触发。
fn conversation_is_stopped(state: &AppState, conversation_id: &str) -> bool {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return false;
    }
    match lock_conversation_runtime_slots(state) {
        Ok(slots) => {
            if let Some(slot) = slots.get(conversation_id) {
                // 非 Idle 包含 AssistantStreaming 与 OrganizingContext（正在整理上下文）。
                if slot.state != MainSessionState::Idle {
                    return false;
                }
                if slot.pending_queue.iter().any(queue_event_is_pending_work) {
                    return false;
                }
            }
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 跳过 任务=判定会话是否停下 原因=运行态读取失败 错误={err}"
            ));
            return false;
        }
    }
    if conversation_has_guided_queue_events(state, conversation_id).unwrap_or(true) {
        return false;
    }
    if conversation_has_pending_queue_events(state, conversation_id).unwrap_or(true) {
        return false;
    }
    true
}

/// 一轮调度收口并停下之后的统一出口。
///
/// 队伍兜底汇报也挂在这里：只有真的停下才检查「这次队长指示有没有得到回应」，
/// 中间还有队列或引导时不算停，等下一轮跑完再看。
fn handle_conversation_stopped(
    state: &AppState,
    conversation_id: &str,
    round_completed: bool,
    round_ok: bool,
    agent_id: Option<String>,
) {
    if conversation_is_stopped(state, conversation_id) {
        team_forward_member_stop_report(state, conversation_id, round_ok);
        // 调度停下进入空闲后兜底清空残留的内存态 todo，防止末轮未调 wrap_up/complete 时界面一直转圈。
        if let Err(err) = update_conversation_todos_and_emit(state, conversation_id, Vec::new()) {
            runtime_log_warn(format!(
                "[聊天] 调度停下后清空 todo 失败 会话={} 错误={}",
                conversation_id, err
            ));
        }
    }
    trigger_wheelchair_after_idle(state, conversation_id, round_completed, agent_id);
    trigger_chat_queue_processing(state);
}

fn report_dispatch_batch_failure(state: &AppState, round: &mut DispatchRound, error: &str) {
    if let Err(complete_err) =
        complete_pending_chat_events_with_error(state, &round.event_ids, error)
    {
        runtime_log_error(format!(
            "[聊天] 调度失败回传待处理事件失败 会话={} 原因={}",
            round.conversation_id, complete_err
        ));
    }
    if round.failure_reported {
        return;
    }
    let request_id = round.round_request_id.trim();
    let identity = (!request_id.is_empty()).then_some(request_id);
    emit_round_failed_event(
        state,
        &round.conversation_id,
        error,
        identity,
        identity,
    );
    // 本批失败已经上报：外层批次入口或同轮后续批次结束时不得再发一次 round_failed；
    // 若状态 7 换批继续跑，调用方会在换批时把该标记清回 false。
    round.failure_reported = true;
}

async fn process_claimed_conversation_batch(
    state: &AppState,
    conversation_id: &str,
    events: Vec<ChatPendingEvent>,
) -> Result<(), String> {
    let mut round = DispatchRound::new(state, conversation_id, events);
    let run_result = run_dispatch_fsm(&mut round, None).await;
    let outcome = match run_result {
        Ok(()) => round.batch_outcome.clone(),
        Err(err) => Err(err),
    };
    if let Err(error) = &outcome {
        report_dispatch_batch_failure(state, &mut round, error);
    }
    outcome.map(|_| ())
}

/// 状态 7：续调度检查。
///
/// 收尾顺序与原 `process_claimed_conversation_batch` 一致：清残留提交期取消 → 释放占位 →
/// 队列快照 → 触发引导队列。然后看本会话还有没有活：
/// 有 → 回状态 1 再跑一批（真实转移，不再靠外面重新 spawn）；没有 → 结束调度。
///
/// 本轮失败（`batch_outcome = Err`）时先回传本批错误，再把本会话尚未认领的
/// `source = User` 事件自动挂起；不会冻结系统等其它来源：系统引导/提醒和其它
/// 未挂起事件仍走下面的引导优先与普通队列认领。队列只剩挂起用户消息时按
/// 「会话已停下」收口，进入失败态清理（队伍待汇报、残留 todo 等）。
fn dispatch_hook_chat_check_continuation<'a>(
    round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let state_owned = round.state.clone();
        let state = &state_owned;
        let conversation_id = round.conversation_id.clone();
        let conversation_id = conversation_id.as_str();
        let round_completed = matches!(&round.batch_outcome, Ok(true));
        let result_ok = round.batch_outcome.is_ok();
        let batch_agent_id = round.batch_agent_id.clone();

        // 该会话这一批已经收尾：还挂着的提交期取消说明它想打断的那次提交没有真正落地。
        // 清掉，避免它在随后同请求号复用时把无关的调度打断。
        match clear_conversation_cancel_requests(state, conversation_id) {
            Ok(cleared) if cleared > 0 => runtime_log_info(format!(
                "[聊天] 清理残留提交期取消 任务=clear_conversation_cancel_requests 数量={}",
                cleared
            )),
            Ok(_) => {}
            Err(err) => runtime_log_warn(format!(
                "[聊天] 清理残留提交期取消失败 原因={}",
                err
            )),
        }
        if let Err(release_err) = release_conversation_processing_claim(state, conversation_id) {
            runtime_log_error(format!(
                "[聊天] 释放会话处理声明失败 原因={}",
                release_err
            ));
        }
        emit_chat_queue_snapshot(state);
        if let Err(failure) = round.batch_outcome.clone() {
            // 先上报失败批次本身，避免随后换批续跑把这一批的 batch_outcome 覆盖掉。
            report_dispatch_batch_failure(state, round, &failure);
            if !round.round_chat_key.is_empty() {
                unregister_inflight_chat_round(state, &round.round_chat_key, &round.round_stop_ids);
            }
            if let Err(hold_err) =
                hold_pending_user_queue_events_after_failure(state, conversation_id)
            {
                runtime_log_warn(format!(
                    "[聊天] 失败 任务=调度失败挂起用户队列 会话={} 原因={}",
                    conversation_id, hold_err
                ));
            }
        }
        trigger_pending_guided_queue_processing(state);

        // 引导优先：取到引导就回状态 1。认领已把本会话记回占位，随后唤醒一次调度器，
        // 让其它会话也能被认领——本会话在占位里，这次唤醒不会重复取走它。
        let guided_events = claim_guided_queue_events_for_conversation(state, conversation_id)?;
        if !guided_events.is_empty() {
            round.replace_events(guided_events);
            round.batch_outcome = Ok(false);
            round.failure_reported = false;
            trigger_chat_queue_processing(state);
            return Ok(HookOutcome::Next(DispatchState::RefineActivationWords));
        }
        // 普通队列：再认领一个事件，同样回状态 1。
        if conversation_has_pending_queue_events(state, conversation_id).unwrap_or(false) {
            if let Some(next_events) = claim_next_event_for_conversation(state, conversation_id)? {
                round.replace_events(next_events);
                round.batch_outcome = Ok(false);
                round.failure_reported = false;
                trigger_chat_queue_processing(state);
                return Ok(HookOutcome::Next(DispatchState::RefineActivationWords));
            }
        }
        if result_ok
            && maybe_enqueue_goal_continue_after_idle(state, conversation_id).unwrap_or(false)
        {
            if let Some(next_events) = claim_next_event_for_conversation(state, conversation_id)? {
                round.replace_events(next_events);
                round.batch_outcome = Ok(false);
                round.failure_reported = false;
                trigger_chat_queue_processing(state);
                return Ok(HookOutcome::Next(DispatchState::RefineActivationWords));
            }
        }
        // 本会话还有活但这次没取到（并发满、占位、引导未就绪）：保留对外唤醒，不报停止——
        // 原来这种情况走的是 trigger，不是 stopped。
        let still_has_work = conversation_has_guided_queue_events(state, conversation_id)
            .unwrap_or(false)
            || conversation_has_pending_queue_events(state, conversation_id).unwrap_or(false);
        if still_has_work {
            trigger_chat_queue_processing(state);
            return Ok(HookOutcome::End);
        }
        handle_conversation_stopped(
            state,
            conversation_id,
            round_completed,
            result_ok,
            batch_agent_id,
        );
        Ok(HookOutcome::End)
    })
}

fn resolve_activation_reason(runtime_context: &RuntimeContext) -> String {
    let dispatch_reason = runtime_context
        .dispatch_reason
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    match dispatch_reason {
        "user_send" => "user_send",
        "task_due" => "task_due",
        "remote_im_followup" => "remote_im_followup",
        "active_goal" => "active_goal",
        "context_compaction_followup" => "context_compaction_followup",
        "after_auto_compaction" | "after_tool_continue_compaction" => {
            "context_compaction_followup"
        }
        "guided_queue" => "guided_queue",
        "delegate_continue" => "delegate_continue",
        _ => "queue_dispatch",
    }
    .to_string()
}

async fn process_guided_queue_after_round(
    state: &AppState,
    conversation_id: &str,
    guided_events: Vec<ChatPendingEvent>,
) -> Result<bool, String> {
    if guided_events.is_empty() {
        return Ok(false);
    }
    let guided_event_count = guided_events.len();
    let started_at = std::time::Instant::now();
    runtime_log_info(format!(
        "[聊天] 开始 任务=process_guided_queue_after_round 事件数={}",
        guided_event_count
    ));
    let round_completed = process_conversation_batch(state, conversation_id, guided_events).await?;
    runtime_log_info(format!(
        "[聊天] 完成 任务=process_guided_queue_after_round 事件数={} 耗时={}",
        guided_event_count,
        started_at.elapsed().as_millis()
    ));
    Ok(round_completed)
}

/// 空闲会话消费引导/提醒队列。
///
/// 本批失败时先把当前会话尚未认领的用户消息自动挂起，但继续唤醒其它来源的引导/提醒
/// 并走后续收口；错误仍由返回值带回调用方，不由这里吞掉。
async fn process_guided_queue_when_idle(
    state: &AppState,
    conversation_id: &str,
) -> Result<(), String> {
    let guided_events = claim_guided_queue_events_for_conversation(state, conversation_id)?;
    if guided_events.is_empty() {
        return Ok(());
    }
    emit_chat_queue_snapshot(state);

    let guided_agent_id = guided_events
        .first()
        .map(|event| event.session_info.agent_id.clone());
    let guided_round_outcome =
        process_guided_queue_after_round(state, conversation_id, guided_events).await;
    let guided_round_completed = matches!(&guided_round_outcome, Ok(true));
    let guided_result_ok = guided_round_outcome.is_ok();
    if let Err(release_err) = release_conversation_processing_claim(state, conversation_id) {
        runtime_log_warn(format!(
            "[聊天] 失败 任务=release_guided_claim 原因={}",
            release_err
        ));
    }
    if let Err(state_err) =
        set_conversation_runtime_state_and_emit(state, conversation_id, MainSessionState::Idle)
    {
        runtime_log_warn(format!(
            "[聊天] 失败 任务=restore_guided_runtime_state 原因={}",
            state_err
        ));
    }
    emit_chat_queue_snapshot(state);
    if !guided_result_ok {
        if let Err(hold_err) =
            hold_pending_user_queue_events_after_failure(state, conversation_id)
        {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=调度失败挂起用户队列 会话={} 原因={}",
                conversation_id, hold_err
            ));
        }
    }
    trigger_pending_guided_queue_processing(state);
    if conversation_has_guided_queue_events(state, conversation_id).unwrap_or(false)
        || conversation_has_reminder_queue_events(state, conversation_id).unwrap_or(false)
    {
        trigger_guided_queue_processing(state, conversation_id);
    } else if conversation_has_pending_queue_events(state, conversation_id).unwrap_or(false) {
        trigger_chat_queue_processing(state);
    } else if guided_result_ok
        && maybe_enqueue_goal_continue_after_idle(state, conversation_id).unwrap_or(false)
    {
        trigger_chat_queue_processing(state);
    } else {
        handle_conversation_stopped(
            state,
            conversation_id,
            guided_round_completed,
            guided_result_ok,
            guided_agent_id.clone(),
        );
    }
    guided_round_outcome.map(|_| ())
}

pub(crate) fn trigger_guided_queue_processing(state: &AppState, conversation_id: &str) {
    let state_clone = state.clone();
    let conversation_id = conversation_id.to_string();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = process_guided_queue_when_idle(&state_clone, &conversation_id).await {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=trigger_guided_queue_processing 原因={}",
                err
            ));
        }
    });
}

fn trigger_pending_guided_queue_processing(state: &AppState) {
    let conversation_ids = lock_conversation_runtime_slots(state)
        .map(|slots| {
            slots
                .iter()
                .filter(|(_, slot)| {
                    slot.pending_queue.iter().any(|event| {
                        !event.held
                            && (event.queue_mode == ChatQueueMode::Guided
                                || event.queue_mode == ChatQueueMode::Reminder)
                    })
                })
                .map(|(conversation_id, _)| conversation_id.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for conversation_id in conversation_ids {
        trigger_guided_queue_processing(state, &conversation_id);
    }
}
