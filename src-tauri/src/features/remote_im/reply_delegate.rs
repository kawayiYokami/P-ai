fn lock_remote_im_reply_delegate_runtimes(
    state: &AppState,
) -> Result<
    std::sync::MutexGuard<'_, std::collections::HashMap<String, RemoteImReplyDelegateRuntime>>,
    String,
> {
    match state.remote_im_reply_delegate_runtimes.lock() {
        Ok(runtimes) => Ok(runtimes),
        Err(poisoned) => {
            runtime_log_warn(
                "[远程IM] 运行时锁中毒，已恢复并继续处理当前业务".to_string(),
            );
            Ok(poisoned.into_inner())
        }
    }
}

/// 委托标题里的触发消息摘要：取可见正文，压缩空白并截断，
/// 用于在委托列表里表明「这次应答是针对哪一句话」，避免只显示联系人 UUID。
fn remote_im_reply_delegate_title(contact_id: &str, trigger_message: &ChatMessage) -> String {
    const SNIPPET_CHAR_LIMIT: usize = 24;
    let mut raw = String::new();
    for part in &trigger_message.parts {
        if let MessagePart::Text { text, .. } = part {
            if !raw.is_empty() {
                raw.push(' ');
            }
            raw.push_str(text);
        }
    }
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return format!("远程应答 · {contact_id}");
    }
    let total = compact.chars().count();
    let snippet = compact.chars().take(SNIPPET_CHAR_LIMIT).collect::<String>();
    let ellipsis = if total > SNIPPET_CHAR_LIMIT { "…" } else { "" };
    format!("远程应答 · {snippet}{ellipsis}")
}

fn read_remote_im_reply_delegate_snapshot_messages(
    state: &AppState,
    conversation_id: &str,
    trigger_message: &ChatMessage,
) -> Vec<ChatMessage> {
    let trigger_message_id = trigger_message.id.trim();
    let mut prompt_snapshot_messages = match conversation_service_v2()
        .get_current_compaction_segment_messages_through(state, conversation_id, trigger_message_id)
    {
        Ok(messages) => messages,
        Err(err) => {
            runtime_log_error(format!(
                "[远程IM] 失败 任务=读取启动块，改用触发消息内存快照 原因={}",
                err
            ));
            vec![trigger_message.clone()]
        }
    };
    let trigger_position = prompt_snapshot_messages
        .iter()
        .position(|message| message.id == trigger_message_id);
    if let Some(trigger_position) = trigger_position {
        // 同批后续事件已经先落库时，快照仍必须止于本委托的触发消息。
        prompt_snapshot_messages.truncate(trigger_position.saturating_add(1));
    } else if prompt_snapshot_messages.len() != 1
        || prompt_snapshot_messages.first().map(|message| message.id.as_str())
            != Some(trigger_message_id)
    {
        runtime_log_error(format!(
            "[远程IM] 失败 任务=触发消息不在启动块，改用触发消息内存快照"
        ));
        prompt_snapshot_messages = vec![trigger_message.clone()];
    }
    prompt_snapshot_messages
}

fn remote_im_reply_delegate_resolve_context_window_tokens(
    state: &AppState,
    conversation_id: &str,
    preferred_api_config_id: Option<&str>,
) -> u32 {
    let app_config = match state_read_config_cached(state) {
        Ok(config) => config,
        Err(err) => {
            runtime_log_warn(format!(
                "[库房] 读取配置失败，token 门禁本次不生效，conversation_id={}，原因={}",
                conversation_id, err
            ));
            return 0;
        }
    };
    match resolve_selected_api_config(&app_config, preferred_api_config_id) {
        Some(api) => api.context_window_tokens,
        None => {
            runtime_log_warn(format!(
                "[库房] 未解析到模型上下文窗口，token 门禁本次不生效，conversation_id={}",
                conversation_id
            ));
            0
        }
    }
}

