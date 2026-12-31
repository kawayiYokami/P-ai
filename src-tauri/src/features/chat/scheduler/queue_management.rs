fn lock_conversation_runtime_slots(
    state: &AppState,
) -> Result<
    std::sync::MutexGuard<'_, std::collections::HashMap<String, ConversationRuntimeSlot>>,
    String,
> {
    match state.conversation_runtime_slots.lock() {
        Ok(guard) => Ok(guard),
        Err(poisoned) => {
            runtime_log_info(format!("[聊天] 警告: conversation_runtime_slots 锁已 poison，正在继续恢复使用"));
            Ok(poisoned.into_inner())
        }
    }
}

fn lock_conversation_processing_claims(
    state: &AppState,
) -> Result<std::sync::MutexGuard<'_, std::collections::HashSet<String>>, String> {
    match state.conversation_processing_claims.lock() {
        Ok(guard) => Ok(guard),
        Err(poisoned) => {
            runtime_log_info(format!(
                "[聊天] 警告: conversation_processing_claims 锁已 poison，正在继续恢复使用"
            ));
            Ok(poisoned.into_inner())
        }
    }
}

fn conversation_slot_mut<'a>(
    slots: &'a mut std::collections::HashMap<String, ConversationRuntimeSlot>,
    conversation_id: &str,
) -> &'a mut ConversationRuntimeSlot {
    slots.entry(conversation_id.to_string()).or_insert_with(|| {
        let mut slot = ConversationRuntimeSlot::default();
        slot.last_activity_at = now_iso();
        slot
    })
}

fn conversation_running_slot_count(
    claims: &std::collections::HashSet<String>,
    conversation_id: &str,
) -> usize {
    usize::from(claims.contains(conversation_id))
}

/// 获取队列状态
pub(crate) fn get_queue_snapshot(state: &AppState) -> Result<Vec<ChatQueueEventSummary>, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    let mut summaries = Vec::<ChatQueueEventSummary>::new();
    for slot in slots.values() {
        for event in &slot.pending_queue {
            let message_preview = event
                .messages
                .first()
                .and_then(|msg| {
                    msg.parts.iter().find_map(|part| match part {
                        MessagePart::Text { text, .. } => Some(text.clone()),
                        _ => None,
                    })
                })
                .unwrap_or_default();
            let preview = if message_preview.chars().count() > 50 {
                format!(
                    "{}...",
                    message_preview.chars().take(50).collect::<String>()
                )
            } else {
                message_preview.clone()
            };
            summaries.push(ChatQueueEventSummary {
                id: event.id.clone(),
                source: event.source.clone(),
                queue_mode: event.queue_mode.clone(),
                held: event.held,
                created_at: event.created_at.clone(),
                message_preview: preview,
                message_text: message_preview,
                conversation_id: event.conversation_id.clone(),
                sender_name: event
                    .messages
                    .first()
                    .and_then(|message| message.provider_meta.as_ref())
                    .and_then(|meta| meta.get("teamName"))
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
            });
        }
    }
    summaries.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(summaries)
}

pub(crate) fn emit_chat_queue_snapshot(state: &AppState) {
    let queue_events = get_queue_snapshot(state).unwrap_or_default();
    let session_state = get_main_session_state(state).unwrap_or(MainSessionState::Idle);
    let payload = ChatQueueSnapshotPush {
        queue_events,
        session_state,
    };
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(_) => None,
    };
    if let Some(app_handle) = app_handle {
        // 只被对话页消费，定向投递避免唤醒隐藏窗口
        window_event_routing::emit_to_audience(&app_handle, CHAT_QUEUE_SNAPSHOT_EVENT, &payload);
    }
    if let Ok(value) = serde_json::to_value(&payload) {
        ide_chat_broadcast_notification("chat.queueSnapshotUpdated", value);
    }
}

/// 将普通队列消息退回输入框
pub(crate) fn recall_queue_event(
    state: &AppState,
    event_id: &str,
) -> Result<Option<ChatPendingEvent>, String> {
    // 队列修改统一走 dequeue_lock -> queue_lock，保证进出队原子顺序一致。
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let mut removed = None;
    let mut remaining_queue_len = 0usize;
    let mut changed_conversation_id = None::<String>;
    for (conversation_id, slot) in slots.iter_mut() {
        if let Some(pos) = slot.pending_queue.iter().position(|e| e.id == event_id) {
            if slot.pending_queue[pos].queue_mode == ChatQueueMode::Guided {
                return Err("引导中的消息不能移出队列".to_string());
            }
            removed = slot.pending_queue.remove(pos);
            remaining_queue_len = slot.pending_queue.len();
            changed_conversation_id = Some(conversation_id.clone());
            break;
        }
    }
    drop(slots);
    drop(_dequeue_guard);
    if let Some(conversation_id) = changed_conversation_id.as_deref() {
        sync_active_dispatch(state, conversation_id);
    }
    if removed.is_some() {
        runtime_log_info(format!(
            "[聊天] 队列消息退回输入框 队列长度={}",
            remaining_queue_len
        ));
        emit_chat_queue_snapshot(state);
        complete_pending_chat_events_with_error(
            state,
            &[event_id.to_string()],
            "消息已退回输入框",
        )?;
    }
    Ok(removed)
}

