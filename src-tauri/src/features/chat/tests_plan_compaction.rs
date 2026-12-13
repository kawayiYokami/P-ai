    fn send_args(
        role: &str,
        title: &str,
        context: TeamSendContext,
        plan_path: Option<&str>,
    ) -> TeamSendToolArgs {
        TeamSendToolArgs {
            role: role.to_string(),
            title: title.to_string(),
            content: "按计划执行".to_string(),
            issue: 0,
            conversation_id: None,
            context,
            plan_path: plan_path.map(str::to_string),
        }
    }

    fn plan_boundary_message(title: &str, mail_id: &str) -> ChatMessage {
        build_context_fresh_compaction_message(
            title,
            "按计划执行",
            Some("plan/demo.md"),
            mail_id,
        )
    }

    fn plan_flush_event(
        conversation_id: &str,
        mail: ChatMessage,
        boundary: ChatMessage,
    ) -> ChatPendingEvent {
        let mut runtime_context = runtime_context_new("team_message", TEAM_MESSAGE_KIND);
        runtime_context.plan_compaction = Some(boundary);
        ChatPendingEvent {
            id: format!("plan-flush-{}", Uuid::new_v4()),
            conversation_id: conversation_id.to_string(),
            created_at: now_iso(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::Team,
            queue_mode: ChatQueueMode::Guided,
            held: false,
            messages: vec![mail],
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            runtime_context: Some(runtime_context),
            sender_info: None,
        }
    }

    #[test]
    fn team_send_should_reject_plan_path_when_context_keep() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-plan-args");
        recruit_member(&state, &leader.id, "李工");

        let misplaced = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args(
                "李工",
                "执行计划",
                TeamSendContext::Keep,
                Some("plan/demo.md"),
            ),
        )
        .expect_err("context=keep 带 plan_path 必须拒绝");
        assert!(
            misplaced.contains("不支持传入 plan_path") && misplaced.contains("context=fresh"),
            "错误要说明是上下文不匹配：{misplaced}"
        );
    }

    #[test]
    fn team_send_fresh_without_plan_path_should_insert_boundary_without_plan_sections() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-fresh-no-plan");
        let member = recruit_member(&state, &leader.id, "李工");
        let member_conversation_id = member["conversationId"]
            .as_str()
            .expect("member conversation id")
            .to_string();
        // 把目标会话的槽置为运行中，让这封信走排队而不是当场派发，好在队列里核对分界。
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("slots");
            conversation_slot_mut(&mut slots, &member_conversation_id).state =
                MainSessionState::AssistantStreaming;
        }

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args("李工", "整理接口清单", TeamSendContext::Fresh, None),
        )
        .expect("fresh 不带计划文件是合法用法");
        assert_eq!(sent["context"].as_str(), Some("fresh"));
        assert!(
            sent["contextNote"].is_null(),
            "非外部智能体队员没有对端会话可清，回执不该多出清理说明：{sent}"
        );
        assert!(
            sent["planPath"].is_null(),
            "没传计划文件时回执的 planPath 必须是 null：{sent}"
        );

        let boundary = {
            let slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = slots.get(&member_conversation_id).expect("member slot");
            slot.pending_queue
                .iter()
                .find_map(|event| {
                    event
                        .runtime_context
                        .as_ref()
                        .and_then(|context| context.plan_compaction.clone())
                })
                .expect("fresh 必须落分界")
        };
        assert!(
            is_plan_execution_compaction_message(&boundary),
            "分界要能被落盘链路识别"
        );
        let text = boundary
            .parts
            .iter()
            .filter_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>();
        assert!(
            text.contains("全新上下文") && text.contains("整理接口清单"),
            "分界要说明从全新上下文执行并带上这封信：{text}"
        );
        for forbidden in ["计划文件", "active_plans", "plan(action=complete)", "plan_path"] {
            assert!(
                !text.contains(forbidden),
                "不带计划文件的分界里不许出现「{forbidden}」：{text}"
            );
        }
    }

    #[test]
    fn team_send_plan_should_validate_plan_file_without_reading_it() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-plan-file");
        recruit_member(&state, &leader.id, "李工");
        std::fs::create_dir_all(&state.llm_workspace_path).expect("create workspace");

        let non_markdown = state.llm_workspace_path.join("plan-demo.txt");
        std::fs::write(&non_markdown, "计划正文").expect("write non-markdown plan");
        let non_markdown_text = non_markdown.to_string_lossy().to_string();
        let err = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args(
                "李工",
                "执行计划",
                TeamSendContext::Fresh,
                Some(&non_markdown_text),
            ),
        )
        .expect_err("非 .md 计划文件必须拒绝");
        assert!(
            err.contains("Markdown"),
            "错误要点明只接受 Markdown：{err}"
        );

        let missing = state.llm_workspace_path.join("plan-missing.md");
        let missing_text = missing.to_string_lossy().to_string();
        let err = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args(
                "李工",
                "执行计划",
                TeamSendContext::Fresh,
                Some(&missing_text),
            ),
        )
        .expect_err("不存在的计划文件必须拒绝");
        assert!(
            err.contains("plan.path"),
            "错误要指向 plan_path：{err}"
        );
    }

    /// 外部智能体队员的 fresh：先清对端再落本地分界，不再一律拒绝。
    ///
    /// 没有旧续接时只需说明「无需清理」；回执必须把对端结果写出来，不能让人以为做了没做。
    #[test]
    fn team_send_fresh_should_clear_external_cli_member_session() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-plan-external");
        let member = recruit_member(&state, &leader.id, "agent-ext");
        let member_conversation_id = member["conversationId"]
            .as_str()
            .expect("member conversation id")
            .to_string();

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args("worker", "执行计划", TeamSendContext::Fresh, None),
        )
        .expect("外部智能体队员接受 fresh：先清对端再落分界");
        assert_eq!(sent["context"].as_str(), Some("fresh"));
        let note = sent["contextNote"].as_str().unwrap_or_default();
        assert!(
            note.contains("无需清理"),
            "回执要写明对端清理结果：{sent}"
        );

        let binding = read_conversation_external_binding(&state, &member_conversation_id)
            .expect("外部智能体队员仍有绑定");
        assert_eq!(binding.session_id, None);
    }

    /// 对端不支持清理（claude 一类）：仍然投递，但回执必须说清对端历史还在。
    #[test]
    fn team_send_fresh_should_report_peer_history_when_delete_unsupported() {
        let state = team_test_state();
        let mut agents = state_read_agents_cached(&state).expect("read agents");
        let external = agents
            .iter_mut()
            .find(|agent| agent.id == "agent-ext")
            .expect("外部智能体");
        external.external = Some(ExternalAgentSpec {
            backend: "claude".to_string(),
            ..Default::default()
        });
        state_write_agents_cached(&state, &agents).expect("write agents");

        let leader = persist_team_leader(&state, "conversation-team-fresh-unsupported");
        let member = recruit_member(&state, &leader.id, "agent-ext");
        let member_conversation_id = member["conversationId"]
            .as_str()
            .expect("member conversation id")
            .to_string();
        state_update_conversation_metadata_cached(
            &state,
            &member_conversation_id,
            |conversation| {
                conversation.external_agent = Some(ExternalAgentBinding {
                    backend: "claude".to_string(),
                    program: Some("claude".to_string()),
                    cwd: None,
                    session_id: Some("ses-peer-history".to_string()),
                    model: None,
                    thinking_level: None,
                });
                Ok(())
            },
        )
        .expect("bind old external session");

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            send_args("worker", "清上下文", TeamSendContext::Fresh, None),
        )
        .expect("对端不支持清理时仍要投递");
        let note = sent["contextNote"].as_str().unwrap_or_default();
        assert!(
            note.contains("对端不支持清理") && note.contains("对端历史仍在"),
            "回执必须说清没断对端：{sent}"
        );

        let binding = read_conversation_external_binding(&state, &member_conversation_id)
            .expect("仍是外部会话");
        assert_eq!(
            binding.session_id, None,
            "本地续接 id 必须摘掉，下一轮才会新开对端会话"
        );
    }

    #[tokio::test]
    async fn plan_compaction_flush_should_split_block_and_exclude_old_context() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-plan-flush-block", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "旧上下文提问", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "旧上下文回答", &now));
        conversation.updated_at = now.clone();
        conversation.last_user_at = Some(now.clone());
        conversation.last_assistant_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let mail = test_text_message("assistant", "计划邮件正文", &now);
        let boundary = plan_boundary_message("执行计划", &mail.id);
        let event = plan_flush_event(&conversation.id, mail.clone(), boundary.clone());
        let flush_time = now_iso();

        conversation_service_v2()
            .commit_scheduler_history_flush(
                &state,
                &conversation.id,
                &[event],
                vec![vec![(mail.clone(), Vec::new())]],
                &flush_time,
                false,
                true,
            )
            .expect("plan history flush");

        let stored = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read messages")
            .expect("messages exist");
        assert_eq!(stored.len(), 4, "旧两条 + 分界 + 邮件");
        assert!(
            is_plan_execution_compaction_message(&stored[2]),
            "分界必须写在邮件之前"
        );
        assert_eq!(stored[3].id, mail.id);

        let latest_block = message_store::chat_store_read_block_page(&store_paths, None)
            .expect("read block page")
            .expect("latest block exists");
        let first_message_id = latest_block
            .blocks
            .iter()
            .find(|block| block.block_id == latest_block.selected_block_id)
            .map(|block| block.first_message_id.as_str())
            .unwrap_or_default();
        assert_eq!(
            first_message_id, boundary.id,
            "分界必须是新块首条消息"
        );
        assert_eq!(
            latest_block
                .messages
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            vec![boundary.id.as_str(), mail.id.as_str()],
            "新块只含分界与其后的邮件"
        );

        let boundary_index = find_last_context_compaction_index(&stored, DEFAULT_AGENT_ID)
            .expect("prompt boundary");
        assert_eq!(boundary_index, 2);
        let prompt_slice = &stored[boundary_index..];
        assert!(
            prompt_slice
                .iter()
                .all(|message| message.id != stored[0].id && message.id != stored[1].id),
            "提示词切片不得包含分界之前的旧消息"
        );
    }

    #[test]
    fn guided_claim_should_stop_at_plan_boundary_and_keep_queue_order() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-plan-claim-barrier";
        let now = now_iso();
        let conversation = test_chat_conversation(conversation_id, "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush conversation");

        let make_event = |id: &str, boundary: Option<ChatMessage>| {
            let mut runtime_context = runtime_context_new("user_message", "guided_queue");
            runtime_context.plan_compaction = boundary;
            ChatPendingEvent {
                id: id.to_string(),
                conversation_id: conversation_id.to_string(),
                created_at: now.clone(),
                created_at_ms: now_unix_ms(),
                source: ChatEventSource::System,
                queue_mode: ChatQueueMode::Guided,
                held: false,
                messages: vec![test_text_message("user", id, &now)],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: Some(runtime_context),
                sender_info: None,
            }
        };
        let plan_mail = test_text_message("assistant", "计划邮件", &now);
        let boundary = plan_boundary_message("执行计划", &plan_mail.id);
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = conversation_slot_mut(&mut slots, conversation_id);
            slot.pending_queue.push_back(make_event("before", None));
            slot.pending_queue
                .push_back(make_event(&plan_mail.id, Some(boundary)));
            slot.pending_queue.push_back(make_event("after", None));
        }

        let claimed = claim_guided_queue_events_for_conversation(&state, conversation_id)
            .expect("claim guided events");
        assert_eq!(
            claimed
                .iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>(),
            vec!["before", plan_mail.id.as_str()],
            "分界所在事件必须截断本批，且之前的消息照常认领"
        );

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(conversation_id).expect("slot");
        assert_eq!(
            slot.pending_queue
                .iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>(),
            vec!["after"],
            "分界之后的消息按原顺序留在队列里"
        );
    }