/// 专家取货兜底：冻结快照前进入统一唤醒压缩门禁，满足「超 70% token」或「最后一条助理消息
/// 距今 ≥ 24 小时（上下文缓存失效）」任一条件即就地摘要，压缩边界严格止步于已处理游标；
/// 失败只记日志不阻断委托。返回是否真的压了。
fn remote_im_reply_delegate_compress_if_exceeded(
    state: &AppState,
    contact_id: &str,
    conversation_id: &str,
    trigger_message_id: &str,
    snapshot_messages: &[ChatMessage],
    context_window_tokens: u32,
) -> bool {
    let boundary_message_id = match remote_im_contact_processed_cursor(state, contact_id) {
        Ok(cursor) => cursor,
        Err(err) => {
            runtime_log_error(format!(
                "[库房] 压缩失败，任务=专家取货兜底，conversation_id={}，contact_id={}，error={}",
                conversation_id, contact_id, err
            ));
            return false;
        }
    };
    match conversation_service_v2().remote_im_apply_dynamic_wake_compaction(
        state,
        conversation_id,
        trigger_message_id,
        boundary_message_id.as_deref(),
        RemoteImWakeCompactionMode::FallbackIfDue {
            context_window_tokens,
            snapshot_messages,
        },
    ) {
        Ok(RemoteImDynamicWakeCompactionOutcome::Applied) => {
            runtime_log_info(format!(
                "[库房] 压缩完成，任务=专家取货兜底，conversation_id={}，contact_id={}",
                conversation_id, contact_id
            ));
            true
        }
        Ok(
            RemoteImDynamicWakeCompactionOutcome::SkippedLowFrequency { .. }
            | RemoteImDynamicWakeCompactionOutcome::SkippedBelowThreshold,
        ) => false,
        Err(err) => {
            // 兜底失败不阻断委托：只记日志，按未压缩的上下文继续冻结快照。
            runtime_log_error(format!(
                "[库房] 压缩失败，任务=专家取货兜底，conversation_id={}，contact_id={}，error={}",
                conversation_id, contact_id, err
            ));
            false
        }
    }
}

fn remote_im_reply_delegate_register(
    state: &AppState,
    contact_id: &str,
    conversation_id: &str,
    trigger_message: &ChatMessage,
    session_info: &ChatSessionInfo,
    force_memory_prompt_snapshot: bool,
    dispatch_policy: Option<RemoteImGroupReplyDispatchPolicy>,
) -> Result<String, String> {
    let trigger_message_id = trigger_message.id.trim();
    if trigger_message_id.is_empty() {
        return Err("远程应答委托无法冻结启动快照：触发消息 ID 为空".to_string());
    }
    let mut prompt_snapshot_messages = if force_memory_prompt_snapshot {
        runtime_log_warn(format!(
            "[远程IM] 跳过 任务=读取启动块 原因=唤醒持久化失败"
        ));
        vec![trigger_message.clone()]
    } else {
        read_remote_im_reply_delegate_snapshot_messages(state, conversation_id, trigger_message)
    };
    let root_meta = conversation_service_v2().get_conversation_meta(state, conversation_id)?;
    if !force_memory_prompt_snapshot {
        let context_window_tokens = remote_im_reply_delegate_resolve_context_window_tokens(
            state,
            conversation_id,
            root_meta.preferred_api_config_id.as_deref(),
        );
        if remote_im_reply_delegate_compress_if_exceeded(
            state,
            contact_id,
            conversation_id,
            trigger_message_id,
            &prompt_snapshot_messages,
            context_window_tokens,
        ) {
            prompt_snapshot_messages = read_remote_im_reply_delegate_snapshot_messages(
                state,
                conversation_id,
                trigger_message,
            );
        }
    }
    let delegate = delegate_store_create_delegate(
        &state.data_path,
        &DelegateCreateInput {
            kind: "remote_im_reply".to_string(),
            conversation_id: conversation_id.to_string(),
            parent_delegate_id: None,
            source_agent_id: session_info.agent_id.clone(),
            target_agent_id: session_info.agent_id.clone(),
            title: remote_im_reply_delegate_title(contact_id, trigger_message),
            why: "远程联系人消息触发应答".to_string(),
            goal: "根据冻结上下文回复远程联系人".to_string(),
            todo: "生成并发送远程应答".to_string(),
            prompt: delegate_prompt_from_parts(&[
                "远程联系人消息触发应答",
                "根据冻结上下文回复远程联系人",
                "生成并发送远程应答",
            ]),
            notify_assistant_when_done: false,
            call_stack: Vec::new(),
        },
    )?;
    let delegate_id = delegate.delegate_id.clone();
    if let Err(err) = delegate_runtime_thread_create(
        state,
        &delegate,
        Some(root_meta.preferred_api_config_id.as_deref().unwrap_or_default()),
        None,
        None,
        None,
    ) {
        let _ = delegate_store_update_status(&state.data_path, &delegate_id, DELEGATE_STATUS_FAILED);
        return Err(format!("创建远程应答委托会话失败: {err}"));
    }
    let system_reminder = build_remote_im_reply_delegate_system_reminder(
        state,
        contact_id,
        conversation_id,
        trigger_message,
        &session_info.agent_id,
    );
    let snapshot_trigger_message = prompt_snapshot_messages
        .iter_mut()
        .find(|message| message.id == trigger_message_id)
        .ok_or_else(|| "远程应答委托无法注入系统提醒：冻结上文缺少触发消息".to_string())?;
    remote_im_reply_delegate_prepend_system_reminder(snapshot_trigger_message, system_reminder);
    if let Some(policy) = dispatch_policy {
        remote_im_reply_delegate_prepend_system_reminder(
            snapshot_trigger_message,
            build_remote_im_group_reply_length_reminder(policy.focus, policy.max_chars),
        );
    }
    let runtime = RemoteImReplyDelegateRuntime {
        delegate_id: delegate_id.clone(),
        contact_id: contact_id.to_string(),
        conversation_id: conversation_id.to_string(),
        trigger_message_id: trigger_message_id.to_string(),
        started_at: now_iso(),
        prompt_snapshot_messages,
        guidance_messages: std::collections::VecDeque::new(),
        consumed_guidance_messages: Vec::new(),
        cancelled: false,
        terminal: false,
        session_agent_id: session_info.agent_id.clone(),
        group_reply_focus: dispatch_policy.map(|policy| policy.focus).unwrap_or(false),
        group_reply_max_chars: dispatch_policy.map(|policy| policy.max_chars),
    };
    lock_remote_im_reply_delegate_runtimes(state)?.insert(delegate_id.clone(), runtime);
    // 委托已进入活跃表：立刻让仪表盘知道「应答委托运行中」，不等下一轮轮询。
    remote_im_emit_contact_dashboard_snapshot(state, contact_id);
    Ok(delegate_id)
}