pub(crate) fn mark_queue_event_guided_with_log(
    state: &AppState,
    event_id: &str,
    emit_log: bool,
) -> Result<Option<String>, String> {
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let mut updated_conversation_id = None::<String>;
    let mut newly_guided = false;
    for slot in slots.values_mut() {
        if let Some(event) = slot.pending_queue.iter_mut().find(|item| item.id == event_id) {
            if !matches!(event.source, ChatEventSource::User | ChatEventSource::RemoteIm) {
                return Err("只有用户或远程联系人队列消息可以设置为引导".to_string());
            }
            if event.queue_mode == ChatQueueMode::Reminder {
                return Err("提醒消息不能改成引导".to_string());
            }
            if event.held {
                return Err("挂起消息不能改成引导，请先解除挂起".to_string());
            }
            if event.queue_mode == ChatQueueMode::Guided {
                updated_conversation_id = Some(event.conversation_id.clone());
                break;
            }
            event.queue_mode = ChatQueueMode::Guided;
            event.activate_assistant = true;
            newly_guided = true;
            let guided_event_source = match event.source {
                ChatEventSource::RemoteIm => "remote_im",
                _ => "user_message",
            };
            if let Some(runtime_context) = event.runtime_context.as_mut() {
                runtime_context.dispatch_reason = Some("guided_queue".to_string());
            } else {
                event.runtime_context = Some(runtime_context_new(guided_event_source, "guided_queue"));
            }
            updated_conversation_id = Some(event.conversation_id.clone());
            break;
        }
    }
    drop(slots);
    drop(_dequeue_guard);
    if let Some(conversation_id) = updated_conversation_id.as_deref() {
        if newly_guided {
            interrupt_external_round_for_guided_enqueue(state, conversation_id);
        }
        sync_active_dispatch(state, conversation_id);
        if emit_log {
            runtime_log_info(format!(
                "[聊天] 开始 任务=mark_queue_event_guided"
            ));
        }
        emit_chat_queue_snapshot(state);
    }
    Ok(updated_conversation_id)
}

pub(crate) fn mark_queue_event_guided(
    state: &AppState,
    event_id: &str,
) -> Result<Option<String>, String> {
    mark_queue_event_guided_with_log(state, event_id, true)
}

/// 事件是否算「待处理工作」：挂起事件不算，它只是留在队列里等用户放行。
fn queue_event_is_pending_work(event: &ChatPendingEvent) -> bool {
    !event.held
}

pub(crate) fn set_queue_event_held_with_log(
    state: &AppState,
    event_id: &str,
    held: bool,
    emit_log: bool,
) -> Result<Option<String>, String> {
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let mut updated_conversation_id = None::<String>;
    let mut unheld_queue_mode = None::<ChatQueueMode>;
    for slot in slots.values_mut() {
        if let Some(event) = slot.pending_queue.iter_mut().find(|item| item.id == event_id) {
            if !matches!(event.source, ChatEventSource::User) {
                return Err("只有用户消息可以挂起".to_string());
            }
            if held && event.queue_mode == ChatQueueMode::Guided {
                return Err("引导消息不能挂起".to_string());
            }
            if held && event.queue_mode == ChatQueueMode::Reminder {
                return Err("提醒消息不能挂起".to_string());
            }
            event.held = held;
            if !held {
                unheld_queue_mode = Some(event.queue_mode.clone());
            }
            let conversation_id = event.conversation_id.clone();
            updated_conversation_id = Some(conversation_id);
            break;
        }
    }
    drop(slots);
    drop(_dequeue_guard);
    if let Some(conversation_id) = updated_conversation_id.as_deref() {
        sync_active_dispatch(state, conversation_id);
        if emit_log {
            runtime_log_info(format!(
                "[聊天] 开始 任务=set_queue_event_held held={}",
                held
            ));
        }
        if !held {
            match unheld_queue_mode {
                Some(ChatQueueMode::Guided) | Some(ChatQueueMode::Reminder) => {
                    trigger_guided_queue_processing(state, conversation_id);
                }
                _ => trigger_chat_queue_processing(state),
            }
        }
        emit_chat_queue_snapshot(state);
    }
    Ok(updated_conversation_id)
}

