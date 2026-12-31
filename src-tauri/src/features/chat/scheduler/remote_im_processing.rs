fn remote_im_activation_source_key(source: &RemoteImActivationSource) -> String {
    format!(
        "{}::{}::{}",
        source.channel_id.trim(),
        source.remote_contact_type.trim(),
        source.remote_contact_id.trim()
    )
}

fn remote_im_activation_source_from_sender(
    sender: &RemoteImMessageSource,
) -> RemoteImActivationSource {
    RemoteImActivationSource {
        qq_board_id: None,
        qq_conversation_id: None,
        // 群秘书的 Guided 事件沿用触发者 sender_info；搬运片段可含多条历史，不能倒查。
        qq_message_id: if sender.platform == RemoteImPlatform::QqOfficial {
            sender
                .platform_message_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        } else {
            None
        },
        channel_id: sender.channel_id.trim().to_string(),
        platform: sender.platform.clone(),
        remote_contact_type: sender.remote_contact_type.trim().to_string(),
        remote_contact_id: sender.remote_contact_id.trim().to_string(),
        remote_contact_name: sender.remote_contact_name.trim().to_string(),
    }
}

pub(crate) fn resolve_bound_remote_im_activation_source(
    sources: &[RemoteImActivationSource],
) -> Option<RemoteImActivationSource> {
    if sources.len() == 1 {
        return sources.first().cloned();
    }
    None
}

pub(crate) fn set_conversation_remote_im_activation_sources(
    state: &AppState,
    conversation_id: &str,
    sources: Vec<RemoteImActivationSource>,
) -> Result<(), String> {
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, conversation_id);
    slot.active_remote_im_activation_sources = sources;
    slot.last_activity_at = now_iso();
    Ok(())
}

pub(crate) fn get_conversation_remote_im_activation_sources(
    state: &AppState,
    conversation_id: &str,
) -> Result<Vec<RemoteImActivationSource>, String> {
    let normalized_conversation_id = conversation_id.trim();
    if normalized_conversation_id.is_empty() {
        return Ok(Vec::new());
    }
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(normalized_conversation_id)
        .map(|slot| slot.active_remote_im_activation_sources.clone())
        .unwrap_or_default())
}

pub(crate) fn set_conversation_remote_im_assistant_context(
    state: &AppState,
    conversation_id: &str,
    context: Option<RemoteImConversationAssistantContext>,
) -> Result<(), String> {
    let normalized_conversation_id = conversation_id.trim();
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, normalized_conversation_id);
    slot.active_remote_im_assistant_context = context;
    slot.last_activity_at = now_iso();
    Ok(())
}

fn collect_remote_im_sources_matching(
    events: &[ChatPendingEvent],
    event_activate_flags: &[bool],
    matches: impl Fn(&ChatPendingEvent) -> bool,
) -> Vec<RemoteImActivationSource> {
    let mut activated_remote_im_sources = Vec::<RemoteImActivationSource>::new();
    let mut activated_remote_im_source_keys = std::collections::HashMap::<String, usize>::new();
    for (event, should_activate) in events.iter().zip(event_activate_flags.iter().copied()) {
        if !should_activate || !matches!(event.source, ChatEventSource::RemoteIm) || !matches(event)
        {
            continue;
        }
        let Some(sender) = event.sender_info.as_ref() else {
            continue;
        };
        let mut source = remote_im_activation_source_from_sender(sender);
        if source.platform == RemoteImPlatform::QqOfficial {
            source.qq_conversation_id = Some(event.conversation_id.trim().to_owned());
        }
        let mut source_key = remote_im_activation_source_key(&source);
        if source.platform == RemoteImPlatform::QqOfficial && source.remote_contact_type == "guild"
        {
            source.qq_board_id = qq_guild_event_board(event).map(str::to_owned);
            // 同一轮跨板块触发时保留多个来源，不能把整轮回复投给第一个板块。
            source_key.push_str(&format!(
                "::{}",
                source.qq_board_id.as_deref().unwrap_or_default()
            ));
            // 论坛内每次点名和每个新帖都有独立的评论目标，不按子频道合并。
            if let Some(id) = source.qq_message_id.as_deref().filter(|id| id.starts_with("forum:")) {
                source_key.push_str("::");
                source_key.push_str(id);
            }
        }
        if let Some(&index) = activated_remote_im_source_keys.get(&source_key) {
            // 合并同一来源的连续消息时只认这一批实际激活事件，绝不查会话历史。
            if source.platform == RemoteImPlatform::QqOfficial {
                activated_remote_im_sources[index] = source;
            }
        } else {
            activated_remote_im_source_keys.insert(source_key, activated_remote_im_sources.len());
            activated_remote_im_sources.push(source);
        }
    }
    activated_remote_im_sources
}