fn remote_im_reply_delegate_prepend_system_reminder(
    trigger_message: &mut ChatMessage,
    system_reminder: String,
) {
    trigger_message.extra_text_blocks.insert(0, system_reminder);
}

fn build_remote_im_reply_delegate_system_reminder(
    state: &AppState,
    contact_id: &str,
    conversation_id: &str,
    trigger_message: &ChatMessage,
    agent_id: &str,
) -> String {
    const PROFILE_MEMORY_LIMIT: usize = 12;
    let profile = remote_im_message_canonical_user_id(trigger_message)
        .and_then(|user_id| {
            let agents = state_read_agents_cached(state).ok()?;
            let agent = agents.iter().find(|agent| agent.id == agent_id)?;
            match build_transient_user_profile_snapshot_block_for_user(
                &state.data_path,
                agent,
                &user_id,
                "",
                PROFILE_MEMORY_LIMIT,
            ) {
                Ok(block) => block,
                Err(err) => {
                    runtime_log_error(format!(
                        "[远程IM] 失败 任务=冻结远程应答系统提醒 原因={}",
                        err
                    ));
                    None
                }
            }
        })
        .unwrap_or_else(|| "（暂无）".to_string());
    let processing_messages = lock_remote_im_reply_delegate_runtimes(state)
        .map(|runtimes| {
            runtimes
                .values()
                .filter(|runtime| {
                    runtime.conversation_id == conversation_id
                        && !runtime.cancelled
                        && !runtime.terminal
                })
                .filter_map(|runtime| {
                    let trigger_message = runtime
                        .prompt_snapshot_messages
                        .iter()
                        .find(|message| message.id == runtime.trigger_message_id)?;
                    let text = Some(render_message_content_for_model(trigger_message))
                        .map(|text| remote_im_secretary_truncate_text(&text, 100))
                        .filter(|text| !text.trim().is_empty())?;
                    let speaker = remote_im_reply_delegate_processing_message_speaker(
                        trigger_message,
                        contact_id,
                    );
                    Some(format!("- [{speaker}]：{text}"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut reminder = format!("<remote_reminder>\n当前联系人画像：\n{profile}");
    if let Some(processing_block) =
        build_remote_im_reply_delegate_processing_reminder(&processing_messages)
    {
        reminder.push_str("\n\n");
        reminder.push_str(&processing_block);
    }
    reminder.push_str("\n</remote_reminder>");
    reminder
}

fn remote_im_reply_delegate_processing_message_speaker(
    message: &ChatMessage,
    fallback: &str,
) -> String {
    remote_im_origin_from_message(message)
        .and_then(|origin| {
            remote_im_origin_string(origin, "sender_name")
                .or_else(|| remote_im_origin_string(origin, "contact_name"))
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn build_remote_im_reply_delegate_processing_reminder(
    processing_messages: &[String],
) -> Option<String> {
    if processing_messages.is_empty() {
        return None;
    }
    Some(format!(
        "[以下消息已经在委托处理中，请不要重复处理]\n\n正在委托子智能体处理消息：\n{}\n\n[以上消息及其之前的消息，以及与该消息相关的话题和焦点，都不要再次回应。请你假装你正在忙于工作，忙里偷闲回答，而不是暴露内部机制。]\n\n如果用户继续询问这件事，只需简短回复仍在处理中，不要重新回答这件事。\n如果用户提出完全无关的新问题，可以正常回答。\n如果无法判断是否完全无关，一律认为有关。\n请你只关注相关被处理消息之后的内容，之前的内容仅作参考，绝对禁止回应。\n\n对用户必须始终表现为同一个正在忙于处理事务的人。",
        processing_messages.join("\n")
    ))
}

fn build_remote_im_assistant_work_ledger(
    state: &AppState,
    contact_id: &str,
    conversation_id: &str,
) -> Result<String, String> {
    let mut runtimes = lock_remote_im_reply_delegate_runtimes(state)?
        .values()
        .filter(|runtime| {
            runtime.contact_id == contact_id
                && runtime.conversation_id == conversation_id
                && !runtime.cancelled
                && !runtime.terminal
        })
        .cloned()
        .collect::<Vec<_>>();
    runtimes.sort_by(|left, right| right.started_at.cmp(&left.started_at));
    let lines = runtimes
        .into_iter()
        .map(|runtime| {
            let task = runtime
                .prompt_snapshot_messages
                .iter()
                .find(|message| message.id == runtime.trigger_message_id)
                .map(render_message_content_for_model)
                .map(|text| remote_im_secretary_truncate_text(&text, 100))
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| "远程联系人消息触发应答".to_string());
            format!(
                "- [运行中] 委托 ID：{}；任务：\"{}\"；开始：{}",
                runtime.delegate_id, task, runtime.started_at
            )
        })
        .collect::<Vec<_>>();
    Ok(if lines.is_empty() {
        "（无）".to_string()
    } else {
        lines.join("\n")
    })
}

/// 远程应答委托的提示词快照：生成前把这一轮里的未物化媒体逐个物化，
/// 这是系统唯一的主动下载入口（失败只在该消息正文后补原因，不中断本轮）。
async fn remote_im_reply_delegate_prompt_messages(
    state: &AppState,
    delegate_id: &str,
) -> Result<Vec<ChatMessage>, String> {
    let (mut messages, contact_id, conversation_id) = {
        let runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
        let runtime = runtimes
            .get(delegate_id)
            .ok_or_else(|| format!("远程应答委托不存在，delegate_id={delegate_id}"))?;
        if runtime.cancelled || runtime.terminal {
            return Err(format!("远程应答委托已结束，delegate_id={delegate_id}"));
        }
        let mut messages = runtime.prompt_snapshot_messages.clone();
        messages.extend(runtime.consumed_guidance_messages.iter().cloned());
        (
            messages,
            runtime.contact_id.clone(),
            runtime.conversation_id.clone(),
        )
    };
    // 物化要下载，必须在运行态锁外进行。
    let storage_subdir = match remote_im_get_contact_by_id(state, &contact_id) {
        Ok(contact) => Some(remote_im_contact_downloads_subdir(&contact)),
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 跳过 任务=定位本轮媒体目录 联系人={} 原因={err}",
                contact_id
            ));
            None
        }
    };
    let failures = remote_media_materialize_message_parts(
        state,
        &conversation_id,
        storage_subdir.as_deref(),
        &mut messages,
    )
    .await;
    // 物化结果回写运行态快照：快照里原本只有 `@remote:`，不回写的话多轮委托每轮都重下一遍。
    remote_im_reply_delegate_apply_materialized_parts(state, delegate_id, &messages);
    if !failures.is_empty() {
        runtime_log_warn(format!(
            "[远程IM] 部分本轮媒体不可用，已在本轮上下文标注 委托={} 数量={} 明细={:?}",
            delegate_id,
            failures.len(),
            failures
        ));
    }
    Ok(messages)
}

/// 把本轮物化后的内容项按消息 id 回写运行态快照。
///
/// 快照里原本只有 `@remote:`，不回写的话多轮委托每一轮都会拿同一批地址重新下载一遍。
/// 只换内容项、按 id 整体替换，不按轮次追加。
fn remote_im_reply_delegate_apply_materialized_parts(
    state: &AppState,
    delegate_id: &str,
    materialized: &[ChatMessage],
) {
    let mut runtimes = match lock_remote_im_reply_delegate_runtimes(state) {
        Ok(runtimes) => runtimes,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 回写物化结果失败 委托={} 原因={err}",
                delegate_id
            ));
            return;
        }
    };
    let Some(runtime) = runtimes.get_mut(delegate_id) else {
        return;
    };
    let mut changed = 0usize;
    for message in runtime.prompt_snapshot_messages.iter_mut() {
        let Some(updated) = materialized
            .iter()
            .find(|candidate| candidate.id == message.id)
        else {
            continue;
        };
        if serde_json::to_value(&message.parts).ok() == serde_json::to_value(&updated.parts).ok() {
            continue;
        }
        message.parts = updated.parts.clone();
        changed += 1;
    }
    if changed > 0 {
        runtime_log_info(format!(
            "[远程IM] 完成 任务=回写物化结果到运行态快照 委托={} 消息数={changed}",
            delegate_id
        ));
    }
}

fn remote_im_reply_delegate_is_active(state: &AppState, delegate_id: &str) -> bool {
    lock_remote_im_reply_delegate_runtimes(state)
        .ok()
        .and_then(|runtimes| runtimes.get(delegate_id).cloned())
        .map(|runtime| !runtime.cancelled && !runtime.terminal)
        .unwrap_or(false)
}

fn remote_im_reply_delegate_enqueue_guidance(
    state: &AppState,
    delegate_id: &str,
    mut message: ChatMessage,
    policy: Option<RemoteImGroupReplyDispatchPolicy>,
) -> Result<(), String> {
    let runtime_snapshot = {
        let runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
        let runtime = runtimes
            .get(delegate_id)
            .ok_or_else(|| format!("远程应答委托不存在，delegate_id={delegate_id}"))?;
        if runtime.cancelled || runtime.terminal {
            return Err(format!("远程应答委托已结束，delegate_id={delegate_id}"));
        }
        (
            runtime.contact_id.clone(),
            runtime.conversation_id.clone(),
            runtime.session_agent_id.clone(),
        )
    };
    let system_reminder = build_remote_im_reply_delegate_system_reminder(
        state,
        &runtime_snapshot.0,
        &runtime_snapshot.1,
        &message,
        &runtime_snapshot.2,
    );
    remote_im_reply_delegate_prepend_system_reminder(&mut message, system_reminder);
    {
        let mut runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
        let runtime = runtimes
            .get_mut(delegate_id)
            .ok_or_else(|| format!("远程应答委托不存在，delegate_id={delegate_id}"))?;
        if runtime.cancelled || runtime.terminal {
            return Err(format!("远程应答委托已结束，delegate_id={delegate_id}"));
        }
        if let Some(policy) = policy {
            runtime.group_reply_focus = policy.focus;
            runtime.group_reply_max_chars = Some(policy.max_chars);
        }
        if let Some(max_chars) = runtime.group_reply_max_chars {
            remote_im_reply_delegate_prepend_system_reminder(
                &mut message,
                build_remote_im_group_reply_length_reminder(
                    runtime.group_reply_focus,
                    max_chars,
                ),
            );
        }
        runtime.guidance_messages.push_back(message.clone());
    }
    Ok(())
}

/// 在同一把锁内消费引导，或在确认队列为空时注销委托。
/// 这样秘书不会在“最后一次读空”和“删除运行态”之间塞入一条永远不会被消费的消息。
fn remote_im_reply_delegate_take_guidance_or_finish(
    state: &AppState,
    delegate_id: &str,
) -> Result<RemoteImReplyDelegateNext, String> {
    let mut runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
    let completed_runtime = {
        let runtime = runtimes
            .get_mut(delegate_id)
            .ok_or_else(|| format!("远程应答委托不存在，delegate_id={delegate_id}"))?;
        if runtime.cancelled || runtime.terminal {
            return Ok(RemoteImReplyDelegateNext::Ended);
        }
        if runtime.guidance_messages.is_empty() {
            runtime.terminal = true;
            Some(runtime.clone())
        } else {
            let messages = runtime.guidance_messages.drain(..).collect::<Vec<_>>();
            runtime.consumed_guidance_messages.extend(messages.iter().cloned());
            return Ok(RemoteImReplyDelegateNext::Guidance(messages));
        }
    };
    if let Some(runtime) = completed_runtime {
        runtimes.remove(delegate_id);
        Ok(RemoteImReplyDelegateNext::Completed(runtime))
    } else {
        Ok(RemoteImReplyDelegateNext::Ended)
    }
}

enum RemoteImReplyDelegateNext {
    Guidance(Vec<ChatMessage>),
    Completed(RemoteImReplyDelegateRuntime),
    Ended,
}

fn remote_im_reply_delegate_active_ids_for_contact(
    state: &AppState,
    contact_id: &str,
) -> Result<Vec<String>, String> {
    let runtimes = lock_remote_im_reply_delegate_runtimes(state)?
        .values()
        .filter(|runtime| runtime.contact_id == contact_id && !runtime.cancelled && !runtime.terminal)
        .cloned()
        .collect::<Vec<_>>();
    for runtime in &runtimes {
        runtime_log_debug(format!(
            "[远程IM] 活跃快照 开始时间={}",
            runtime.started_at
        ));
    }
    Ok(runtimes
        .into_iter()
        .map(|runtime| runtime.delegate_id)
        .collect())
}

fn abort_remote_im_reply_delegates_for_contact(
    state: &AppState,
    contact_id: &str,
    reason: &str,
) -> Result<usize, String> {
    let delegate_ids = match remote_im_reply_delegate_active_ids_for_contact(state, contact_id) {
        Ok(delegate_ids) => delegate_ids,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 闭嘴中止快照读取降级 原因={}",
                err
            ));
            return Ok(0);
        }
    };
    let mut aborted = 0usize;
    for delegate_id in delegate_ids {
        match abort_remote_im_reply_delegate(state, &delegate_id, reason) {
            Ok(true) => aborted += 1,
            Ok(false) => {}
            Err(err) => {
                // runtime 可能已从活跃表移除，但归档/状态回写失败；不能因此中断其余委托的中止。
                runtime_log_warn(format!(
                    "[远程IM] 降级 任务=闭嘴中止 原因={}",
                    err
                ));
                if !remote_im_reply_delegate_is_active(state, &delegate_id) {
                    aborted += 1;
                }
            }
        }
    }
    Ok(aborted)
}