pub(crate) fn set_queue_event_held(
    state: &AppState,
    event_id: &str,
    held: bool,
) -> Result<Option<String>, String> {
    set_queue_event_held_with_log(state, event_id, held, true)
}

/// 调度失败后，把当前会话尚未被认领的用户消息原地挂起。
///
/// 只挂 `source = User`（本机会话用户自己发的消息，不论原先是否为引导）；系统、
/// 远程 IM、队伍、委托等来源不挂起，随后仍按原队列语义继续调度，系统引导仍可
/// 插入并重开一轮。挂起事件留在 `pending_queue` 原位，等用户解除挂起后按原顺序出队。
/// 这里是失败收口专用的批量入口，绕开手动挂起命令「引导/提醒不能挂起」的界面限制，
/// 但不改变手动挂起命令本身的校验。
pub(crate) fn hold_pending_user_queue_events_after_failure(
    state: &AppState,
    conversation_id: &str,
) -> Result<usize, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(0);
    }
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let Some(slot) = slots.get_mut(conversation_id) else {
        return Ok(0);
    };
    let mut held_count = 0usize;
    for event in slot.pending_queue.iter_mut() {
        if matches!(event.source, ChatEventSource::User) && !event.held {
            event.held = true;
            held_count += 1;
        }
    }
    if held_count == 0 {
        return Ok(0);
    }
    slot.last_activity_at = now_iso();
    drop(slots);
    drop(_dequeue_guard);
    sync_active_dispatch(state, conversation_id);
    runtime_log_info(format!(
        "[聊天] 完成 任务=调度失败挂起用户队列 会话={} 挂起数={}",
        conversation_id, held_count
    ));
    emit_chat_queue_snapshot(state);
    Ok(held_count)
}

/// 这条事件能不能参与调序：三关在边界查一次，下游不再复查。
/// 本段 = `User` + `Normal` + `!held`；引导/提醒/挂起/非用户来源都在段外，
/// 既有调度语义（引导插队、认领跳过挂起）不许被调序打散。
fn queue_event_is_movable(event: &ChatPendingEvent) -> bool {
    matches!(event.source, ChatEventSource::User)
        && event.queue_mode == ChatQueueMode::Normal
        && !event.held
}

/// 把一条队列事件移到另一条之前（`before_event_id = None` 时移到本段末尾）。
/// 只允许本段内部互调相对顺序；事件不在队列里返回 `Ok(None)`（与挂起命令
/// 同口径，前端凭 `notInQueue` 走 out-of-sync 广播）；跨段、非用户来源、
/// 目标不一致通通是明确错误，不静默不生效。
pub(crate) fn move_queue_event(
    state: &AppState,
    event_id: &str,
    before_event_id: Option<&str>,
) -> Result<Option<String>, String> {
    // 队列修改统一走 dequeue_lock -> queue_lock，保证进出队原子顺序一致。
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let mut updated_conversation_id = None::<String>;
    for slot in slots.values_mut() {
        let Some(from_pos) = slot.pending_queue.iter().position(|item| item.id == event_id) else {
            continue;
        };
        let moved_template = slot.pending_queue[from_pos].clone();
        if !queue_event_is_movable(&moved_template) {
            return Err("只有用户普通消息可以调整顺序（引导、提醒、挂起和非用户来源不在可移动范围）".to_string());
        }
        // 指向自身：相对顺序没变，幂等成功、不落盘不广播；段内只有一条时
        // 也成立，不需要参照点（先于下面的参照点检查返回）。
        if let Some(target_id) = before_event_id {
            if target_id.trim() == event_id {
                updated_conversation_id = Some(moved_template.conversation_id.clone());
                break;
            }
        }
        // 本段边界：remove 之后移除事件、只剩段内可移动事件的头尾位置。
        // 目标点必须落在段内：插到段尾即队列里最后一个可移动事件之后，
        // 不许借 None 或段外目标跳出本段、越过后面的挂起/提醒事件。
        let movable_positions = slot
            .pending_queue
            .iter()
            .enumerate()
            .filter_map(|(index, event)| {
                (index != from_pos && queue_event_is_movable(event)).then_some(index)
            })
            .collect::<Vec<_>>();
        let Some((_seg_start, seg_end)) = movable_positions
            .first()
            .zip(movable_positions.last())
            .map(|(start, end)| (*start, *end))
        else {
            return Err("队列里没有可供参照的同段消息，无法调整顺序".to_string());
        };
        let insert_at = match before_event_id {
            Some(target_id) => {
                let target_trimmed = target_id.trim();
                let Some(target_pos) = slot
                    .pending_queue
                    .iter()
                    .position(|item| item.id == target_trimmed)
                else {
                    return Err(format!(
                        "目标事件「{target_trimmed}」不在队列里，无法移动到它前面"
                    ));
                };
                if !queue_event_is_movable(&slot.pending_queue[target_pos]) {
                    return Err(
                        "目标不在可移动范围（引导、提醒、挂起和非用户来源不能作为移动参照）"
                            .to_string(),
                    );
                }
                if target_pos < from_pos {
                    target_pos
                } else {
                    // remove 已把后面的位置往前挪了一位，落到目标原位即它的前面。
                    target_pos - 1
                }
            }
            None => {
                // 事件本身可移动，必在段内的 [seg_start, seg_end] 里（movable_positions
                // 只是把它自己排除了）：remove 后段尾元素来到 seg_end-1（from 在它
                // 前面时）或仍在 seg_end（from 在它后面时），插到 seg_end 正落段尾之后，
                // 不越过段外事件；事件本就在段尾时原位落回。
                seg_end
            }
        };
        let moved = slot.pending_queue.remove(from_pos).expect("事件已确认存在");
        slot.pending_queue.insert(insert_at, moved);
        updated_conversation_id = Some(moved_template.conversation_id.clone());
        break;
    }
    let moved_to_self = matches!(before_event_id, Some(target) if target.trim() == event_id)
        && updated_conversation_id.is_some();
    drop(slots);
    drop(_dequeue_guard);
    if let Some(conversation_id) = updated_conversation_id.as_deref() {
        if !moved_to_self {
            sync_active_dispatch(state, conversation_id);
            runtime_log_info(format!(
                "[聊天] 开始 任务=move_queue_event 事件={} 目标前={}",
                event_id,
                before_event_id.unwrap_or("段尾")
            ));
            emit_chat_queue_snapshot(state);
        }
    }
    Ok(updated_conversation_id)
}