fn remote_im_event_requires_reply_delegate(event: &ChatPendingEvent) -> bool {
    matches!(event.source, ChatEventSource::RemoteIm)
        && event
            .sender_info
            .as_ref()
            .map(|sender| sender.remote_contact_type.trim().eq_ignore_ascii_case("group"))
        .unwrap_or(false)
}

/// 秘书巡检搬运过来的群聊引导消息：由专家会话直接跑标准轮次，
/// 不再进入「历史落地后二次入场判定 / 观察 / 委托」那条旧链路。
fn remote_im_event_is_guided_direct_dispatch(event: &ChatPendingEvent) -> bool {
    remote_im_event_requires_reply_delegate(event) && event.queue_mode == ChatQueueMode::Guided
}

fn remote_im_event_should_observe_after_persistence(
    event: &ChatPendingEvent,
    should_activate: bool,
) -> bool {
    should_activate
        && remote_im_event_requires_reply_delegate(event)
        && !remote_im_event_is_guided_direct_dispatch(event)
}

/// 该事件是否允许激活主助理：非远程 IM、非群聊、或群聊 Guided（秘书搬运）才允许。
fn remote_im_event_allows_assistant_activation(
    event: &ChatPendingEvent,
    should_activate: bool,
) -> bool {
    should_activate
        && (!matches!(event.source, ChatEventSource::RemoteIm)
            || !remote_im_event_requires_reply_delegate(event)
            || remote_im_event_is_guided_direct_dispatch(event))
}

