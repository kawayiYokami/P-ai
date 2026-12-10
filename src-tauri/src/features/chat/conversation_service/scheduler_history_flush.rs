impl ConversationServiceV2 {
    fn commit_scheduler_history_flush(
        &self,
        state: &AppState,
        conversation_id: &str,
        events: &[ChatPendingEvent],
        prepared_batches: Vec<Vec<(ChatMessage, Vec<String>)>>,
        history_flush_time: &str,
        should_seed_summary_context: bool,
        has_existing_messages: bool,
    ) -> Result<SchedulerHistoryFlushCommitResult, String> {
        enum SchedulerHistoryFlushOutcome {
            MissingTarget(String),
            Committed(SchedulerHistoryFlushCommitResult),
        }
        let plan_boundary_present = events.iter().any(|event| {
            event
                .runtime_context
                .as_ref()
                .and_then(|context| context.plan_compaction.as_ref())
                .is_some()
        });
        // 全新上下文分界要求目标会话由内置执行器接管上下文。入队到落盘之间人格可能被改成外部 CLI，
        // 此时清 session id 与插分界无法原子完成——宁可整批不投递，也不留半压缩状态。
        if plan_boundary_present
            && read_conversation_external_binding(state, conversation_id).is_some()
        {
            let error = "目标会话已切换为外部 CLI 执行，无法插入全新上下文分界；本批邮件未投递，请改用 context=keep 重新发送。".to_string();
            let event_ids = events
                .iter()
                .map(|event| event.id.clone())
                .collect::<Vec<_>>();
            complete_pending_chat_events_with_error(state, &event_ids, &error)?;
            return Err(error);
        }
        let mut promoted: Option<Conversation> = None;
        let outcome = with_conversation_mutation(
            state,
            conversation_id,
            "commit_scheduler_history_flush",
            || {
                let conversation_meta = match self.get_conversation_meta(state, conversation_id) {
                    Ok(conversation_meta)
                        if self.conversation_meta_is_unarchived_meta_view(&conversation_meta) =>
                    {
                        conversation_meta
                    }
                    _ => {
                        return Ok(SchedulerHistoryFlushOutcome::MissingTarget(format!(
                            "目标会话不存在，conversationId={conversation_id}"
                        )));
                    }
                };
                let was_draft = conversation_meta.is_draft;
                let mut conversation = self.build_conversation_record_from_meta_view(&conversation_meta);
                let remote_im_contacts = state_service_list_remote_im_contacts(state, None)?;
                let mut remote_im_checkpoints = state_service_list_remote_im_contact_checkpoints(state)?;
                let remote_im_runtime_before =
                    serde_json::to_vec(&remote_im_checkpoints).ok();

                let persisted_batch_messages = self.write_scheduler_persisted_message_batch_v2(
                    conversation_id,
                    events,
                    prepared_batches,
                    history_flush_time,
                    should_seed_summary_context,
                    has_existing_messages,
                    conversation_meta.has_context_compaction_message,
                    state,
                    &mut conversation,
                );
                let (event_activate_flags, _activated_contacts) =
                    self.handle_scheduler_remote_im_activations_v2(
                        state,
                        &remote_im_contacts,
                        &mut remote_im_checkpoints,
                        &mut conversation,
                        events,
                        history_flush_time,
                    )?;
                conversation.updated_at = history_flush_time.to_string();
                let (metadata_conversation, (), _) = state_update_conversation_meta_cached_unlocked(
                    state,
                    &conversation.id,
                    |cached| {
                        let mut metadata_snapshot =
                            self.build_conversation_snapshot_from_meta(cached, Vec::new());
                        metadata_snapshot.user_profile_snapshot = conversation.user_profile_snapshot.clone();
                        metadata_snapshot.memory_recall_table = conversation.memory_recall_table.clone();
                        metadata_snapshot.unread_count = conversation.unread_count;
                        metadata_snapshot.updated_at = conversation.updated_at.clone();
                        metadata_snapshot.last_user_at = conversation.last_user_at.clone();
                        metadata_snapshot.last_assistant_at = conversation.last_assistant_at.clone();
                        // 计划执行压缩与普通压缩同口径：压界丢掉拿取历史，MCP 临时名单必须清空。
                        if plan_boundary_present {
                            metadata_snapshot.loaded_mcp_tools = Vec::new();
                        }
                        // 草稿转正：scheduler 批量落盘写入真实消息即清除草稿标记，
                        // 写回存储后后续 emit 的 overview 水位线携带 isDraft=false。
                        // 常规压缩走 persist_compaction_message 独立路径；
                        // 计划执行压缩分界随本批消息一起写入，并在这里清 MCP 名单。
                        if was_draft {
                            metadata_snapshot.is_draft = false;
                        }
                        cached.apply_metadata_fields_from_conversation(&metadata_snapshot);
                        cached.apply_appended_messages(&persisted_batch_messages);
                        Ok(())
                    },
                )?;
                let metadata_snapshot =
                    self.build_conversation_snapshot_from_meta(&metadata_conversation, Vec::new());
                state_upsert_chat_index_conversation_cached(state, &metadata_snapshot)?;
                self.persist_scheduler_flush_appended_messages_v2(
                    state,
                    &metadata_conversation,
                    &persisted_batch_messages,
                    &remote_im_checkpoints,
                    remote_im_runtime_before,
                )?;
                if was_draft && !metadata_snapshot.is_draft {
                    promoted = Some(metadata_snapshot);
                }
                Ok(SchedulerHistoryFlushOutcome::Committed(
                    SchedulerHistoryFlushCommitResult {
                        persisted_batch_messages,
                        event_activate_flags,
                    },
                ))
            },
        )?;
        // 草稿转正后立即创建下一个备用草稿：继承刚转正会话的人格/模型/workspace。
        // 创建失败不阻断消息发送，下次打开草稿入口时按单例查询兜底重建。
        if let Some(promoted_conversation) = promoted {
            match create_next_draft_conversation_inherited(state, &promoted_conversation) {
                Ok(_) => runtime_log_info("[聊天] 完成 任务=scheduler 落盘转正".to_string()),
                Err(err) => runtime_log_warn(format!(
                    "[聊天] 创建备用草稿失败，等待下次打开时重建 原因={err}"
                )),
            }
        }
        // 水位线：会话状态已变更（消息落盘/草稿转正），在 service 层统一收尾处
        // 调用水位线方法推送，调用方无需也不允许手动推送。
        if let Err(err) = emit_unarchived_conversation_overview_item_updated_from_state(
            state,
            conversation_id,
        ) {
            runtime_log_debug(format!(
                "[聊天] 跳过 任务=scheduler 落盘后推送单会话 原因={}",
                err
            ));
        }
        match outcome {
            SchedulerHistoryFlushOutcome::MissingTarget(error) => {
                let event_ids = events
                    .iter()
                    .map(|event| event.id.clone())
                    .collect::<Vec<_>>();
                complete_pending_chat_events_with_error(state, &event_ids, &error)?;
                Err(error)
            }
            SchedulerHistoryFlushOutcome::Committed(result) => {
                // 计划执行压缩：旧计划的 todo 不能带进新上下文。清空失败不阻断本轮消息。
                if plan_boundary_present {
                    if let Err(err) =
                        update_conversation_todos_and_emit(state, conversation_id, Vec::new())
                    {
                        runtime_log_warn(format!(
                            "[聊天] 跳过 任务=计划执行压缩清理todo 会话={} 原因={err}",
                            conversation_id
                        ));
                    }
                }
                Ok(result)
            }
        }
    }

    fn write_scheduler_persisted_message_batch_v2(
        &self,
        conversation_id: &str,
        events: &[ChatPendingEvent],
        prepared_batches: Vec<Vec<(ChatMessage, Vec<String>)>>,
        history_flush_time: &str,
        should_seed_summary_context: bool,
        has_existing_messages: bool,
        has_summary_context: bool,
        state: &AppState,
        conversation: &mut Conversation,
    ) -> Vec<ChatMessage> {
        let mut persisted_batch_messages = Vec::<ChatMessage>::new();
        let has_plan_boundary = events.iter().any(|event| {
            event
                .runtime_context
                .as_ref()
                .and_then(|context| context.plan_compaction.as_ref())
                .is_some()
        });
        if should_seed_summary_context
            && !has_plan_boundary
            && !has_existing_messages
            && conversation.messages.is_empty()
            && !has_summary_context
            && !conversation_is_delegate(conversation)
        {
            let teammate_entries = available_delegable_target_entries(
                &state_read_agents_cached(state).unwrap_or_default(),
                &conversation.agent_id,
            );
            let summary_message = build_initial_summary_context_message(
                Some(&conversation.current_todos),
                None,
                &teammate_entries,
            );
            persisted_batch_messages.push(summary_message.clone());
            conversation.messages.push(summary_message);
        }

        for (event, prepared_messages) in events.iter().zip(prepared_batches.into_iter()) {
            // 分界必须先于本事件的邮件落盘：它是新块首条消息，团队邮件跟在它后面。
            if let Some(boundary) = event
                .runtime_context
                .as_ref()
                .and_then(|context| context.plan_compaction.as_ref())
            {
                let mut boundary_message = boundary.clone();
                boundary_message.created_at = history_flush_time.to_string();
                conversation.last_user_at = Some(history_flush_time.to_string());
                conversation.messages.push(boundary_message.clone());
                persisted_batch_messages.push(boundary_message);
            }
            self.append_scheduler_prepared_messages_to_conversation_v2(
                state,
                conversation,
                conversation_id,
                event,
                prepared_messages,
                history_flush_time,
                &mut persisted_batch_messages,
            );
        }
        persisted_batch_messages
    }

    fn append_scheduler_prepared_messages_to_conversation_v2(
        &self,
        state: &AppState,
        conversation: &mut Conversation,
        _conversation_id: &str,
        _event: &ChatPendingEvent,
        prepared_messages: Vec<(ChatMessage, Vec<String>)>,
        history_flush_time: &str,
        persisted_batch_messages: &mut Vec<ChatMessage>,
    ) {
        for (persisted, recall_ids) in prepared_messages {
            if persisted.role.trim() == "user" && !recall_ids.is_empty() {
                for memory_id in &recall_ids {
                    conversation.memory_recall_table.push(memory_id.clone());
                }
                runtime_log_debug(format!(
                    "[聊天] 会话={} 命中记忆列表={}",
                    conversation.title,
                    persisted
                        .provider_meta
                        .as_ref()
                        .and_then(|meta| meta.get("retrieved_memory_ids"))
                        .and_then(Value::as_array)
                        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
                        .unwrap_or_default().join("、")
                ));
            }
            let persisted_for_event = persisted.clone();
            match persisted.role.trim() {
                "user" => conversation.last_user_at = Some(history_flush_time.to_string()),
                "assistant" => {
                    conversation.last_assistant_at = Some(history_flush_time.to_string())
                }
                _ => {}
            }
            conversation.messages.push(persisted);
            self.increment_conversation_unread_count_if_background(
                state,
                conversation,
                1,
                true,
            );
            persisted_batch_messages.push(persisted_for_event);
        }
    }

    fn handle_scheduler_remote_im_activations_v2(
        &self,
        state: &AppState,
        contacts: &[RemoteImContact],
        checkpoints: &mut Vec<RemoteImContactCheckpoint>,
        conversation: &mut Conversation,
        events: &[ChatPendingEvent],
        history_flush_time: &str,
    ) -> Result<(Vec<bool>, std::collections::HashSet<String>), String> {
        let mut event_activate_flags = Vec::<bool>::with_capacity(events.len());
        let mut activated_contacts_in_batch = std::collections::HashSet::<String>::new();
        for event in events {
            let event_should_activate = if matches!(event.source, ChatEventSource::RemoteIm) {
                remote_im_handle_persisted_event_after_history_flush_runtime(
                    state,
                    contacts,
                    checkpoints,
                    conversation,
                    event,
                    history_flush_time,
                    &mut activated_contacts_in_batch,
                )?
            } else {
                event.activate_assistant
            };
            event_activate_flags.push(event_should_activate);
        }
        Ok((event_activate_flags, activated_contacts_in_batch))
    }

    fn persist_scheduler_flush_appended_messages_v2(
        &self,
        state: &AppState,
        conversation_meta: &message_store::ConversationShardMeta,
        appended_messages: &[ChatMessage],
        checkpoints: &[RemoteImContactCheckpoint],
        remote_im_runtime_before: Option<Vec<u8>>,
    ) -> Result<(), String> {
        let remote_im_runtime_changed =
            remote_im_runtime_before != serde_json::to_vec(checkpoints).ok();
        let paths = message_store::message_store_paths(&state.data_path, conversation_meta.id())?;
        let mut ready_meta = message_store::chat_store_read_meta(&paths)?
            .ok_or_else(|| {
                format!(
                    "历史回灌落盘失败：缺少 ready 消息元数据，conversation_id={}",
                    conversation_meta.id()
                )
            })?;
        ready_meta.apply_metadata_fields_from_meta(conversation_meta);
        ready_meta.apply_appended_messages(appended_messages);
        message_store::chat_store_append_messages_from_meta(
            &paths,
            &ready_meta,
            appended_messages,
        )?;
        // 计划执行压缩的落盘不变量：分界必须是新块首条消息。
        // 若分界被并进旧块，模型仍会看到它之前的对话，等于「看起来压缩了其实没压缩」。
        if let Some(boundary) = appended_messages
            .iter()
            .find(|message| is_plan_execution_compaction_message(message))
        {
            let latest_block = message_store::chat_store_read_block_page(&paths, None)?
                .ok_or_else(|| {
                    format!(
                        "计划执行压缩落盘校验失败：缺少最新块，conversation_id={}",
                        conversation_meta.id()
                    )
                })?;
            let first_message_id = latest_block
                .blocks
                .iter()
                .find(|block| block.block_id == latest_block.selected_block_id)
                .map(|block| block.first_message_id.as_str())
                .unwrap_or_default();
            if first_message_id.trim() != boundary.id.trim() {
                return Err(format!(
                    "计划执行压缩落盘校验失败：分界消息不是新块首条消息，conversation_id={}",
                    conversation_meta.id()
                ));
            }
        }
        self.mark_conversation_metadata_cached_persisted(state, conversation_meta.id())?;
        if remote_im_runtime_changed {
            // 只回写本批次实际变更的 checkpoint，避免用旧快照覆盖并发更新的其他联系人
            let before_checkpoints: std::collections::HashMap<String, RemoteImContactCheckpoint> =
                remote_im_runtime_before
                    .as_deref()
                    .and_then(|bytes| {
                        serde_json::from_slice::<Vec<RemoteImContactCheckpoint>>(bytes).ok()
                    })
                    .map(|list| {
                        list.into_iter()
                            .map(|checkpoint| (checkpoint.contact_id.clone(), checkpoint))
                            .collect()
                    })
                    .unwrap_or_default();
            for checkpoint in checkpoints {
                let unchanged = before_checkpoints
                    .get(&checkpoint.contact_id)
                    .map(|before| {
                        serde_json::to_vec(before).ok() == serde_json::to_vec(checkpoint).ok()
                    })
                    .unwrap_or(false);
                if !unchanged {
                    state_service_set_remote_im_contact_checkpoint(state, checkpoint)?;
                }
            }
        }
        Ok(())
    }

}