fn remote_im_reply_delegate_finish(
    state: &AppState,
    delegate_id: &str,
    status: &str,
    reason: &str,
) -> Result<bool, String> {
    let runtime = {
        let mut runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
        let Some(runtime) = runtimes.get_mut(delegate_id) else {
            return Ok(false);
        };
        if runtime.terminal {
            return Ok(false);
        }
        runtime.terminal = true;
        let runtime = runtime.clone();
        runtimes.remove(delegate_id);
        runtime
    };
    remote_im_reply_delegate_finalize(state, runtime, status, reason)?;
    Ok(true)
}

fn remote_im_reply_delegate_finalize(
    state: &AppState,
    runtime: RemoteImReplyDelegateRuntime,
    status: &str,
    reason: &str,
) -> Result<(), String> {
    let archived_at = now_iso();
    if let Err(err) = delegate_runtime_thread_archive(state, &runtime.delegate_id, &archived_at) {
        runtime_log_warn(format!(
            "[远程IM] 线程归档降级 原因={}",
            err
        ));
    }
    if let Err(err) = delegate_store_update_status(&state.data_path, &runtime.delegate_id, status) {
        runtime_log_warn(format!(
            "[远程IM] 状态落盘降级 状态={} 原因={}",
            status, err
        ));
    }
    remote_im_request_24h_maintenance_for_conversation(state.clone(), &runtime.conversation_id);
    emit_conversation_delegate_status_updated(
        state,
        &runtime.conversation_id,
        &runtime.delegate_id,
        status,
    );
    runtime_log_info(format!(
        "[远程IM] 应答委托结束 状态={} 原因={}",
        status, reason
    ));
    if let Err(err) = remote_im_reschedule_presence_timeout_after_delegate(
        state,
        &runtime.contact_id,
    ) {
        runtime_log_warn(format!(
            "[远程IM] 降级：应答委托结束后重新计时失败 原因={}",
            err
        ));
    }
    // 委托已从活跃表移除：推一次快照，让前端立刻收起「应答委托运行中」。
    remote_im_emit_contact_dashboard_snapshot(state, &runtime.contact_id);
    Ok(())
}