/// 远程消息已经先统一落库，但不能把同一批的多条消息合并成一次秘书判断。
/// 每条事件只看它之前已落库的轻量历史和本事件自身，避免较晚消息倒灌到较早
/// 消息的判断里，也让秘书可以把后续消息准确投递给刚刚启动的委托。
async fn process_persisted_remote_im_events_individually_now(
    state: &AppState,
    conversation_id: &str,
    events: &[ChatPendingEvent],
    event_activate_flags: &[bool],
    persisted_recent_messages_before_flush: &[ChatMessage],
    persisted_batch_messages: &[ChatMessage],
    scheduler_agents: &[AgentProfile],
    must_reply_override: bool,
    reply_length_constraint: Option<RemoteImReplyLengthConstraint>,
    start_delegate: fn(&AppState, ChatPendingEvent) -> Result<(), String>,
) -> Result<RemoteImReplyDispatchOutcome, String> {
    let mut outcome = RemoteImReplyDispatchOutcome::NoReply;
    for (event, should_consult_secretary) in events.iter().zip(event_activate_flags.iter().copied()) {
        if !should_consult_secretary || !remote_im_event_requires_reply_delegate(event) {
            continue;
        }
        let Some(sender) = event.sender_info.as_ref() else {
            continue;
        };
        let source = remote_im_activation_source_from_sender(sender);
        let Some(contact) = remote_im_resolve_secretary_contact(state, std::slice::from_ref(&source))? else {
            runtime_log_info(format!(
                "[聊天] 跳过 任务=按事件解析联系人"
            ));
            continue;
        };
        let current_assistant = match remote_im_resolve_contact_assistant_context(state, &contact) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_error(format!(
                    "[聊天] 失败 任务=解析助理上下文 原因={}",
                    err
                ));
                remote_im_append_contact_log(
                    &contact,
                    "error",
                    format!(
                        "[远程IM] 失败 任务=解析应答智能体 联系人={} 原因={}；本条不回复，等待联系人重新绑定",
                        remote_im_contact_log_label(&contact),
                        err
                    ),
                );
                remote_im_set_contact_activity_notice(
                    state,
                    &contact.id,
                    RemoteImContactNoticeLevel::Error,
                    format!("解析应答智能体失败：{err}"),
                );
                continue;
            }
        };

        let event_message_ids = event
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<std::collections::HashSet<_>>();
        let event_message_indexes = persisted_batch_messages
            .iter()
            .enumerate()
            .filter_map(|(index, message)| event_message_ids.contains(message.id.as_str()).then_some(index))
            .collect::<Vec<_>>();
        let Some(first_event_message_index) = event_message_indexes.first().copied() else {
            runtime_log_error(format!(
                "[聊天] 失败 任务=定位已落库事件消息"
            ));
            continue;
        };
        let event_messages = event_message_indexes
            .iter()
            .filter_map(|index| persisted_batch_messages.get(*index).cloned())
            .collect::<Vec<_>>();
        if event_messages.is_empty() {
            runtime_log_info(format!(
                "[聊天] 跳过 任务=事件没有可搬运消息"
            ));
            continue;
        }

        let mut history_before_event = persisted_recent_messages_before_flush.to_vec();
        history_before_event.extend_from_slice(&persisted_batch_messages[..first_event_message_index]);
        let secretary_recent_history = remote_im_collect_secretary_recent_messages(
            &history_before_event,
            7,
            &contact,
            scheduler_agents,
            &current_assistant,
        );
        let secretary_current_messages = remote_im_collect_secretary_recent_messages(
            &event_messages,
            event_messages.len(),
            &contact,
            scheduler_agents,
            &current_assistant,
        );
        let work_ledger = "（无）".to_string();
        // 环节 3：应答判断。点名直接放行，其余交给快速模型；开始与结束各一条，结论不在这里展开。
        runtime_log_info(format!(
            "[聊天] 开始 联系人={} 方式={}",
            remote_im_contact_log_label(&contact),
            if must_reply_override { "点名，跳过" } else { "快速模型" }
        ));
        let decision = if must_reply_override {
            RemoteImSecretaryDecision {
                should_reply: true,
                reason: "明确点名助理，跳过秘书判断".to_string(),
                model_name: String::new(),
            }
        } else {
            match run_remote_im_secretary_decision(
                state,
                &contact,
                &current_assistant,
                &secretary_recent_history,
                &secretary_current_messages,
                &work_ledger,
            )
            .await
            {
                Ok(mut value) => {
                    if must_reply_override {
                        value.should_reply = true;
                    }
                    value
                }
                Err(err) => {
                    runtime_log_warn(format!(
                        "[聊天] 降级：快速模型失败，按不回处理 联系人={} 原因={}",
                        remote_im_contact_log_label(&contact), err
                    ));
                    RemoteImSecretaryDecision {
                        should_reply: false,
                        reason: format!("秘书判断失败，已降级为不回复：{err}"),
                        model_name: String::new(),
                    }
                }
            }
        };
        runtime_log_info(format!(
            "[聊天] 结束 联系人={} 应回={} 模型={} 原因={}",
            remote_im_contact_log_label(&contact),
            remote_im_yes_no(decision.should_reply),
            if decision.model_name.trim().is_empty() {
                "未调用"
            } else {
                decision.model_name.as_str()
            },
            decision.reason
        ));
        // 秘书结论属于它判定的那段消息，不再按批次编号丢弃：
        // 编号只用于状态写入自检，不参与业务结论是否采纳。
        if !decision.should_reply {
            continue;
        }
        if remote_im_contact_is_muted(state, &contact.id)? {
            clear_remote_im_debounces_for_contact(state, &contact.id)?;
            runtime_log_info(format!(
                "[聊天] 跳过 任务=发起应答 联系人={} 原因=联系人处于闭嘴状态",
                remote_im_contact_log_label(&contact)
            ));
            continue;
        }

        // QQ 两条路径都要保留 Guided 身份供激活校验；只有直接模式会把事件放进专家队列。
        let guided_runtime_context = reply_length_constraint.map(|constraint| {
            let mut context = runtime_context_new("remote_im", "guided_queue");
            context.remote_im_reply_length_constraint = Some(constraint);
            context
        });
        let guided_event = ChatPendingEvent {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            created_at: now_iso(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::RemoteIm,
            queue_mode: ChatQueueMode::Guided,
            held: false,
            messages: event_messages,
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: current_assistant.agent_id.clone(),
            },
            runtime_context: guided_runtime_context,
            sender_info: Some(sender.clone()),
        };
        let mode = if contact.platform == RemoteImPlatform::QqOfficial {
            let mut trigger = source;
            trigger.qq_conversation_id = Some(conversation_id.to_owned());
            qq_reply_trigger(&guided_event, &trigger)?;
            let config = state_read_config_cached(state)?;
            let channel = remote_im_channel_by_id(&config, &contact.channel_id)
                .ok_or("QQ 官方机器人不存在")?;
            if !qq_contact_enabled(channel, &contact)
                || contact.bound_conversation_id.as_deref() != Some(conversation_id)
            {
                return Err("QQ 群已停用或绑定已变更，未发起应答".into());
            }
            qq_reply_mode(channel, &contact)
        } else {
            QqReplyMode::Direct
        };
        match mode {
            QqReplyMode::Delegate => {
                // 同步认领会访问 SQLite。委托失败只报错，不能转投专家会话或重排巡检。
                let worker = state.clone();
                tokio::task::spawn_blocking(move || start_delegate(&worker, guided_event))
                    .await
                    .map_err(|err| format!("启动 QQ 群应答委托失败：{err}"))??;
                outcome = RemoteImReplyDispatchOutcome::DispatchStarted;
                remote_im_refresh_group_reply_presence(state, &contact, "群应答已交给委托");
                continue;
            }
            QqReplyMode::Direct => {
                if contact.platform == RemoteImPlatform::QqOfficial {
                    // 与委托共用持久化认领，避免切换方式后重复应答。SQLite 放到阻塞池。
                    let worker = state.clone();
                    let event = guided_event.clone();
                    let claimed = tokio::task::spawn_blocking(move || qq_claim_reply_event(&worker, &event))
                        .await.map_err(|err| err.to_string())??;
                    if claimed.is_none() {
                        continue;
                    }
                }
                remote_im_refresh_group_reply_presence(state, &contact, "巡检决定搬运待回应片段到专家会话");
            }
        }
        match ingress_chat_event(state, guided_event) {
            Ok(ChatEventIngress::Queued { .. }) => {
                trigger_guided_queue_processing(state, conversation_id);
                outcome = RemoteImReplyDispatchOutcome::DispatchStarted;
                remote_im_append_contact_log(
                    &contact,
                    "info",
                    "[专家会话] 已搬运为引导消息，等待当前轮次收口".to_string(),
                );
            }
            Ok(ingress) => {
                trigger_chat_event_after_ingress(state, ingress);
                outcome = RemoteImReplyDispatchOutcome::DispatchStarted;
                remote_im_append_contact_log(
                    &contact,
                    "info",
                    "[专家会话] 已搬运为引导消息，直接开跑".to_string(),
                );
            }
            Err(err) => runtime_log_error(format!(
                "[聊天] 失败 任务=搬运引导消息到专家会话 联系人={} 原因={}",
                remote_im_contact_log_label(&contact), err
            )),
        }
    }
    Ok(outcome)
}

