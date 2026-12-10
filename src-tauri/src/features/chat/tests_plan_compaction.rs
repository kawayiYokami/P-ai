    fn plan_send_args(role: &str, title: &str, plan_path: Option<&str>) -> TeamSendToolArgs {
        TeamSendToolArgs {
            role: role.to_string(),
            title: title.to_string(),
            content: "按计划执行".to_string(),
            issue: 0,
            conversation_id: None,
            intent: if plan_path.is_some() {
                TeamSendIntent::Plan
            } else {
                TeamSendIntent::Mail
            },
            plan_path: plan_path.map(str::to_string),
        }
    }

    fn plan_boundary_message(title: &str, mail_id: &str) -> ChatMessage {
        build_plan_execution_compaction_message(title, "按计划执行", "plan/demo.md", mail_id)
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
    fn team_send_plan_should_reject_missing_or_misplaced_plan_path() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-plan-args");
        recruit_member(&state, &leader.id, "李工");

        let mut missing = plan_send_args("李工", "执行计划", Some("unused.md"));
        missing.plan_path = None;
        let missing = builtin_team_send(&state, &team_session_id(&leader.id), missing)
            .expect_err("intent=plan 缺 plan_path 必须拒绝");
        assert!(
            missing.contains("必须提供 plan_path"),
            "错误要指明缺什么：{missing}"
        );

        let mut mail_with_path = plan_send_args("李工", "执行计划", None);
        mail_with_path.plan_path = Some("plan/demo.md".to_string());
        let misplaced = builtin_team_send(
            &state,
            &team_session_id(&leader.id),
            mail_with_path,
        )
        .expect_err("intent=mail 带 plan_path 必须拒绝");
        assert!(
            misplaced.contains("不要传 plan_path"),
            "错误要说明是意图不匹配：{misplaced}"
        );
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
        let err = builtin_team_send(
            &state,
            &team_session_id(&leader.id),
            plan_send_args("李工", "执行计划", Some(&non_markdown_text)),
        )
        .expect_err("非 .md 计划文件必须拒绝");
        assert!(
            err.contains("Markdown"),
            "错误要点明只接受 Markdown：{err}"
        );

        let missing = state.llm_workspace_path.join("plan-missing.md");
        let missing_text = missing.to_string_lossy().to_string();
        let err = builtin_team_send(
            &state,
            &team_session_id(&leader.id),
            plan_send_args("李工", "执行计划", Some(&missing_text)),
        )
        .expect_err("不存在的计划文件必须拒绝");
        assert!(
            err.contains("plan.path"),
            "错误要指向 plan_path：{err}"
        );
    }

    #[test]
    fn team_send_plan_should_reject_external_cli_member() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-plan-external");
        recruit_member(&state, &leader.id, "莫娜");

        let err = builtin_team_send(
            &state,
            &team_session_id(&leader.id),
            plan_send_args("莫娜", "执行计划", Some("plan/demo.md")),
        )
        .expect_err("外部 CLI 队员不接受计划执行压缩");
        assert!(
            err.contains("外部 CLI") && err.contains("计划压缩不适用"),
            "错误要说明外部执行者自管上下文：{err}"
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