/// 引导消息一入队就打断正在跑的外部轮次。
///
/// 外部执行器没有内置模型的「工具切点」，只能借 `run_external_turn` 的 stop_watch：
/// 它盯本轮 request_id，命中后 cancel 令牌触发（ACP 先发 `session/cancel`，
/// 外部智能体直接杀进程树）。注意打断不等于出队——引导事件仍留在队列里，
/// 必须等这一轮流真正收尾（`run_external_turn` 返回、会话回到 Idle、
/// claim 释放）后，才由 `dispatch_hook_chat_check_continuation` 里的
/// `claim_guided_queue_events_for_conversation` 取走重发。
fn interrupt_external_round_for_guided_enqueue(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    if read_conversation_external_binding(state, conversation_id).is_none() {
        return;
    }
    let request_ids = inflight_round_request_ids_by_conversation(state, conversation_id);
    if request_ids.is_empty() {
        return;
    }
    match mark_round_stop_requested(state, &request_ids) {
        Ok(marked) if marked > 0 => {
            runtime_log_info(format!(
                "[聊天] 开始 任务=引导打断外部轮次 会话={} 请求数={}",
                conversation_id, marked
            ));
        }
        Ok(_) => {}
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=引导打断外部轮次 会话={} 错误={}",
                conversation_id, err
            ));
        }
    }
}

pub(crate) fn clear_conversation_queue(
    state: &AppState,
    conversation_id: &str,
    error_message: &str,
) -> Result<usize, String> {
    let trimmed_conversation_id = conversation_id.trim();
    if trimmed_conversation_id.is_empty() {
        return Ok(0);
    }
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let Some(slot) = slots.get_mut(trimmed_conversation_id) else {
        return Ok(0);
    };
    let removed_events = slot.pending_queue.drain(..).collect::<Vec<_>>();
    slot.last_activity_at = now_iso();
    let removed_count = removed_events.len();
    let removed_event_ids = removed_events
        .iter()
        .map(|event| event.id.clone())
        .collect::<Vec<_>>();
    drop(slots);
    drop(_dequeue_guard);
    if removed_count > 0 {
        sync_active_dispatch(state, trimmed_conversation_id);
        runtime_log_info(format!(
            "[聊天] 清空会话队列 移除数={}",
            removed_count
        ));
        emit_chat_queue_snapshot(state);
        complete_pending_chat_events_with_error(state, &removed_event_ids, error_message)?;
    }
    Ok(removed_count)
}

fn qq_queue_sender(event: &ChatPendingEvent) -> Option<&RemoteImMessageSource> {
    let sender = event.sender_info.as_ref()?;
    (matches!(event.source, ChatEventSource::RemoteIm) && sender.platform == RemoteImPlatform::QqOfficial)
        .then_some(sender)
}