fn remote_im_refresh_group_reply_presence(state: &AppState, contact: &RemoteImContact, reason: &str) {
    let patience_seconds = remote_im_channel_behavior_settings_for_contact(state, contact).patience_seconds;
    if let Err(err) = remote_im_mark_contact_present_and_schedule(state, &contact.id, patience_seconds, reason) {
        runtime_log_warn(format!(
            "[聊天] 在场状态或计时刷新降级 联系人={} 原因={}",
            remote_im_contact_log_label(contact), err
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteImReplyDispatchOutcome {
    NoReply,
    DispatchStarted,
}

fn schedule_remote_im_persisted_event_observe_retry(
    state: &AppState,
    event: ChatPendingEvent,
    attempt: u8,
) {
    const MAX_ATTEMPTS: u8 = 6;
    if attempt >= MAX_ATTEMPTS {
        runtime_log_warn(format!(
            "[聊天] 联系人解析连续失败，消息已正常落库并等待后续入站恢复 尝试次数={}",
            attempt
        ));
        return;
    }
    let delay_seconds = 5u64.saturating_mul(1u64 << attempt.min(3));
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(delay_seconds)).await;
        let Some(sender) = event.sender_info.as_ref() else {
            return;
        };
        let source = remote_im_activation_source_from_sender(sender);
        match remote_im_resolve_secretary_contact(&state, std::slice::from_ref(&source)) {
            Ok(Some(contact)) => observe_remote_im_persisted_event(&state, &contact, &event),
            Ok(None) => runtime_log_info(format!(
                "[聊天] 联系人已不存在或不再允许巡检，消息保留但停止重试"
            )),
            Err(err) => {
                runtime_log_warn(format!(
                    "[聊天] 联系人解析重试失败，批次仍保留 尝试={} 原因={}",
                    attempt.saturating_add(1),
                    err
                ));
                schedule_remote_im_persisted_event_observe_retry(
                    &state,
                    event,
                    attempt.saturating_add(1),
                );
            }
        }
    });
}

async fn process_persisted_remote_im_events_individually(
    state: &AppState,
    _conversation_id: &str,
    events: &[ChatPendingEvent],
    event_activate_flags: &[bool],
    _persisted_recent_messages_before_flush: &[ChatMessage],
    _persisted_batch_messages: &[ChatMessage],
    _scheduler_agents: &[AgentProfile],
) {
    for (event, should_activate) in events.iter().zip(event_activate_flags.iter().copied()) {
        if !remote_im_event_should_observe_after_persistence(event, should_activate) {
            continue;
        }
        let Some(sender) = event.sender_info.as_ref() else {
            continue;
        };
        let source = remote_im_activation_source_from_sender(sender);
        let contact = match remote_im_resolve_secretary_contact(state, std::slice::from_ref(&source)) {
            Ok(Some(contact)) => contact,
            Ok(None) => continue,
            Err(err) => {
                runtime_log_warn(format!(
                    "[聊天] 入站降级 原因=联系人解析失败 错误={}",
                    err
                ));
                schedule_remote_im_persisted_event_observe_retry(state, event.clone(), 0);
                continue;
            }
        };
        observe_remote_im_persisted_event(state, &contact, event);
    }
}

async fn process_remote_im_reply_debounce(
    state: &AppState,
    entry: RemoteImReplyDebounceReady,
    start_delegate: fn(&AppState, ChatPendingEvent) -> Result<(), String>,
) -> Result<RemoteImReplyDispatchOutcome, String> {
    let sender = entry
        .event
        .sender_info
        .as_ref()
        .ok_or_else(|| "防抖消息缺少远程联系人来源".to_string())?;
    let source = remote_im_activation_source_from_sender(sender);
    let contact = remote_im_resolve_secretary_contact(state, std::slice::from_ref(&source))?
        .ok_or_else(|| "防抖消息无法解析远程联系人".to_string())?;
    if remote_im_contact_is_muted(state, &contact.id)? {
        clear_remote_im_debounces_for_contact(state, &contact.id)?;
        runtime_log_info(format!(
            "[聊天] 跳过 任务=定时触发 联系人={} 原因=联系人处于闭嘴状态",
            remote_im_contact_log_label(&contact)
        ));
        return Ok(RemoteImReplyDispatchOutcome::NoReply);
    }
    let conversation_id = entry.event.conversation_id.clone();
    let (history, batch) = {
        let state_for_blocking = state.clone();
        let secretary_conversation_id = entry.secretary_conversation_id.clone();
        let start_message_id = entry.start_message_id.clone();
        let end_message_id = entry.end_message_id.clone();
        tokio::task::spawn_blocking(move || {
            // 点名与非点名读同一个完整区间：严禁只读最后一条点名消息。
            // 区间来自秘书子会话的流水，专家会话只负责接收搬运结果。
            read_remote_im_debounce_secretary_messages(
                &state_for_blocking,
                &secretary_conversation_id,
                &start_message_id,
                &end_message_id,
            )
        })
        .await
        .map_err(|err| format!("防抖消息读取任务失败：{err}"))?
    }?;
    let mut event = entry.event.clone();
    event.messages = batch.clone();
    let reply_length_constraint = Some(RemoteImReplyLengthConstraint {
        mode: if entry.focus {
            RemoteImReplyLengthMode::Focus
        } else {
            RemoteImReplyLengthMode::Normal
        },
        max_chars: entry.max_chars,
    });
    let agents = state_read_agents_cached(state).unwrap_or_default();
    process_persisted_remote_im_events_individually_now(
        state,
        &conversation_id,
        &[event],
        &[true],
        &history,
        &batch,
        &agents,
        entry.path == RemoteImReplyInspectionPath::Mention,
        reply_length_constraint,
        start_delegate,
    )
    .await
}

fn trim_remote_im_inspection_batch_to_limits(batch: Vec<ChatMessage>) -> Vec<ChatMessage> {
    const MAX_INSPECTION_BATCH_MESSAGES: usize = 50;
    const MAX_INSPECTION_BATCH_BYTES: usize = 10 * 1024;
    if batch.is_empty() {
        return batch;
    }
    let mut kept_rev = Vec::with_capacity(batch.len().min(MAX_INSPECTION_BATCH_MESSAGES));
    let mut total_bytes = 0usize;
    for message in batch.into_iter().rev() {
        let msg_bytes = serde_json::to_vec(&message).map(|bytes| bytes.len()).unwrap_or(0);
        if !kept_rev.is_empty()
            && (kept_rev.len() >= MAX_INSPECTION_BATCH_MESSAGES
                || total_bytes.saturating_add(msg_bytes) > MAX_INSPECTION_BATCH_BYTES)
        {
            break;
        }
        total_bytes = total_bytes.saturating_add(msg_bytes);
        kept_rev.push(message);
    }
    kept_rev.reverse();
    kept_rev
}

fn read_remote_im_debounce_secretary_messages(
    state: &AppState,
    conversation_id: &str,
    start_message_id: &str,
    end_message_id: &str,
) -> Result<(Vec<ChatMessage>, Vec<ChatMessage>), String> {
    const HISTORY_READ_LIMIT: usize = 50;
    const RANGE_PAGE_SIZE: usize = 100;
    let paths = message_store::message_store_paths(&state.data_path, conversation_id)?;
    ensure_chat_store_conversation_readable(state, conversation_id, &paths)?;
    let start = message_store::chat_store_read_message_by_id(&paths, start_message_id)?
        .ok_or_else(|| format!("防抖起点消息不存在：{start_message_id}"))?;
    let history = message_store::chat_store_read_messages_before(
        &paths,
        start_message_id,
        HISTORY_READ_LIMIT,
    )?
    .map(|page| page.messages)
    .unwrap_or_default();
    // 秘书子会话同时存放用户与助手流水；巡检批（搬运到主/专家会话的待回应片段）只收非 assistant 消息，
    // 并限制在 50 条 / 10 KiB 内（超限时保留最新尾部消息），防止一次性灌入过多冗余上下文。
    let mut batch = if start.role.trim() != "assistant" {
        vec![start]
    } else {
        Vec::new()
    };
    if start_message_id == end_message_id {
        return Ok((history, trim_remote_im_inspection_batch_to_limits(batch)));
    }
    let mut after_message_id = start_message_id.to_string();
    loop {
        let page = message_store::chat_store_read_messages_after(
            &paths,
            &after_message_id,
            RANGE_PAGE_SIZE,
        )?
        .ok_or_else(|| format!("防抖范围读取失败：after={after_message_id}"))?;
        if page.messages.is_empty() {
            return Err(format!("防抖终点消息不存在：{end_message_id}"));
        }
        let has_more = page.has_more;
        let mut reached_end = false;
        for message in page.messages {
            after_message_id = message.id.clone();
            reached_end = message.id == end_message_id;
            if message.role.trim() != "assistant" {
                batch.push(message);
            }
            if reached_end {
                break;
            }
        }
        if reached_end {
            return Ok((history, trim_remote_im_inspection_batch_to_limits(batch)));
        }
        if !has_more {
            return Err(format!("防抖终点消息不存在：{end_message_id}"));
        }
    }
}

fn remote_im_source_has_pending_queue_event(
    state: &AppState,
    conversation_id: &str,
    source: &RemoteImActivationSource,
) -> bool {
    let Ok(slots) = lock_conversation_runtime_slots(state) else {
        return false;
    };
    let Some(slot) = slots.get(conversation_id.trim()) else {
        return false;
    };
    let source_key = remote_im_activation_source_key(source);
    slot.pending_queue.iter().any(|event| {
        matches!(event.source, ChatEventSource::RemoteIm)
            && event
                .sender_info
                .as_ref()
                .map(|sender| {
                    remote_im_activation_source_key(&remote_im_activation_source_from_sender(sender))
                        == source_key
                })
                .unwrap_or(false)
    })
}

fn filter_remote_im_follow_up_sources_for_pending_queue(
    state: &AppState,
    conversation_id: &str,
    sources: Vec<RemoteImActivationSource>,
) -> Vec<RemoteImActivationSource> {
    sources
        .into_iter()
        .filter(|source| {
            let has_pending_queue =
                remote_im_source_has_pending_queue_event(state, conversation_id, source);
            if has_pending_queue {
                runtime_log_info(format!(
                    "[聊天] 待办续跑跳过 原因=等待队列消息先写入历史"
                ));
            }
            !has_pending_queue
        })
        .collect()
}