fn remote_im_reschedule_presence_timeout_after_delegate(
    state: &AppState,
    contact_id: &str,
) -> Result<(), String> {
    if remote_im_contact_is_away(state, contact_id)? {
        return Ok(());
    }
    let contact = state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("远程联系人不存在：{contact_id}"))?;
    remote_im_schedule_presence_timeout(
        state,
        contact_id,
        remote_im_channel_behavior_settings_for_contact(state, &contact).patience_seconds,
    )
}

fn abort_remote_im_reply_delegate(
    state: &AppState,
    delegate_id: &str,
    reason: &str,
) -> Result<bool, String> {
    let runtime = {
        let mut runtimes = lock_remote_im_reply_delegate_runtimes(state)?;
        let Some(runtime) = runtimes.get_mut(delegate_id) else {
            return Ok(false);
        };
        if runtime.terminal {
            return Ok(false);
        }
        runtime.cancelled = true;
        runtime.terminal = true;
        let runtime = runtime.clone();
        runtimes.remove(delegate_id);
        runtime
    };
    // 聊天记录与工具都随同一个身份走：只发结束信号，让那一轮自己收尾，不从外面中止。
    let chat_key = format!(
        "{}::{}::remote_reply_delegate:{}",
        runtime.session_agent_id, runtime.conversation_id, delegate_id
    );
    let stopped_chat = request_stop_inflight_chat_round(
        state,
        &chat_key,
        runtime.conversation_id.as_str(),
    )
    .unwrap_or(false);
    if let Err(err) = remote_im_reply_delegate_finalize(
        state,
        runtime,
        DELEGATE_STATUS_FAILED,
        reason,
    ) {
        runtime_log_warn(format!(
            "[远程IM] 终态归档降级 原因={}",
            err
        ));
    }
    runtime_log_info(format!(
        "[远程IM] 完成 任务=取消 命中在跑轮次={} 原因={}",
        stopped_chat, reason
    ));
    Ok(true)
}