fn qq_guild_event_board(event: &ChatPendingEvent) -> Option<&str> {
    let sender = qq_queue_sender(event)?;
    if sender.remote_contact_type.trim() != "guild" {
        return None;
    }
    let mut board = None;
    for message in &event.messages {
        let meta = message.provider_meta.as_ref()?;
        let id = qq_query_id(meta["channelId"].as_str()?.trim()).ok()?;
        if meta["guildId"].as_str()? != sender.remote_contact_id.trim()
            || board.is_some_and(|previous| previous != id)
        {
            return None;
        }
        board = Some(id);
    }
    board
}

// 只在同一机器人、同一联系人内合并私聊或同板块消息。其他来源沿用原有的引导规则。
fn qq_guided_batch_compatible(
    first: &ChatPendingEvent,
    next: &ChatPendingEvent,
    merge_private: Option<&RemoteImMessageSource>,
) -> bool {
    // QQ 群的远端引导也不能夹带本机提醒，否则整批会被真实来源校验拒绝。
    if (first.queue_mode == ChatQueueMode::Reminder && qq_queue_sender(next).is_some())
        || (next.queue_mode == ChatQueueMode::Reminder && qq_queue_sender(first).is_some())
    {
        return false;
    }
    let partition = |event: &ChatPendingEvent| {
        qq_queue_sender(event).is_some_and(|sender| {
            matches!(sender.remote_contact_type.trim(), "guild" | "private")
        })
    };
    if !partition(first) && !partition(next) {
        return true;
    }
    let (Some(a), Some(b)) = (qq_queue_sender(first), qq_queue_sender(next)) else {
        return false;
    };
    if a.channel_id != b.channel_id || a.remote_contact_id != b.remote_contact_id {
        return false;
    }
    match (a.remote_contact_type.trim(), b.remote_contact_type.trim()) {
        // 同一论坛板块的不同帖子、楼内点名各有独立的回复目标。
        ("guild", "guild") if [a, b].iter().any(|sender| {
            sender.platform_message_id.as_deref().is_some_and(|id| id.starts_with("forum:"))
        }) => false,
        ("guild", "guild") => qq_guild_event_board(first)
            .is_some_and(|board| qq_guild_event_board(next) == Some(board)),
        ("private", "private") => merge_private.is_some_and(|sender| {
            sender.channel_id == a.channel_id && sender.remote_contact_id == a.remote_contact_id
        }),
        _ => false,
    }
}

fn claim_guided_queue_events_for_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Result<Vec<ChatPendingEvent>, String> {
    let trimmed_conversation_id = conversation_id.trim();
    // 外部智能体一次只消费一条引导：一个批次只会把最后一条用户消息交给外部智能体，
    // 合批等于把前面几条悄悄丢掉。判据在拿队列锁之前算——它读的是会话元数据、人格与
    // 联调登记，不进队列锁的临界段，两把锁的持有时序不交叉。
    let external_executor =
        read_conversation_external_binding(state, trimmed_conversation_id).is_some();
    // 在队列锁外读设置。重获锁时若队首已变，旧联系人设置不能授权新联系人合批。
    let private_sender = {
        let slots = lock_conversation_runtime_slots(state)?;
        slots.get(trimmed_conversation_id).and_then(|slot| {
            slot.pending_queue
                .iter()
                .find(|event| !event.held && event.queue_mode != ChatQueueMode::Normal)
                .and_then(qq_queue_sender)
                .filter(|sender| sender.remote_contact_type.trim() == "private")
                .cloned()
        })
    };
    let merge_private = private_sender.filter(|sender| qq_private_merge_enabled(state, sender));
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut claims = lock_conversation_processing_claims(state)?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, trimmed_conversation_id);
    // 提醒与引导同批：队列里只有提醒时也要能取走落历史（单独批，不激活）。
    // 判据只看「有没有可取的事件」：有引导、或有提醒，才进认领。
    let has_guided = slot
        .pending_queue
        .iter()
        .any(|event| event.queue_mode == ChatQueueMode::Guided && !event.held);
    let has_reminder = slot
        .pending_queue
        .iter()
        .any(|event| event.queue_mode == ChatQueueMode::Reminder && !event.held);
    if slot.state != MainSessionState::Idle
        || !(has_guided || has_reminder)
        || claims.contains(trimmed_conversation_id)
        || claims.len() >= cpu_concurrency_limit()
    {
        return Ok(Vec::new());
    }

    claims.insert(trimmed_conversation_id.to_string());
    slot.last_activity_at = now_iso();

    let mut guided_events = Vec::<ChatPendingEvent>::new();
    let mut remaining_queue = std::collections::VecDeque::<ChatPendingEvent>::new();
    // 内置：仅同一可见范围的引导可合批。
    // 外部：只取队头那一条，剩下的引导按原顺序留在队列里——这一轮收尾后会由真实入口
    // （`process_guided_queue_after_round` 之后或空闲触发）再取一条，逐条往下走。
    // 提醒：随同一批引导一起取走（`activate_assistant` 保持 false，靠批次里是否有引导
    // 决定整批是否激活）；没有引导时单独成批落历史。排在计划分界之后的提醒留到下一批，
    // 和其后邮件同理：分界之后的事件必须落到下一批。
    // 计划执行压缩：取到携带分界的引导即截断本批，剩余按原顺序留队——
    // 分界之后的邮件必须落到下一批，否则会被写进分界之前的历史，等于计划没有生效。
    let mut consumed_guided = 0usize;
    let mut plan_barrier_hit = false;
    while let Some(mut event) = slot.pending_queue.pop_front() {
        // A → B → A 时只领第一个 A；不能跳过板块、本机指令或提醒再捞后面的 A。
        if guided_events.first().is_some_and(|first| {
            !qq_guided_batch_compatible(first, &event, merge_private.as_ref())
        }) {
            remaining_queue.push_back(event);
            remaining_queue.append(&mut slot.pending_queue);
            break;
        }
        let take_guided = !plan_barrier_hit
            && !event.held
            && event.queue_mode == ChatQueueMode::Guided
            && (!external_executor || consumed_guided == 0);
        // 只有提醒时也取：外部智能体一批取一条引导时，提醒照常随批（仍不激活）。
        let take_reminder =
            !plan_barrier_hit && !event.held && event.queue_mode == ChatQueueMode::Reminder;
        if take_guided {
            event.activate_assistant = true;
            if let Some(runtime_context) = event.runtime_context.as_mut() {
                runtime_context.dispatch_reason = Some("guided_queue".to_string());
            } else {
                event.runtime_context = Some(runtime_context_new("user_message", "guided_queue"));
            }
            plan_barrier_hit = event
                .runtime_context
                .as_ref()
                .and_then(|context| context.plan_compaction.as_ref())
                .is_some();
            guided_events.push(event);
            consumed_guided += 1;
        } else if take_reminder {
            // activate_assistant 保持 false：同批有引导整批才激活，只有提醒则只落历史。
            guided_events.push(event);
        } else {
            remaining_queue.push_back(event);
        }
    }
    slot.pending_queue = remaining_queue;

    if guided_events.is_empty() {
        claims.remove(trimmed_conversation_id);
        if !slot.pending_queue.iter().any(queue_event_is_pending_work) {
            slot.state = MainSessionState::Idle;
        }
    }
    // 认领即记：队列变了就同步一次，空了且有引导被取走就记空队列。
    let record_key = trimmed_conversation_id.to_string();
    drop(slots);
    drop(claims);
    drop(_dequeue_guard);
    sync_active_dispatch(state, &record_key);

    Ok(guided_events)
}

fn remove_queue_events_by_ids(
    state: &AppState,
    conversation_id: &str,
    event_ids: &[String],
) -> Result<usize, String> {
    if event_ids.is_empty() {
        return Ok(0);
    }
    let id_set = event_ids.iter().map(|item| item.as_str()).collect::<std::collections::HashSet<_>>();
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let Some(slot) = slots.get_mut(conversation_id) else {
        return Ok(0);
    };
    let before = slot.pending_queue.len();
    slot.pending_queue.retain(|event| !id_set.contains(event.id.as_str()));
    let removed = before.saturating_sub(slot.pending_queue.len());
    if removed > 0 {
        slot.last_activity_at = now_iso();
    }
    drop(slots);
    drop(_dequeue_guard);
    if removed > 0 {
        sync_active_dispatch(state, conversation_id);
    }
    Ok(removed)
}

fn conversation_has_guided_queue_events(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id)
        .map(|slot| {
            slot.pending_queue
                .iter()
                .any(|event| event.queue_mode == ChatQueueMode::Guided && !event.held)
        })
        .unwrap_or(false))
}

fn conversation_has_reminder_queue_events(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id)
        .map(|slot| {
            slot.pending_queue
                .iter()
                .any(|event| event.queue_mode == ChatQueueMode::Reminder && !event.held)
        })
        .unwrap_or(false))
}

fn conversation_has_pending_queue_events(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .map(|slot| slot.pending_queue.iter().any(queue_event_is_pending_work))
        .unwrap_or(false))
}

fn conversation_is_idle_for_goal_fallback(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let conversation_id = conversation_id.trim();
    let claims = lock_conversation_processing_claims(state)?;
    if claims.contains(conversation_id) {
        return Ok(false);
    }
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id)
        .map(|slot| {
            slot.state == MainSessionState::Idle
                && !slot.pending_queue.iter().any(queue_event_is_pending_work)
        })
        .unwrap_or(true))
}