fn remote_im_reply_delegate_mirror_message(
    state: &AppState,
    delegate_id: &str,
    mut message: ChatMessage,
    internal_kind: Option<&str>,
) -> Result<(), String> {
    if let Some(kind) = internal_kind {
        let mut meta = message.provider_meta.take().unwrap_or_else(|| serde_json::json!({}));
        if !meta.is_object() {
            meta = serde_json::json!({});
        }
        if let Some(object) = meta.as_object_mut() {
            object.insert("remote_im_delegate_internal".to_string(), serde_json::json!(true));
            object.insert("remote_im_delegate_internal_kind".to_string(), serde_json::json!(kind));
        }
        message.provider_meta = Some(meta);
    }
    delegate_runtime_thread_conversation_append_if_absent(state, delegate_id, message).map(|_| ())
}

fn remote_im_reply_delegate_mirror_internal_messages(
    state: &AppState,
    delegate_id: &str,
    kind: &str,
    messages: &[ChatMessage],
) -> Result<(), String> {
    for message in messages {
        let mut mirrored = message.clone();
        mirrored.id = format!("remote-im-internal-{}-{}-{}", delegate_id, kind, message.id);
        remote_im_reply_delegate_mirror_message(state, delegate_id, mirrored, Some(kind))?;
    }
    Ok(())
}