fn message_is_goal_continue(message: &ChatMessage) -> bool {
    let role = message.role.trim();
    let speaker_id = message
        .speaker_agent_id
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    let message_kind = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("messageKind"))
        .and_then(Value::as_str)
        .map(str::trim);
    matches!(role, "assistant" | "system")
        && speaker_id == SYSTEM_PERSONA_ID
        && message_kind == Some("goal_continue")
}

fn event_is_goal_continue(event: &ChatPendingEvent) -> bool {
    event.messages.iter().any(message_is_goal_continue)
}

fn goal_continue_is_suppressed(state: &AppState, conversation_id: &str) -> Result<bool, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(false);
    }
    let ids = state
        .goal_continue_suppressed_conversation_ids
        .lock()
        .map_err(|_| "Failed to lock goal continue suppression ids".to_string())?;
    Ok(ids.contains(conversation_id))
}

pub(crate) fn mark_goal_continue_suppressed_by_user_interrupt(
    state: &AppState,
    conversation_id: &str,
    reason: &str,
) -> Result<(), String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(());
    }
    let mut ids = state
        .goal_continue_suppressed_conversation_ids
        .lock()
        .map_err(|_| "Failed to lock goal continue suppression ids".to_string())?;
    let inserted = ids.insert(conversation_id.to_string());
    if inserted {
        runtime_log_info(format!(
            "[聊天] 暂停 任务=用户中断 原因={}",
            reason.trim()
        ));
    }
    Ok(())
}

pub(crate) fn clear_goal_continue_suppression(
    state: &AppState,
    conversation_id: &str,
    reason: &str,
) -> Result<(), String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(());
    }
    let mut ids = state
        .goal_continue_suppressed_conversation_ids
        .lock()
        .map_err(|_| "Failed to lock goal continue suppression ids".to_string())?;
    let removed = ids.remove(conversation_id);
    if removed {
        runtime_log_info(format!(
            "[聊天] 恢复 任务=清除用户中断暂停 原因={}",
            reason.trim()
        ));
    }
    Ok(())
}

fn tool_loop_should_close_for_guided_queue(
    state: Option<&AppState>,
    conversation_id: Option<&str>,
) -> bool {
    // 注意：这里判断的不是“当前轮次是否已经完整结束”，
    // 而是“在一次工具执行完成之后，是否存在待插入的引导消息”。
    // 一旦为 true，当前调度应在这个工具切点收口，并把后续回复让位给引导重启的新轮次。
    // 会话 id 单独传：动态边界下压缩上下文是 None，引导投送不能跟着一起失效。
    let Some(state) = state else {
        return false;
    };
    let Some(conversation_id) = conversation_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    // 频道远端轮只带本轮消息；被下一板块或本机指令截断后，旧问题不会由下一轮接着答。
    if get_conversation_remote_im_activation_sources(state, conversation_id)
        .is_ok_and(|sources| sources.iter().any(is_qq_guild_activation))
    {
        return false;
    }
    conversation_has_guided_queue_events(state, conversation_id).unwrap_or(false)
}

// ==================== 队列管理函数 ====================

/// 调度运行态以内存为准：队列在内存里改，写盘由运行态自己按快照补上。
///
/// 调用方只管改内存、报一个会话 id，不拼 JSON、不碰表、不等磁盘。判据是
/// 「正在跑」或「还有排队」——两者都不成立才删行。
/// 例外：这里故意用原始判空而非「非挂起」判空——只剩挂起时队列行仍须落盘，
/// 否则重启会丢掉挂起条目（挂起不算待处理，但仍是待用户放行的排队行）。
/// 只在进调度与队列变动时调用；
/// 执行过程（流式、工具、整理上下文）一律不碰。
fn sync_active_dispatch(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    let running = match lock_conversation_processing_claims(state) {
        Ok(claims) => claims.contains(conversation_id),
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天调度] 同步调度运行态失败 会话={conversation_id} 错误={err}"
            ));
            return;
        }
    };
    let snapshot = match lock_conversation_runtime_slots(state) {
        Ok(slots) => slots.get(conversation_id).map(|slot| {
            (
                slot.pending_queue.is_empty(),
                serde_json::to_string(&slot.pending_queue).ok(),
            )
        }),
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天调度] 同步调度运行态失败 会话={conversation_id} 错误={err}"
            ));
            return;
        }
    };
    match snapshot {
        Some((empty, Some(json))) if running || !empty => {
            schedule_active_dispatch_persist(state, conversation_id, Some(json))
        }
        _ => schedule_active_dispatch_persist(state, conversation_id, None),
    }
}

/// 向目标会话投递一条 Reminder 事件：只留痕，不激活主助理，也不打断正在跑的轮次。
///
/// 走 ingress 同一入口（与引导同锁同队列）：会话空闲且队列为空时 ingress 直接返回
/// Direct，由调用方按「只落历史」处理；会话在忙或队列非空时入队，等待与引导同批
/// 出队（随引导一起注入）或空闲时单独成批落历史。触发空闲处理靠
/// `trigger_guided_queue_processing`（同一入口同时认领引导与提醒）。
pub(crate) fn enqueue_reminder_message(
    state: &AppState,
    target_conversation_id: &str,
    message: ChatMessage,
) -> Result<(), String> {
    let target_meta =
        conversation_service_v2().get_conversation_meta(state, target_conversation_id)?;
    let mut runtime_context = runtime_context_new("reminder_message", TEAM_NOTICE_KIND);
    runtime_context.request_id = Some(format!("reminder-message-request-{}", Uuid::new_v4()));
    runtime_context.dispatch_id = Some(format!("reminder-message-dispatch-{}", Uuid::new_v4()));
    runtime_context.target_conversation_id = Some(target_conversation_id.to_string());
    runtime_context.root_conversation_id = target_meta
        .root_conversation_id
        .clone()
        .or_else(|| Some(target_conversation_id.to_string()));
    runtime_context.executor_agent_id = Some(target_meta.agent_id.clone());
    runtime_context.dispatch_reason = Some("reminder_queue".to_string());
    let event = ChatPendingEvent {
        id: format!("reminder-message-{}", Uuid::new_v4()),
        conversation_id: target_conversation_id.to_string(),
        created_at: now_iso(),
        created_at_ms: now_unix_ms(),
        source: ChatEventSource::System,
        queue_mode: ChatQueueMode::Reminder,
        held: false,
        messages: vec![message],
        activate_assistant: false,
        assistant_message_id: None,
        session_info: ChatSessionInfo {
            agent_id: target_meta.agent_id.clone(),
        },
        runtime_context: Some(runtime_context),
        sender_info: None,
    };
    let ingress = ingress_chat_event(state, event)?;
    match ingress {
        ChatEventIngress::Direct(event) => {
            // 会话空闲、队列为空：直接落历史，不开轮次。
            // process_claimed_conversation_batch 的 activate_flags 全 false 时只写历史。
            trigger_chat_event_after_ingress(state, ChatEventIngress::Direct(event));
        }
        ChatEventIngress::Queued { .. } => {
            // 会话在忙或队列非空：留队等待。引导同批注入或空闲单独成批落历史。
            trigger_guided_queue_processing(state, target_conversation_id);
        }
    }
    Ok(())
}

pub(crate) fn ingress_chat_event(
    state: &AppState,
    event: ChatPendingEvent,
) -> Result<ChatEventIngress, String> {
    qq_check_chat_ingress(state, &event)?;
    if !event_is_goal_continue(&event) {
        clear_goal_continue_suppression(
            state,
            &event.conversation_id,
            "new_non_goal_event",
        )?;
    }
    // 原子区间：阻塞判定 +（可选）入队，在同一把流程锁内完成。
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut claims = lock_conversation_processing_claims(state)?;
    let mut slots = lock_conversation_runtime_slots(state)?;
    let running_count = claims.len();
    let blocked = {
        let slot = conversation_slot_mut(&mut slots, &event.conversation_id);
        let blocked = slot.state != MainSessionState::Idle
            || slot.pending_queue.iter().any(queue_event_is_pending_work)
            || conversation_running_slot_count(&claims, &event.conversation_id) > 0
            || running_count >= cpu_concurrency_limit();
        slot.last_activity_at = now_iso();
        blocked
    };
    if blocked {
        let event_id = event.id.clone();
        let conversation_id = event.conversation_id.clone();
        let guided_enqueued = event.queue_mode == ChatQueueMode::Guided;
        {
            let slot = conversation_slot_mut(&mut slots, &conversation_id);
            slot.pending_queue.push_back(event);
        }
        drop(slots);
        drop(claims);
        drop(_dequeue_guard);
        if guided_enqueued {
            interrupt_external_round_for_guided_enqueue(state, &conversation_id);
        }
        sync_active_dispatch(state, &conversation_id);
        return Ok(ChatEventIngress::Queued { event_id });
    }
    let conversation_id = event.conversation_id.clone();
    claims.insert(conversation_id.clone());
    drop(slots);
    drop(claims);
    drop(_dequeue_guard);
    // 直接开跑：这一轮已经在跑，队列通常是空的，把这一刻的现场记一行。
    sync_active_dispatch(state, &conversation_id);
    Ok(ChatEventIngress::Direct(event))
}