fn spawn_remote_im_reply_delegate(
    state: &AppState,
    contact_id: &str,
    conversation_id: &str,
    trigger_message: &ChatMessage,
    session_info: &ChatSessionInfo,
    source: RemoteImActivationSource,
    patience_seconds: u64,
    dynamic_boundary: bool,
    force_memory_prompt_snapshot: bool,
    dispatch_policy: Option<RemoteImGroupReplyDispatchPolicy>,
) -> Result<String, String> {
    let delegate_id = remote_im_reply_delegate_register(
        state,
        contact_id,
        conversation_id,
        trigger_message,
        session_info,
        force_memory_prompt_snapshot,
        dispatch_policy,
    )?;
    // 发起委托时顺手戳一下触发者：失败只记日志，不影响委托。
    {
        let poke_state = state.clone();
        let poke_contact_id = contact_id.to_string();
        let poke_member_id = remote_im_origin_from_message(trigger_message)
            .and_then(|origin| remote_im_origin_string(origin, "sender_id"))
            .unwrap_or("")
            .to_string();
        tauri::async_runtime::spawn(async move {
            if let Err(err) =
                remote_im_poke_contact_member(&poke_state, &poke_contact_id, &poke_member_id).await
            {
                runtime_log_warn(format!("[远程IM] 戳一戳失败，不影响回复 原因={err}"));
            }
        });
    }
    let state_clone = state.clone();
    let delegate_id_for_task = delegate_id.clone();
    let conversation_id = conversation_id.to_string();
    let trigger_message_id = trigger_message.id.clone();
    let session_info = session_info.clone();
    let contact_id_for_task = contact_id.to_string();
    tauri::async_runtime::spawn(async move {
        let permit = match state_clone
            .remote_im_reply_delegate_semaphore
            .clone()
            .acquire_owned()
            .await
        {
            Ok(value) => value,
            Err(_) => {
                runtime_log_error(format!(
                    "[远程IM] 失败 任务=获取并发槽"
                ));
                let _ = remote_im_reply_delegate_finish(
                    &state_clone,
                    &delegate_id_for_task,
                    DELEGATE_STATUS_FAILED,
                    "获取远程应答并发槽失败",
                );
                return;
            }
        };
        if !remote_im_reply_delegate_is_active(&state_clone, &delegate_id_for_task) {
            drop(permit);
            return;
        }
        let channel: tauri::ipc::Channel<AssistantDeltaEvent> =
            tauri::ipc::Channel::new(|_| Ok(()));
        let mut terminal_status = DELEGATE_STATUS_COMPLETED;
        let mut terminal_reason = "远程应答完成";
        loop {
            let prompt_snapshot_messages = match remote_im_reply_delegate_prompt_messages(
                &state_clone,
                &delegate_id_for_task,
            )
            .await
            {
                Ok(messages) => messages,
                Err(err) => {
                    runtime_log_error(format!(
                        "[远程IM] 失败 任务=读取私有提示词快照 原因={}",
                        err
                    ));
                    terminal_status = DELEGATE_STATUS_FAILED;
                    terminal_reason = "读取远程应答上下文失败";
                    break;
                }
            };
            let request = SendChatRequest {
                payload: ChatInputPayload {
                    text: None,
                    display_text: None,
                    parts: None,
                    images: None,
                    audios: None,
                    attachments: None,
                    model: None,
                    extra_text_blocks: None,
                    mentions: None,
                    provider_meta: None,
                },
                session: Some(SessionSelector {
                    api_config_id: None,
                    agent_id: session_info.agent_id.clone(),
                    conversation_id: Some(conversation_id.clone()),
                }),
                speaker_agent_id: None,
                trace_id: Some(format!("remote-reply-{}", delegate_id_for_task)),
                assistant_message_id: Some(Uuid::new_v4().to_string()),
                oldest_queue_created_at: None,
                remote_im_activation_sources: vec![source.clone()],
                runtime_context: Some(RuntimeContext {
                    event_source: Some("remote_im_reply_delegate".to_string()),
                    dispatch_reason: Some("remote_im_reply_delegate".to_string()),
                    bound_remote_im_activation_source: Some(source.clone()),
                    remote_im_reply_delegate_id: Some(delegate_id_for_task.clone()),
                    remote_im_reply_trigger_message_id: Some(trigger_message_id.to_string()),
                    remote_im_reply_prompt_snapshot_messages: Some(prompt_snapshot_messages),
                    remote_im_dynamic_boundary: dynamic_boundary,
                    ..RuntimeContext::default()
                }),
                trigger_only: true,
            };
            match send_chat_message_inner(request, &state_clone, &channel, None).await {
                Ok(_) => {
                    let _ = remote_im_mark_contact_present_and_schedule(
                        &state_clone,
                        &contact_id_for_task,
                        patience_seconds,
                        "远程应答委托已产生模型回答",
                    );
                    runtime_log_info(format!(
                        "[远程IM] 完成一轮"
                    ));
                }
                Err(err) => {
                    runtime_log_error(format!(
                        "[远程IM] 失败 原因={}",
                        err
                    ));
                    terminal_status = DELEGATE_STATUS_FAILED;
                    terminal_reason = "远程应答模型执行失败";
                    break;
                }
            };
            match remote_im_reply_delegate_take_guidance_or_finish(&state_clone, &delegate_id_for_task) {
                Ok(RemoteImReplyDelegateNext::Ended) => break,
                Ok(RemoteImReplyDelegateNext::Completed(runtime)) => {
                    // 正文在每轮产出时就已发出，委托完成这里不再补发。
                    if let Err(err) = remote_im_reply_delegate_finalize(
                        &state_clone,
                        runtime,
                        DELEGATE_STATUS_COMPLETED,
                        "远程应答完成",
                    ) {
                        runtime_log_warn(format!(
                            "[远程IM] 失败 任务=终结 原因={}",
                            err
                        ));
                    }
                    break;
                }
                Ok(RemoteImReplyDelegateNext::Guidance(messages)) => runtime_log_info(format!(
                    "[远程IM] 继续 任务=消费引导 消息数={}",
                    messages.len()
                )),
                Err(err) => {
                    runtime_log_warn(format!(
                        "[远程IM] 跳过 任务=读取引导 原因={}",
                        err
                    ));
                    terminal_status = DELEGATE_STATUS_FAILED;
                    terminal_reason = "读取远程应答引导失败";
                    break;
                }
            }
        }
        drop(permit);
        if let Err(err) = remote_im_reply_delegate_finish(
            &state_clone,
            &delegate_id_for_task,
            terminal_status,
            terminal_reason,
        ) {
            runtime_log_warn(format!(
                "[远程IM] 失败 任务=终结 原因={}",
                err
            ));
        }
        // 委托失败只影响本轮；下一轮巡检由定时器链自己排，不按编号重排。
        if terminal_status == DELEGATE_STATUS_FAILED {
            runtime_log_warn(format!(
                "[远程IM] 降级 任务=委托终结失败 原因={}",
                terminal_reason
            ));
        }
    });
    Ok(delegate_id)
}
