    #[test]
    fn remote_im_upsert_contact_for_inbound_should_keep_new_contact_communication_disabled() {
        let state = remote_im_test_state();
        let input = RemoteImEnqueueInput {
            channel_id: "c1".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "qq".to_string(),
            remote_contact_type: "group".to_string(),
            remote_contact_id: "g1".to_string(),
            remote_contact_name: Some("测试群".to_string()),
            sender_id: "u1".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("m1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: "agent".to_string(),
                conversation_id: Some("conv-1".to_string()),
            },
            payload: ChatInputPayload {
                text: Some("hello".to_string()),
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
        };
        let now = now_iso();
        let contact_id = remote_im_upsert_contact_for_inbound(&state, &input, &now)
            .expect("upsert contact");
        assert_eq!(state_service_list_remote_im_contacts(&state, None)
            .expect("list contacts").len(), 1);
        let contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        assert!(!contact.allow_send);
        assert!(!contact.allow_receive);
        assert_eq!(contact.activation_mode, "never");
        assert!(contact.activation_keywords.is_empty());
        assert_eq!(contact.activation_cooldown_seconds, 0);
        assert_eq!(contact.response_strategy, "smart_judge");

        // 第二次入队应复用同一联系人
        let now2 = now_iso();
        let contact_id_2 = remote_im_upsert_contact_for_inbound(&state, &input, &now2)
            .expect("upsert contact again");
        assert_eq!(contact_id, contact_id_2);
        assert_eq!(state_service_list_remote_im_contacts(&state, None)
            .expect("list contacts").len(), 1);
    }

    #[test]
    fn remote_im_upsert_contact_for_inbound_weixin_defaults_allow_send_files() {
        // 微信渠道为私聊场景（bot 为本人扫码授权账号），新建联系人默认允许发送文件
        let state = remote_im_test_state();
        let input = RemoteImEnqueueInput {
            channel_id: "wx-1".to_string(),
            platform: RemoteImPlatform::WeixinOc,
            im_name: "weixin".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "wxid_user".to_string(),
            remote_contact_name: Some("微信好友".to_string()),
            sender_id: "wxid_user".to_string(),
            sender_name: "微信好友".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("m1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: "agent".to_string(),
                conversation_id: Some("conv-1".to_string()),
            },
            payload: ChatInputPayload {
                text: Some("hello".to_string()),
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
        };
        let now = now_iso();
        let contact_id = remote_im_upsert_contact_for_inbound(&state, &input, &now)
            .expect("upsert weixin contact");
        let contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        assert!(contact.allow_send_files, "微信渠道新建联系人应默认允许发送文件");

        // 非微信渠道仍保持默认关闭
        let state_qq = remote_im_test_state();
        let input_qq = RemoteImEnqueueInput {
            platform: RemoteImPlatform::OnebotV11,
            ..input
        };
        let now_qq = now_iso();
        let contact_id_qq = remote_im_upsert_contact_for_inbound(&state_qq, &input_qq, &now_qq)
            .expect("upsert qq contact");
        let contact_qq = state_service_get_remote_im_contact(&state_qq, &contact_id_qq)
            .expect("read qq contact")
            .expect("contact exists");
        assert!(!contact_qq.allow_send_files, "非微信渠道应保持默认关闭文件发送");
    }

    #[test]
    fn validate_enqueue_input_should_accept_parts_with_attachment_when_receive_files_enabled() {
        let mut config = AppConfig::default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "wx-ch".to_string(),
            name: "微信渠道".to_string(),
            platform: RemoteImPlatform::WeixinOc,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: true,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        });
        let input = RemoteImEnqueueInput {
            channel_id: "wx-ch".to_string(),
            platform: RemoteImPlatform::WeixinOc,
            im_name: "weixin".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "wxid_user".to_string(),
            remote_contact_name: Some("用户 (微信)".to_string()),
            sender_id: "wxid_user".to_string(),
            sender_name: "用户".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("m1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: "agent".to_string(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: None,
                display_text: None,
                parts: Some(vec![ChatIngressPart::Attachment {
                    path: None,
                    bytes_base64: Some("aGVsbG8=".to_string()),
                    mime: "image/jpeg".to_string(),
                    name: "image.jpg".to_string(),
                }]),
                images: None,
                audios: None,
                attachments: None,
                model: None,
                extra_text_blocks: None,
                mentions: None,
                provider_meta: None,
            },
        };
        let validated = validate_enqueue_input(&input, &config)
            .expect("纯图片消息在开启 receive_files 时必须验证通过");
        assert_eq!(validated.parts_image_count, 1);
        assert_eq!(validated.parts_audio_count, 0);
        assert_eq!(validated.parts_attachment_count, 0);
    }

    #[test]
    fn default_group_response_guidance_should_prefer_silence_and_direct_relation() {
        assert_eq!(default_remote_im_contact_response_strategy(), "smart_judge");

        let guidance = default_remote_im_contact_response_guidance();
        assert!(guidance.contains("群的默认状态是沉默"));
        assert!(guidance.contains("`shouldReply` 默认 `false`"));
        assert!(guidance.contains("必要且有变化"));
        assert!(guidance.contains("明确叫到助理的昵称"));
        assert!(guidance.contains("追问助理刚才的回答"));
        assert!(guidance.contains("无论首次还是后续"));
        assert!(guidance.contains("实质相近的问题"));
        assert!(!guidance.contains("有人首次点评、质疑、纠正、评价或反馈"));
    }

    #[test]
    fn assistant_work_ledger_should_only_project_active_remote_reply_delegates() {
        let state = remote_im_test_state();
        let message = |id: &str, text: &str| ChatMessage {
            id: id.to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };
        let active_trigger = message("trigger-active", "查看当前图片内容");
        let completed_trigger = message("trigger-completed", "历史报价是多少");
        let other_contact_trigger = message("trigger-other", "其他联系人任务");
        let mut runtimes = lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock delegate runtimes");
        for (delegate_id, contact_id, trigger, terminal) in [
            ("delegate-active", "contact-a", active_trigger, false),
            ("delegate-completed", "contact-a", completed_trigger, true),
            ("delegate-other", "contact-b", other_contact_trigger, false),
        ] {
            runtimes.insert(
                delegate_id.to_string(),
                RemoteImReplyDelegateRuntime {
                    delegate_id: delegate_id.to_string(),
                    contact_id: contact_id.to_string(),
                    conversation_id: "conversation-a".to_string(),
                    trigger_message_id: trigger.id.clone(),
                    started_at: now_iso(),
                    prompt_snapshot_messages: vec![trigger],
                    guidance_messages: std::collections::VecDeque::new(),
                    consumed_guidance_messages: Vec::new(),
                    cancelled: false,
                    terminal,
                    session_agent_id: "agent-a".to_string(),
                    group_reply_focus: false,
                    group_reply_max_chars: None,
                },
            );
        }
        drop(runtimes);

        let ledger = build_remote_im_assistant_work_ledger(
            &state,
            "contact-a",
            "conversation-a",
        )
        .expect("build ledger");
        assert!(ledger.contains("[运行中]"));
        assert!(ledger.contains("delegate-active"));
        assert!(ledger.contains("查看当前图片内容"));
        assert!(!ledger.contains("delegate-completed"));
        assert!(!ledger.contains("历史报价是多少"));
        assert!(!ledger.contains("delegate-other"));
    }

    #[test]
    fn create_pending_event_should_guide_only_activated_private_messages() {
        let sender = |remote_contact_type: &str| RemoteImMessageSource {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: remote_contact_type.to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "联系人".to_string(),
            sender_id: "sender-a".to_string(),
            sender_name: "联系人".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
        };
        let session_info = || ChatSessionInfo {
            agent_id: DEFAULT_AGENT_ID.to_string(),
        };

        let private_event = create_pending_event(
            "event-private".to_string(),
            "conversation-a".to_string(),
            Vec::new(),
            true,
            session_info(),
            sender("private"),
        );
        let inactive_private_event = create_pending_event(
            "event-private-inactive".to_string(),
            "conversation-a".to_string(),
            Vec::new(),
            false,
            session_info(),
            sender("private"),
        );
        let group_event = create_pending_event(
            "event-group".to_string(),
            "conversation-a".to_string(),
            Vec::new(),
            true,
            session_info(),
            sender("group"),
        );

        assert_eq!(private_event.queue_mode, ChatQueueMode::Guided);
        assert_eq!(inactive_private_event.queue_mode, ChatQueueMode::Normal);
        assert_eq!(group_event.queue_mode, ChatQueueMode::Normal);
    }

    #[test]
    fn resolve_contact_agent_id_should_fall_back_to_assistant_persona_when_binding_is_gone() {
        let mut api = ApiConfig::default();
        api.id = "api-a".to_string();
        api.enable_text = true;
        api.model = "gpt-4o-mini".to_string();
        let config = AppConfig {
            api_configs: vec![api],
            expert_api_config_id: "api-a".to_string(),
            ..AppConfig::default()
        };

        let state = remote_im_test_state();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");

        // 显式绑定的人格存在时原样使用
        let explicit = resolve_contact_agent_id(&state, Some(DEFAULT_AGENT_ID))
            .expect("explicit agent");
        assert_eq!(explicit, DEFAULT_AGENT_ID);

        // 绑定的人格已被删除时回落到助理人格，而不是让这条路由断掉
        let default_agent_id = state_service_get_assistant_agent_id(&state)
            .expect("runtime default persona");
        let fell_back = resolve_contact_agent_id(&state, Some("agent-removed"))
            .expect("missing agent should fall back");
        assert_eq!(fell_back, default_agent_id);

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_channel_log_should_carry_contact_attribution() {
        // 渠道日志收进唯一日志之后，按联系人过滤由「归属字段」承担，
        // 原来的 remote_im_filter_channel_logs_for_contact 已删除，这里只钉归属字段本身。
        let entry = ChannelLogEntry {
            timestamp: chrono::Utc::now(),
            level: "info".to_string(),
            role: None,
            message: "[联系人消息] 收到: contact=甲, preview=hello".to_string(),
            contact_record_id: Some("contact-a".to_string()),
        };
        assert_eq!(entry.contact_record_id.as_deref(), Some("contact-a"));
    }

    #[test]
    fn resolve_conversation_id_should_route_remote_im_to_contact_conversation() {
        let state = remote_im_test_state();
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");
        let conversations = vec![
            Conversation {
                short_id: None,
                questions: Vec::new(),
                question_next_number: 0,
                issues: Vec::new(),
                issue_next_number: 0,
                loaded_mcp_tools: Vec::new(),
                id: "conversation-main".to_string(),
                title: "main".to_string(),
                agent_id: DEFAULT_AGENT_ID.to_string(),
                bound_conversation_id: None,
                parent_conversation_id: None,
                child_conversation_ids: Vec::new(),
                fork_message_cursor: None,
                unread_count: 0,
                conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
                root_conversation_id: None,
                delegate_id: None,
                created_at: now_iso(),
                updated_at: now_iso(),
                last_user_at: None,
                last_assistant_at: None,
                status: "inactive".to_string(),
                user_profile_snapshot: String::new(),
                shell_workspace_path: None,
                shell_workspaces: Vec::new(),
                shell_autonomous_mode: false,
                shell_work_mode: default_shell_work_mode(),
                shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
                shell_recorded_branch: String::new(),
                archived_at: None,
                messages: Vec::new(),
                fast_request_turns: Vec::new(),
                current_todos: Vec::new(),
                memory_recall_table: Vec::new(),
                preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
                cumulative_usage: ConversationCumulativeUsage::default(),
                external_agent: None,
                is_draft: false,
            },
            Conversation {
                short_id: None,
                questions: Vec::new(),
                question_next_number: 0,
                issues: Vec::new(),
                issue_next_number: 0,
                loaded_mcp_tools: Vec::new(),
                id: "conversation-sub".to_string(),
                title: "sub".to_string(),
                agent_id: DEFAULT_AGENT_ID.to_string(),
                bound_conversation_id: None,
                parent_conversation_id: None,
                child_conversation_ids: Vec::new(),
                fork_message_cursor: None,
                unread_count: 0,
                conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
                root_conversation_id: None,
                delegate_id: None,
                created_at: now_iso(),
                updated_at: now_iso(),
                last_user_at: None,
                last_assistant_at: None,
                status: "active".to_string(),
                user_profile_snapshot: String::new(),
                shell_workspace_path: None,
                shell_workspaces: Vec::new(),
                shell_autonomous_mode: false,
                shell_work_mode: default_shell_work_mode(),
                shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
                shell_recorded_branch: String::new(),
                archived_at: None,
                messages: Vec::new(),
                fast_request_turns: Vec::new(),
                current_todos: Vec::new(),
                memory_recall_table: Vec::new(),
                preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
                cumulative_usage: ConversationCumulativeUsage::default(),
                external_agent: None,
                is_draft: false,
            },
        ];
        let input = RemoteImEnqueueInput {
            channel_id: "c1".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "qq".to_string(),
            remote_contact_type: "group".to_string(),
            remote_contact_id: "g1".to_string(),
            remote_contact_name: Some("测试群".to_string()),
            sender_id: "u1".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("m1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some("conversation-sub".to_string()),
            },
            payload: ChatInputPayload {
                text: Some("hello".to_string()),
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
        };

        let mut contact = RemoteImContact {
            id: "contact-1".to_string(),
            channel_id: input.channel_id.clone(),
            platform: input.platform,
            remote_contact_type: input.remote_contact_type.clone(),
            remote_contact_id: input.remote_contact_id.clone(),
            remote_contact_name: input.remote_contact_name.clone().unwrap_or_default(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "never".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: None,
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        for conversation in &conversations {
            state_write_conversation_cached(&state, conversation).expect("write conversation");
        }

        let (_, conversation_id) =
            resolve_contact_session_target(&state, &mut contact)
                .expect("resolve route");

        assert_ne!(conversation_id, "conversation-main");
        assert_eq!(contact.bound_conversation_id.as_deref(), Some(conversation_id.as_str()));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_should_still_route_to_contact_conversation_after_user_switches() {
        let state = remote_im_test_state();
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");
        let conversations = vec![
            Conversation {
                short_id: None,
                questions: Vec::new(),
                question_next_number: 0,
                issues: Vec::new(),
                issue_next_number: 0,
                loaded_mcp_tools: Vec::new(),
                id: "conversation-main".to_string(),
                title: "main".to_string(),
                agent_id: DEFAULT_AGENT_ID.to_string(),
                bound_conversation_id: None,
                parent_conversation_id: None,
                child_conversation_ids: Vec::new(),
                fork_message_cursor: None,
                unread_count: 0,
                conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
                root_conversation_id: None,
                delegate_id: None,
                created_at: now_iso(),
                updated_at: now_iso(),
                last_user_at: None,
                last_assistant_at: None,
                status: "inactive".to_string(),
                user_profile_snapshot: String::new(),
                shell_workspace_path: None,
                shell_workspaces: Vec::new(),
                shell_autonomous_mode: false,
                shell_work_mode: default_shell_work_mode(),
                shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
                shell_recorded_branch: String::new(),
                archived_at: None,
                messages: Vec::new(),
                fast_request_turns: Vec::new(),
                current_todos: Vec::new(),
                memory_recall_table: Vec::new(),
                preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
                cumulative_usage: ConversationCumulativeUsage::default(),
                external_agent: None,
                is_draft: false,
            },
            Conversation {
                short_id: None,
                questions: Vec::new(),
                question_next_number: 0,
                issues: Vec::new(),
                issue_next_number: 0,
                loaded_mcp_tools: Vec::new(),
                id: "conversation-sub".to_string(),
                title: "sub".to_string(),
                agent_id: DEFAULT_AGENT_ID.to_string(),
                bound_conversation_id: None,
                parent_conversation_id: None,
                child_conversation_ids: Vec::new(),
                fork_message_cursor: None,
                unread_count: 0,
                conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
                root_conversation_id: None,
                delegate_id: None,
                created_at: now_iso(),
                updated_at: now_iso(),
                last_user_at: None,
                last_assistant_at: None,
                status: "active".to_string(),
                user_profile_snapshot: String::new(),
                shell_workspace_path: None,
                shell_workspaces: Vec::new(),
                shell_autonomous_mode: false,
                shell_work_mode: default_shell_work_mode(),
                shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
                shell_recorded_branch: String::new(),
                archived_at: None,
                messages: Vec::new(),
                fast_request_turns: Vec::new(),
                current_todos: Vec::new(),
                memory_recall_table: Vec::new(),
                preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
                cumulative_usage: ConversationCumulativeUsage::default(),
                external_agent: None,
                is_draft: false,
            },
        ];
        let input = RemoteImEnqueueInput {
            channel_id: "c1".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "qq".to_string(),
            remote_contact_type: "group".to_string(),
            remote_contact_id: "g1".to_string(),
            remote_contact_name: Some("测试群".to_string()),
            sender_id: "u1".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("m1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some("conversation-sub".to_string()),
            },
            payload: ChatInputPayload {
                text: Some("hello".to_string()),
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
        };

        let mut contact = RemoteImContact {
            id: "contact-1".to_string(),
            channel_id: input.channel_id.clone(),
            platform: input.platform,
            remote_contact_type: input.remote_contact_type.clone(),
            remote_contact_id: input.remote_contact_id.clone(),
            remote_contact_name: input.remote_contact_name.clone().unwrap_or_default(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "never".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: None,
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        for conversation in &conversations {
            state_write_conversation_cached(&state, conversation).expect("write conversation");
        }

        let (_, conversation_id) =
            resolve_contact_session_target(&state, &mut contact)
                .expect("resolve route");

        assert_ne!(conversation_id, "conversation-main");
        assert_eq!(contact.bound_conversation_id.as_deref(), Some(conversation_id.as_str()));
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some("conversation-main")
        );
        assert_eq!(
            conversations
                .iter()
                .find(|item| item.id == "conversation-sub")
                .map(|item| item.status.as_str()),
            Some("active")
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn conversation_has_remote_im_platform_message_should_match_snake_case_origin_meta() {
        let conversation = Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conv-1".to_string(),
            title: "联系人".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "inactive".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: vec![ChatMessage {
                id: "msg-1".to_string(),
                role: "user".to_string(),
                created_at: now_iso(),
                speaker_agent_id: None,
                parts: vec![MessagePart::Text {
                    text: "hello".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "origin": {
                        "kind": "remote_im",
                        "channel_id": "c1",
                        "contact_type": "private",
                        "contact_id": "u1",
                        "platform_message_id": "m1"
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            }],
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        };

        assert!(conversation.messages.iter().any(|message| {
            message_has_remote_im_platform_message(message, "c1", "private", "u1", "m1")
        }));
        assert!(!conversation.messages.iter().any(|message| {
            message_has_remote_im_platform_message(message, "c1", "private", "u1", "m2")
        }));
    }

    #[test]
    fn conversation_has_remote_im_platform_message_should_ignore_legacy_origin_meta() {
        let conversation = Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conv-1".to_string(),
            title: "联系人".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "inactive".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: vec![ChatMessage {
                id: "msg-1".to_string(),
                role: "user".to_string(),
                created_at: now_iso(),
                speaker_agent_id: None,
                parts: vec![MessagePart::Text {
                    text: "hello".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "origin": {
                        "kind": "remote_im",
                        "channelId": "c1",
                        "remoteContactType": "private",
                        "remoteContactId": "u1",
                        "platformMessageId": "m1"
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            }],
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        };

        assert!(!conversation.messages.iter().any(|message| {
            message_has_remote_im_platform_message(message, "c1", "private", "u1", "m1")
        }));
    }

    #[test]
    fn remote_im_set_sender_origin_meta_should_write_snake_case_remote_identity() {
        let input = RemoteImEnqueueInput {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "qq".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-user-1".to_string(),
            remote_contact_name: Some("张三".to_string()),
            sender_id: "remote-user-1".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: Some("https://example.com/avatar.png".to_string()),
            platform_message_id: Some("msg-1".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: String::new(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: Some("hello".to_string()),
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
        };

        let value = remote_im_set_sender_origin_meta(&input, "conversation-1", "record-1");
        let origin = value.get("origin").expect("origin");

        assert_eq!(origin.get("channel_id").and_then(Value::as_str), Some("channel-a"));
        assert_eq!(origin.get("contact_id").and_then(Value::as_str), Some("remote-user-1"));
        assert_eq!(origin.get("contact_record_id").and_then(Value::as_str), Some("record-1"));
        assert_eq!(origin.get("sender_name").and_then(Value::as_str), Some("张三"));
        assert_eq!(origin.get("platform_message_id").and_then(Value::as_str), Some("msg-1"));
        assert!(origin.get("channelId").is_none());
        assert!(origin.get("contactId").is_none());
    }

    #[test]
    fn weixin_oc_parse_media_aes_key_should_accept_base64_encoded_hex_text() {
        let encoded = B64.encode("00112233445566778899aabbccddeeff");
        let decoded = weixin_oc_parse_media_aes_key(&encoded).expect("decode aes key");
        assert_eq!(
            decoded,
            vec![
                0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb,
                0xcc, 0xdd, 0xee, 0xff,
            ]
        );
    }

    #[test]
    fn weixin_oc_decrypt_media_ecb_should_remove_pkcs7_padding() {
        use aes::cipher::{BlockCipherEncrypt, KeyInit};

        let key = vec![
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc,
            0xdd, 0xee, 0xff,
        ];
        let plain = b"wechat-image-bytes".to_vec();
        let pad_len = 16 - (plain.len() % 16);
        let mut padded = plain.clone();
        padded.extend(std::iter::repeat(pad_len as u8).take(pad_len));

        let cipher = aes::Aes128::new_from_slice(&key).expect("create cipher");
        let mut encrypted = padded.clone();
        for chunk in encrypted.chunks_exact_mut(16) {
            let block = <&mut aes::Block>::try_from(chunk).expect("16-byte AES block");
            cipher.encrypt_block(block);
        }

        let decrypted = weixin_oc_decrypt_media_ecb(&encrypted, &key).expect("decrypt");
        assert_eq!(decrypted, plain);
    }

    #[test]
    fn onebot_cq_string_should_extract_group_image_media_refs() {
        let (text, media_refs, embedded_refs) = parse_onebot_cq_string(
            "看看这个[CQ:image,file=https://example.com/a.png,file_id=img-1]图片",
        );
        assert_eq!(text, "看看这个图片");
        assert_eq!(media_refs.len(), 1);
        assert!(embedded_refs.is_empty());
        assert!(matches!(media_refs[0].kind, OnebotInboundMediaKind::Image));
        assert_eq!(media_refs[0].file_ref, "https://example.com/a.png");
        assert_eq!(media_refs[0].file_id.as_deref(), Some("img-1"));
    }

    #[test]
    fn onebot_ordered_segments_should_keep_text_media_text_interleaving() {
        let payload = serde_json::json!([
            { "type": "text", "data": { "text": "文字A" } },
            { "type": "image", "data": { "file": "base64://YWJj", "file_id": "img-1" } },
            { "type": "text", "data": { "text": "文字B" } }
        ]);

        let parsed = parse_onebot_message_array_detail(payload.as_array().expect("array"));

        assert_eq!(parsed.ordered_segments.len(), 3);
        assert!(matches!(&parsed.ordered_segments[0], OnebotParsedSegment::Text(text) if text == "文字A"));
        assert!(matches!(&parsed.ordered_segments[1], OnebotParsedSegment::Media(media)
            if media.file_id.as_deref() == Some("img-1")));
        assert!(matches!(&parsed.ordered_segments[2], OnebotParsedSegment::Text(text) if text == "文字B"));
    }

    #[test]
    fn extract_message_content_should_keep_media_when_message_is_cq_string() {
        let event = serde_json::json!({
            "message": "你好[CQ:image,file=base64://YWJj,file_id=image-2]"
        });
        let (text, media_refs, embedded_refs) = extract_message_content(&event);
        assert_eq!(text, "你好");
        assert_eq!(media_refs.len(), 1);
        assert!(embedded_refs.is_empty());
        assert!(matches!(media_refs[0].kind, OnebotInboundMediaKind::Image));
        assert_eq!(media_refs[0].file_ref, "base64://YWJj");
        assert_eq!(media_refs[0].file_id.as_deref(), Some("image-2"));
    }

    #[test]
    fn onebot_message_array_should_extract_forward_and_reply_refs() {
        let payload = serde_json::json!([
            { "type": "reply", "data": { "id": "123" } },
            { "type": "forward", "data": { "id": "456" } }
        ]);
        let (text, media_refs, embedded_refs) =
            parse_onebot_message_array(payload.as_array().expect("array"));
        assert!(text.is_empty());
        assert!(media_refs.is_empty());
        assert_eq!(embedded_refs.len(), 2);
        assert!(matches!(embedded_refs[0].kind, OnebotEmbeddedRefKind::Reply));
        assert_eq!(embedded_refs[0].id, "123");
        assert!(matches!(embedded_refs[1].kind, OnebotEmbeddedRefKind::Forward));
        assert_eq!(embedded_refs[1].id, "456");
    }

    #[test]
    fn onebot_message_array_should_extract_record_and_video_media_refs() {
        let payload = serde_json::json!([
            { "type": "record", "data": { "url": "https://example.com/a.silk", "file_id": "voice-1" } },
            { "type": "video", "data": { "file": "https://example.com/a.mp4", "file_id": "video-1" } }
        ]);
        let (text, media_refs, embedded_refs) =
            parse_onebot_message_array(payload.as_array().expect("array"));

        assert!(text.is_empty());
        assert!(embedded_refs.is_empty());
        assert_eq!(media_refs.len(), 2);
        assert!(matches!(media_refs[0].kind, OnebotInboundMediaKind::File));
        assert_eq!(media_refs[0].file_ref, "https://example.com/a.silk");
        assert_eq!(media_refs[0].file_id.as_deref(), Some("voice-1"));
        assert_eq!(media_refs[0].mime_hint.as_deref(), Some("audio/x-silk"));
        assert!(matches!(media_refs[1].kind, OnebotInboundMediaKind::File));
        assert_eq!(media_refs[1].file_ref, "https://example.com/a.mp4");
        assert_eq!(media_refs[1].file_id.as_deref(), Some("video-1"));
        assert_eq!(media_refs[1].mime_hint.as_deref(), Some("video/mp4"));
    }

    #[test]
    fn onebot_cq_info_segments_should_render_markdown_quote_blocks() {
        let (text, media_refs, embedded_refs) =
            parse_onebot_cq_string("[CQ:face,id=123][CQ:share,title=文档,url=https://example.com]");

        assert!(media_refs.is_empty());
        assert!(embedded_refs.is_empty());
        assert!(text.contains("> **QQ 表情**"));
        assert!(text.contains("> id: 123"));
        assert!(text.contains("> **链接分享**"));
        assert!(text.contains("> title: 文档"));
        assert!(text.contains("> url: https://example.com"));
    }

    #[test]
    fn onebot_reply_sender_should_use_card_then_nickname_then_id() {
        let with_card = serde_json::json!({
            "sender": {
                "user_id": "10000",
                "nickname": "昵称甲",
                "card": "群名片甲"
            }
        });
        let with_nickname = serde_json::json!({
            "sender": {
                "user_id": "10001",
                "nickname": "昵称乙"
            }
        });
        let with_id = serde_json::json!({
            "sender": {
                "user_id": "10002"
            }
        });

        assert_eq!(
            onebot_resolve_reply_sender_display_name(&with_card).as_deref(),
            Some("群名片甲")
        );
        assert_eq!(
            onebot_resolve_reply_sender_display_name(&with_nickname).as_deref(),
            Some("昵称乙")
        );
        assert_eq!(
            onebot_resolve_reply_sender_display_name(&with_id).as_deref(),
            Some("10002")
        );
    }

    #[test]
    fn onebot_forward_payload_should_prefer_sender_nickname_then_card_then_user_id() {
        let payload = serde_json::json!({
            "messages": [
                {
                    "sender": {
                        "nickname": "昵称甲",
                        "card": "群名片甲",
                        "user_id": "10001"
                    },
                    "message": [{ "type": "text", "data": { "text": "第一条" } }]
                },
                {
                    "sender": {
                        "card": "群名片乙",
                        "user_id": "10002"
                    },
                    "message": [{ "type": "text", "data": { "text": "第二条" } }]
                },
                {
                    "sender": {
                        "user_id": "10003"
                    },
                    "message": [{ "type": "text", "data": { "text": "第三条" } }]
                }
            ]
        });

        let (text, media_refs) = onebot_parse_forward_payload(&payload);

        assert!(media_refs.is_empty());
        assert_eq!(text, "昵称甲：第一条\n群名片乙：第二条\n10003：第三条");
    }

    #[test]
    fn onebot_forward_payload_should_fallback_to_node_name_when_sender_missing() {
        let payload = serde_json::json!({
            "messages": [
                {
                    "data": {
                        "name": "节点名称",
                        "content": [{ "type": "text", "data": { "text": "转发内容" } }]
                    }
                }
            ]
        });

        let (text, media_refs) = onebot_parse_forward_payload(&payload);

        assert!(media_refs.is_empty());
        assert_eq!(text, "节点名称：转发内容");
    }

    fn remote_im_test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("eca-remote-im-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp test root");
        std::fs::create_dir_all(root.join("llm-workspace")).expect("create temp llm workspace");
        AppState {
            app_handle: Arc::new(Mutex::new(None)),
            config_path: root.join("app_config.json"),
            data_path: root.join("config_mark"),
            llm_workspace_path: root.join("llm-workspace"),
            shared_http_client: reqwest::Client::new(),
            terminal_shell: detect_default_terminal_shell(),
            terminal_shell_candidates: detect_terminal_shell_candidates(),
            conversation_lock: Arc::new(ConversationDomainLock::new()),
            memory_lock: Arc::new(Mutex::new(())),
            cached_config: Arc::new(Mutex::new(None)),
            cached_config_mtime: Arc::new(Mutex::new(None)),
            cached_agents: Arc::new(Mutex::new(None)),
            cached_agents_mtime: Arc::new(Mutex::new(None)),
            cached_chat_index: Arc::new(Mutex::new(None)),
            cached_conversation_metadata: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_conversation_field_metadata_ids: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            cached_conversation_mtimes: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_app_data: Arc::new(Mutex::new(None)),
            cached_app_data_signature: Arc::new(Mutex::new(None)),
            cached_app_data_dirty: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_pending: Arc::new(Mutex::new(None)),
            conversation_persist_notify: Arc::new(tokio::sync::Notify::new()),
            conversation_persist_started: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_latest_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            cached_conversation_dirty_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            cached_deleted_conversation_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            app_data_persist_write_lock: Arc::new(Mutex::new(())),
            last_panic_snapshot: Arc::new(Mutex::new(None)),
            inflight_chat_abort_handles: Arc::new(Mutex::new(std::collections::HashMap::new())),
            stopped_request_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            chat_stop_notify: Arc::new(tokio::sync::Notify::new()),
            inflight_completed_tool_history: Arc::new(Mutex::new(std::collections::HashMap::new())),
            terminal_session_roots: Arc::new(Mutex::new(std::collections::HashMap::new())),
            terminal_live_sessions: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            terminal_background_shell_tasks: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            terminal_pending_approvals: Arc::new(Mutex::new(std::collections::HashMap::new())),
            schedule_events: Arc::new(Mutex::new(ScheduleEventStore::default())),
            conversation_runtime_slots: Arc::new(Mutex::new(std::collections::HashMap::new())),
            conversation_processing_claims: Arc::new(Mutex::new(std::collections::HashSet::new())),
            goal_continue_suppressed_conversation_ids: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            pending_chat_result_senders: Arc::new(Mutex::new(std::collections::HashMap::new())),
            pending_chat_delta_channels: Arc::new(Mutex::new(std::collections::HashMap::new())),
            accepted_submit_trace_ids: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            active_chat_view_bindings: Arc::new(Mutex::new(std::collections::HashMap::new())),
            conversation_list_activity_marks: Arc::new(Mutex::new(std::collections::HashMap::new())),
            dequeue_lock: Arc::new(Mutex::new(())),
            timer_scheduler_notify: Arc::new(tokio::sync::Notify::new()),
            delegate_runtime_threads: Arc::new(Mutex::new(std::collections::HashMap::new())),
            delegate_recent_threads: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            provider_streaming_disabled_keys: Arc::new(Mutex::new(std::collections::HashMap::new())),
            provider_system_message_user_fallback_keys: Arc::new(Mutex::new(std::collections::HashSet::new())),
            provider_request_gates: Arc::new(tokio::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            remote_im_contact_runtime_states: Arc::new(Mutex::new(std::collections::HashMap::new())),
            remote_im_reply_delegate_runtimes: Arc::new(Mutex::new(std::collections::HashMap::new())),
            remote_im_reply_delegate_semaphore: Arc::new(tokio::sync::Semaphore::new(8)),
            remote_im_channel_state_write_locks: Arc::new(Mutex::new(std::collections::HashMap::new())),
            hidden_skill_snapshot_cache: Arc::new(Mutex::new(String::new())),
            conversation_project_skills_cache: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            preferred_release_source: Arc::new(Mutex::new("github".to_string())),
            migration_preview_dirs: Arc::new(Mutex::new(std::collections::HashMap::new())),
            delegate_active_ids: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            backend_ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn remote_im_test_png(width: u32, height: u32) -> Vec<u8> {
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            width,
            height,
            image::Rgba([12, 34, 56, 255]),
        ));
        let mut cursor = std::io::Cursor::new(Vec::<u8>::new());
        image
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode png");
        cursor.into_inner()
    }

    #[tokio::test]
    async fn onebot_event_consumer_should_remain_singleton_per_channel() {
        let manager = OnebotV11WsManager::new();
        let state = remote_im_test_state();

        manager
            .start_event_consumer("channel-a".to_string(), state.clone())
            .await
            .expect("start consumer 1");
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(manager.event_consumer_tasks.read().await.len(), 1);
        assert_eq!(manager.event_consumer_stop_senders.read().await.len(), 1);

        manager
            .start_event_consumer("channel-a".to_string(), state)
            .await
            .expect("start consumer 2");
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(manager.event_consumer_tasks.read().await.len(), 1);
        assert_eq!(manager.event_consumer_stop_senders.read().await.len(), 1);

        manager
            .stop_channel("channel-a")
            .await
            .expect("stop channel");
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(manager.event_consumer_tasks.read().await.is_empty());
        assert!(manager.event_consumer_stop_senders.read().await.is_empty());
    }

    #[tokio::test]
    async fn onebot_channel_event_bus_should_exist_before_client_connection() {
        use futures_util::SinkExt as _;

        let manager = OnebotV11WsManager::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temp listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);

        manager
            .start(
                "channel-a".to_string(),
                OnebotV11WsCredentials {
                    ws_host: "127.0.0.1".to_string(),
                    ws_port: port,
                    ws_token: None,
                },
            )
            .await
            .expect("start onebot channel");

        let mut event_rx = manager
            .subscribe_events("channel-a")
            .await
            .expect("event bus should be available before client connects");

        let url = format!("ws://127.0.0.1:{port}");
        let (mut client, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .expect("connect client");
        let event = serde_json::json!({
            "post_type": "message",
            "message_type": "private",
            "user_id": 10001,
            "message_id": 42,
            "message": "hello"
        });
        client
            .send(tokio_tungstenite::tungstenite::Message::Text(
                event.to_string().into(),
            ))
            .await
            .expect("send event");

        let received = tokio::time::timeout(Duration::from_secs(2), event_rx.recv())
            .await
            .expect("event should arrive")
            .expect("event bus open");
        assert_eq!(received.get("message_id").and_then(Value::as_i64), Some(42));

        manager
            .stop_channel("channel-a")
            .await
            .expect("stop onebot channel");
    }

    #[tokio::test]
    async fn onebot_channel_start_should_be_serialized_per_channel() {
        let manager = OnebotV11WsManager::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temp listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);

        let credentials = OnebotV11WsCredentials {
            ws_host: "127.0.0.1".to_string(),
            ws_port: port,
            ws_token: None,
        };
        // 渠道日志读的是进程级全局日志缓冲（按 channel_id 子串过滤），
        // 并行跑的其他测试也用 "channel-a"，会污染本测试的日志计数，
        // 所以这里用进程内唯一的渠道 id 把日志读范围收窄到自己。
        let channel_id = format!("channel-serialized-{}", Uuid::new_v4());
        let first = manager.start(channel_id.clone(), credentials.clone());
        let second = manager.start(channel_id.clone(), credentials);
        let (first_result, second_result) = tokio::join!(first, second);

        first_result.expect("first start should succeed");
        second_result.expect("second start should wait and succeed");
        assert_eq!(manager.channel_tasks.read().await.len(), 1);
        assert_eq!(manager.channel_runtimes.read().await.len(), 1);
        let logs = manager.get_logs(&channel_id).await;
        assert_eq!(
            logs.iter()
                .filter(|entry| entry.message.contains("服务器启动，监听"))
                .count(),
            1
        );
        assert!(
            logs.iter()
                .any(|entry| entry.message.contains("跳过重复启动")),
            "second start should reuse the existing listener"
        );

        manager
            .stop_channel(&channel_id)
            .await
            .expect("stop onebot channel");
    }

    #[tokio::test]
    async fn onebot_stop_channel_should_cancel_bind_retry_without_waiting_for_lifecycle_lock() {
        let manager = OnebotV11WsManager::new();
        let addr = "127.0.0.1:6199".parse().expect("valid onebot addr");
        let runtime = {
            let _guard = manager.port_service.lifecycle_guard("channel-a").await;
            manager.prepare_start_after_stop_at("channel-a", addr).await
        };
        manager
            .port_service
            .set_status_text("channel-a", Some("binding_retry".to_string()))
            .await;

        tokio::time::timeout(Duration::from_secs(1), manager.stop_channel("channel-a"))
            .await
            .expect("stop should not wait for the bind retry timeout")
            .expect("stop channel");

        assert!(runtime.cancel.is_cancelled());
        assert!(manager.channel_runtimes.read().await.is_empty());
    }

    #[tokio::test]
    async fn onebot_channel_should_replace_existing_connection_on_second_handshake() {
        let manager = OnebotV11WsManager::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temp listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);

        manager
            .start(
                "channel-a".to_string(),
                OnebotV11WsCredentials {
                    ws_host: "127.0.0.1".to_string(),
                    ws_port: port,
                    ws_token: None,
                },
            )
            .await
            .expect("start onebot channel");

        let url = format!("ws://127.0.0.1:{port}");
        let (mut first, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .expect("first connection");
        tokio::time::sleep(Duration::from_millis(80)).await;

        let (mut second, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .expect("second connection");
        tokio::time::sleep(Duration::from_millis(120)).await;

        let status = manager.get_connection_status("channel-a").await;
        assert!(status.connected);
        let logs = manager.get_logs("channel-a").await;
        assert!(
            logs.iter()
                .any(|entry| entry.message.contains("新连接已接管旧连接")),
            "second connection should replace the old one"
        );
        assert_eq!(manager.connections.read().await.len(), 1);
        assert_eq!(manager.connection_stop_senders.read().await.len(), 1);
        assert_eq!(manager.channel_runtimes.read().await.len(), 1);

        let _ = first.close(None).await;
        let _ = second.close(None).await;
        tokio::time::sleep(Duration::from_millis(80)).await;
        manager
            .stop_channel("channel-a")
            .await
            .expect("stop onebot channel");
        assert!(manager.channel_runtimes.read().await.is_empty());
    }

    #[tokio::test]
    async fn onebot_stop_channel_should_cancel_active_connection_task() {
        let manager = OnebotV11WsManager::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temp listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);

        manager
            .start(
                "channel-a".to_string(),
                OnebotV11WsCredentials {
                    ws_host: "127.0.0.1".to_string(),
                    ws_port: port,
                    ws_token: None,
                },
            )
            .await
            .expect("start onebot channel");

        let url = format!("ws://127.0.0.1:{port}");
        let (_client, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .expect("connect client");
        tokio::time::sleep(Duration::from_millis(80)).await;

        assert_eq!(manager.connections.read().await.len(), 1);
        assert_eq!(manager.channel_runtimes.read().await.len(), 1);

        manager
            .stop_channel("channel-a")
            .await
            .expect("stop onebot channel");
        tokio::time::sleep(Duration::from_millis(80)).await;

        assert!(manager.connections.read().await.is_empty());
        assert!(manager.connection_stop_senders.read().await.is_empty());
        assert!(manager.channel_runtimes.read().await.is_empty());
    }

    fn remote_im_test_contact(contact_id: &str, conversation_id: &str) -> RemoteImContact {
        RemoteImContact {
            id: contact_id.to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-a".to_string(),
            remote_contact_name: "张三".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "keyword".to_string(),
            activation_keywords: vec!["派".to_string()],
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: Some(conversation_id.to_string()),
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        }
    }

    fn remote_im_test_channel(
        id: &str,
        behavior_settings: RemoteImChannelBehaviorSettings,
    ) -> RemoteImChannelConfig {
        RemoteImChannelConfig {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: true,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings,
        }
    }

    #[test]
    fn remote_image_ingress_should_persist_original_bytes_as_one_canonical_absolute_path() {
        let state = remote_im_test_state();
        let raw = remote_im_test_png(16, 12);
        let contact = remote_im_test_contact("contact-image", "conversation-image");
        let input = RemoteImEnqueueInput {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-a".to_string(),
            remote_contact_name: Some("张三".to_string()),
            sender_id: "remote-a".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("message-image".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: String::new(),
                conversation_id: Some("conversation-image".to_string()),
            },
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
                provider_meta: Some(serde_json::json!({
                    "attachments": [{ "relativePath": "legacy/duplicate.png" }]
                })),
            },
        };
        let images = vec![BinaryPart {
            mime: "image/png".to_string(),
            bytes_base64: B64.encode(&raw),
            saved_path: None,
        }];

        let message = build_chat_message_from_input(
            &state,
            &input,
            "conversation-image",
            &contact,
            &now_iso(),
            "",
            &images,
            &[],
            &[],
        );

        let MessagePart::Attachment { path, mime, .. } = message.parts.first().expect("attachment") else {
            panic!("expected canonical attachment");
        };
        assert_eq!(mime, "image/png");
        assert!(std::path::Path::new(path).is_absolute());
        assert_eq!(std::fs::read(path).expect("read persisted original"), raw);
        assert!(message
            .provider_meta
            .as_ref()
            .and_then(Value::as_object)
            .is_some_and(|meta| !meta.contains_key("attachments")));
        let wire = serde_json::to_string(&message).expect("serialize canonical remote message");
        assert!(!wire.contains("bytesBase64"));
        assert!(!wire.contains("bytes_base64"));
        assert!(!wire.contains("@download:"));
        assert!(!wire.contains("@media:"));
        let prompt_text = render_prompt_user_text_only(&message);
        assert!(prompt_text.contains("[图片#1]\npath: "));
        assert_eq!(prompt_text.matches("path: ").count(), 1);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn weixin_collector_should_keep_order_and_continue_after_bad_media_item() {
        let client = reqwest::Client::new();
        let credentials = WeixinOcCredentials::from_value(&serde_json::json!({}));
        let items = vec![
            WeixinOcMessageItem {
                item_type: Some(1),
                text_item: Some(WeixinOcTextItem {
                    text: Some("前文".to_string()),
                }),
                image_item: None,
                voice_item: None,
                file_item: None,
                video_item: None,
                ref_msg: None,
            },
            WeixinOcMessageItem {
                item_type: Some(2),
                text_item: None,
                image_item: None,
                voice_item: None,
                file_item: None,
                video_item: None,
                ref_msg: None,
            },
            WeixinOcMessageItem {
                item_type: Some(1),
                text_item: Some(WeixinOcTextItem {
                    text: Some("后文".to_string()),
                }),
                image_item: None,
                voice_item: None,
                file_item: None,
                video_item: None,
                ref_msg: None,
            },
        ];

        let collected = weixin_oc_collect_media(&client, &credentials, &items).await;
        let texts = collected
            .parts
            .iter()
            .filter_map(|part| match part {
                ChatIngressPart::Text { text } => Some(text.as_str()),
                ChatIngressPart::Attachment { .. } => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(texts.len(), 3);
        assert_eq!(texts[0], "前文");
        assert!(texts[1].contains("图片元数据缺失"));
        assert_eq!(texts[2], "后文");
    }

    fn remote_im_test_secretary_assistant_context() -> RemoteImConversationAssistantContext {
        RemoteImConversationAssistantContext {
            agent_id: "agent-sales".to_string(),
            agent_name: "售前助理".to_string(),
        }
    }

    fn remote_im_test_agent(agent_id: &str, agent_name: &str) -> AgentProfile {
        AgentProfile {
            short_id: None,
            id: agent_id.to_string(),
            name: agent_name.to_string(),
            system_prompt: String::new(),
            created_at: now_iso(),
            updated_at: now_iso(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: "global".to_string(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        }
    }

    #[test]
    fn remote_im_secretary_current_assistant_context_should_read_from_runtime_slot() {
        let state = remote_im_test_state();
        let assistant = remote_im_test_secretary_assistant_context();

        set_conversation_remote_im_assistant_context(
            &state,
            "conversation-a",
            Some(assistant.clone()),
        )
        .expect("set runtime assistant");

        let resolved = remote_im_secretary_current_assistant_context(&state, "conversation-a")
            .expect("resolve runtime assistant");

        assert_eq!(resolved.agent_id, assistant.agent_id);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_resolve_contact_assistant_context_should_require_bound_agent() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.bound_agent_id = None;

        let err = remote_im_resolve_contact_assistant_context(&state, &contact)
            .expect_err("missing agent should fail");

        assert!(err.contains("未设置应答人格"));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_resolve_contact_assistant_context_should_resolve_agent_name() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());

        let resolved = remote_im_resolve_contact_assistant_context(&state, &contact)
            .expect("resolve assistant context");

        assert_eq!(resolved.agent_id, DEFAULT_AGENT_ID);
        assert_eq!(resolved.agent_name, "主助理");
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_resolve_contact_assistant_context_should_reject_missing_agent_profile() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent("agent-other", "其他助理"), default_user_persona()],
        )
        .expect("write agents");
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());

        let err = remote_im_resolve_contact_assistant_context(&state, &contact)
            .expect_err("missing agent profile should fail");

        assert!(err.contains("路由人格不存在"));
        assert!(err.contains(DEFAULT_AGENT_ID));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn ensure_remote_im_contact_conversation_id_should_seed_initial_summary_context() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let mut contact = remote_im_test_contact("contact-seed", "");
        contact.bound_conversation_id = None;

        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("ensure contact conversation");
        let conversation =
            state_read_conversation_cached(&state, &conversation_id).expect("read conversation");

        assert_eq!(conversation.messages.len(), 1);
        let seeded = &conversation.messages[0];
        assert_eq!(seeded.role, "user");
        let kind = seeded
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("message_meta"))
            .and_then(|meta| meta.get("kind"))
            .and_then(Value::as_str);
        assert_eq!(kind, Some("summary_context_seed"));
        match &seeded.parts[0] {
            MessagePart::Text { text, .. } => assert!(text.contains("这是新会话的初始背景")),
            _ => panic!("expected text message"),
        }
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_inbound_dedup_should_keep_recent_ten_platform_ids_per_channel() {
        let channel_a = format!("channel-a-{}", Uuid::new_v4());
        let channel_b = format!("channel-b-{}", Uuid::new_v4());

        assert!(!remote_im_remember_inbound_platform_message_id(
            &channel_a,
            Some("platform-1"),
        )
        .expect("remember first id"));
        assert!(remote_im_remember_inbound_platform_message_id(
            &channel_a,
            Some("platform-1"),
        )
        .expect("dedup repeated id"));
        assert!(!remote_im_remember_inbound_platform_message_id(
            &channel_b,
            Some("platform-1"),
        )
        .expect("same id in another channel should be accepted"));

        for index in 2..=11 {
            assert!(!remote_im_remember_inbound_platform_message_id(
                &channel_a,
                Some(&format!("platform-{index}")),
            )
            .expect("remember rolling id"));
        }
        assert!(!remote_im_remember_inbound_platform_message_id(
            &channel_a,
            Some("platform-1"),
        )
        .expect("old id should be evicted after ten newer ids"));
        assert!(!remote_im_remember_inbound_platform_message_id(&channel_a, None)
            .expect("missing platform id should not dedup"));
    }

    #[test]
    fn remote_im_collect_secretary_recent_messages_should_keep_last_seven_and_truncate_each_item() {
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "private".to_string();
        contact.remote_contact_id = "contact-42".to_string();
        contact.remote_contact_name = "陈先生".to_string();
        let agents = vec![AgentProfile {
            short_id: None,
            id: "agent-sales".to_string(),
            name: "售前助理".to_string(),
            system_prompt: String::new(),
            created_at: now_iso(),
            updated_at: now_iso(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: "global".to_string(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        }];
        let current_assistant = remote_im_test_secretary_assistant_context();
        let mut messages = Vec::<ChatMessage>::new();
        for idx in 0..8 {
            messages.push(ChatMessage {
                id: format!("msg-{idx}"),
                role: if idx % 2 == 0 { "user".to_string() } else { "assistant".to_string() },
                created_at: now_iso(),
                speaker_agent_id: if idx % 2 == 0 {
                    None
                } else {
                    Some("agent-sales".to_string())
                },
                parts: vec![MessagePart::Text {
                    text: format!("第{}条{}", idx, "很长的内容".repeat(30)),
                    reasoning_content: None,
                }],
                extra_text_blocks: Vec::new(),
                provider_meta: if idx % 2 == 0 {
                    Some(serde_json::json!({
                        "origin": {
                            "kind": "remote_im",
                            "contact_type": "private",
                            "contact_id": "contact-42",
                            "contact_name": "陈先生",
                            "sender_id": "contact-42",
                            "sender_name": "陈先生"
                        }
                    }))
                } else {
                    None
                },
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            });
        }

        let digests = remote_im_collect_secretary_recent_messages(
            &messages,
            7,
            &contact,
            &agents,
            &current_assistant,
        );

        assert_eq!(digests.len(), 7);
        assert_eq!(
            digests.first().map(|item| item.speaker.as_str()),
            Some("售前助理")
        );
        assert!(digests.iter().all(|item| item.text.chars().count() <= 100));
    }

    #[test]
    fn remote_reply_delegate_should_not_inject_busy_reminder_without_processing_messages() {
        let reminder = build_remote_im_reply_delegate_processing_reminder(&[]);

        assert!(reminder.is_none());
    }

    #[test]
    fn remote_reply_delegate_busy_reminder_should_keep_original_sender_name() {
        let message = ChatMessage {
            id: "message-route".to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "帮我规划从上海到杭州的路线".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "origin": {
                    "kind": "remote_im",
                    "contact_type": "group",
                    "contact_id": "group-42",
                    "contact_name": "项目群",
                    "sender_id": "user-7",
                    "sender_name": "用户甲"
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };
        let speaker = remote_im_reply_delegate_processing_message_speaker(&message, "contact-a");
        let line = format!(
            "- [{speaker}]：{}",
            remote_im_secretary_truncate_text(&render_message_content_for_model(&message), 100)
        );
        let reminder = build_remote_im_reply_delegate_processing_reminder(&[line])
            .expect("processing reminder should exist");

        assert!(reminder.contains("- [用户甲]：帮我规划从上海到杭州的路线"));
        assert!(!reminder.contains("- [contact-a]"));
        assert!(reminder.contains("请你假装你正在忙于工作，忙里偷闲回答，而不是暴露内部机制"));
    }

    #[test]
    fn remote_reply_delegate_second_round_should_prepend_reminder_before_metadata() {
        let mut trigger_message = ChatMessage {
            id: "message-weather".to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "今天天气怎么样？".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: vec!["[用户甲] 2026-07-17T10:01".to_string()],
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };

        remote_im_reply_delegate_prepend_system_reminder(
            &mut trigger_message,
            "[以下消息已经在委托处理中，请不要重复处理]".to_string(),
        );

        assert_eq!(
            trigger_message.extra_text_blocks,
            vec![
                "[以下消息已经在委托处理中，请不要重复处理]".to_string(),
                "[用户甲] 2026-07-17T10:01".to_string(),
            ]
        );
        assert_eq!(
            render_message_content_for_model(&trigger_message),
            "今天天气怎么样？"
        );
    }

    #[test]
    fn departure_reflection_delegate_should_bind_contact_conversation_and_owner() {
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        let conversation = Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-a".to_string(),
            title: "群会话".to_string(),
            agent_id: "agent-a".to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        };
        let assistant = RemoteImConversationAssistantContext {
            agent_id: "agent-a".to_string(),
            agent_name: "客服".to_string(),
        };

        let input = remote_im_departure_reflection_delegate_input(
            &contact,
            &conversation,
            &assistant,
        );

        assert_eq!(input.kind, "remote_im_departure_reflection");
        assert_eq!(input.conversation_id, "conversation-a");
        assert_eq!(input.target_agent_id, "agent-a");
        assert!(!input.notify_assistant_when_done);
    }

    #[test]
    fn remote_im_secretary_message_digest_should_include_group_member_identity_and_media_placeholder() {
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-88".to_string();
        contact.remote_contact_name = "项目群".to_string();
        let current_assistant = remote_im_test_secretary_assistant_context();
        let digest = remote_im_secretary_message_digest(&ChatMessage {
            id: "msg-image".to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Image {
                mime: "image/png".to_string(),
                bytes_base64: "abc".to_string(),
                name: None,
                compressed: false,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "origin": {
                    "kind": "remote_im",
                    "contact_type": "group",
                    "contact_id": "group-88",
                    "contact_name": "项目群",
                    "sender_id": "user-7",
                    "sender_name": "张三"
                }
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        }, &contact, &Vec::new(), &current_assistant)
        .expect("digest");

        assert_eq!(digest.speaker, "群友 张三/user-7");
        assert_eq!(digest.text, "[图片]");
    }

    fn remote_im_test_group_user_message(sender_id: &str) -> ChatMessage {
        ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "群消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "origin": {
                    "kind": "remote_im",
                    "channel_id": "channel-a",
                    "contact_type": "group",
                    "contact_id": "group-88",
                    "contact_name": "项目群",
                    "sender_id": sender_id,
                    "sender_name": sender_id
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        }
    }

    #[test]
    fn remote_im_contact_activation_inner_should_preserve_private_response_strategy() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-private", "conversation-private");
        let expected_response_guidance = contact.response_guidance.clone();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let updated = remote_im_update_contact_activation_inner(
            &state,
            RemoteImContactActivationUpdateInput {
                contact_id: "contact-private".to_string(),
                activation_mode: "always".to_string(),
                activation_keywords: Vec::new(),
                mute_keywords: default_remote_im_contact_mute_keywords(),
                unmute_keywords: default_remote_im_contact_unmute_keywords(),
                patience_seconds: default_remote_im_contact_patience_seconds(),
                mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
                activation_cooldown_seconds: 0,
                response_strategy: "smart_judge".to_string(),
                response_guidance: "测试指引".to_string(),
            },
        )
        .expect("update activation");

        assert_eq!(updated.activation_mode, "always");
        assert_eq!(updated.response_strategy, "always_reply");
        assert_eq!(updated.response_guidance, expected_response_guidance);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_blocked_message_prefixes_should_default_and_match_after_whitespace() {
        let defaults = default_remote_im_contact_blocked_message_prefixes();
        assert_eq!(defaults, vec!["#", "/", "%"]);
        assert_eq!(
            remote_im_blocked_inbound_message_prefix(" \n\t# Markdown 标题", &defaults),
            Some("#".to_string())
        );
        assert_eq!(
            remote_im_blocked_inbound_message_prefix("/help", &defaults),
            Some("/".to_string())
        );
        assert_eq!(remote_im_blocked_inbound_message_prefix("正文含 # 标记", &defaults), None);
        assert_eq!(
            remote_im_blocked_inbound_message_prefix("!quiet", &["!".to_string()]),
            Some("!".to_string())
        );
    }

    #[tokio::test]
    async fn remote_im_enqueue_should_discard_default_blocked_prefix_without_creating_contact() {
        let state = remote_im_test_state();
        let channel = RemoteImChannelConfig {
            short_id: None,
            id: "channel-a".to_string(),
            name: "QQ".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: true,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        };
        let config = AppConfig {
            remote_im_channels: vec![channel],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        let input = RemoteImEnqueueInput {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "qq".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "user-a".to_string(),
            remote_contact_name: Some("张三".to_string()),
            sender_id: "user-a".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("message-a".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: String::new(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: Some("  # 不接收的 Markdown 标题".to_string()),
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
        };

        let result = remote_im_enqueue_message_internal(input, &state)
            .await
            .expect("enqueue result");
        assert!(result.event_id.is_empty());
        assert!(result.conversation_id.is_empty());
        assert!(result.contact_id.is_empty());
        assert!(
            state_service_list_remote_im_contacts(&state, None)
                .expect("list contacts")
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn remote_im_group_inbound_should_enter_contact_state_machine_after_persisting() {
        let state = remote_im_test_state();
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel(
                "channel-a",
                RemoteImChannelBehaviorSettings::default(),
            )],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");

        let mut contact = remote_im_test_contact("contact-mention", "");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-mention".to_string();
        contact.remote_contact_name = "点名测试群".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["fairy".to_string()];
        contact.bound_conversation_id = None;
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let result = remote_im_enqueue_message_internal(
            RemoteImEnqueueInput {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-mention".to_string(),
                remote_contact_name: Some("点名测试群".to_string()),
                sender_id: "member-a".to_string(),
                sender_name: "群友".to_string(),
                sender_avatar_url: None,
                platform_message_id: Some("message-mention".to_string()),
                dingtalk_session_webhook: None,
                dingtalk_session_webhook_expired_time: None,
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: String::new(),
                    conversation_id: None,
                },
                payload: ChatInputPayload {
                    text: Some("fairy 在吗".to_string()),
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
            },
            &state,
        )
        .await
        .expect("enqueue group mention");

        assert!(result.activate_assistant);
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let scheduled = lock_remote_im_inspection_schedule_store()
            .next_inspection
            .get(&key)
            .cloned()
            .expect("group inspection scheduled");
        assert_eq!(scheduled.kind, RemoteImGroupReplyTimerKind::Mention);
        assert_eq!(scheduled.event.conversation_id, result.conversation_id);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 群聊入站带着未物化媒体引用时，持久化后必须仍是 `@remote:<地址>`。
    ///
    /// 事故形态：外部化函数把 `@remote:` 当内联 base64 解释，解码失败后写成
    /// `media/legacy-unavailable/<sha>.png` 这种根本不存在的本地文件——地址在入库那一刻就
    /// 永久丢了，前端既出不了草稿也点不出下载，用户看到的是一行「附件不可用」。
    #[tokio::test]
    async fn remote_im_group_inbound_should_keep_remote_media_ref_after_persist() {
        let state = remote_im_test_state();
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel(
                "channel-a",
                RemoteImChannelBehaviorSettings::default(),
            )],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");

        let mut contact = remote_im_test_contact("contact-remote-media", "");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-remote-media".to_string();
        contact.remote_contact_name = "媒体测试群".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["fairy".to_string()];
        contact.bound_conversation_id = None;
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let remote_url = "https://example.com/photo.png";
        let result = remote_im_enqueue_message_internal(
            RemoteImEnqueueInput {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-remote-media".to_string(),
                remote_contact_name: Some("媒体测试群".to_string()),
                sender_id: "member-a".to_string(),
                sender_name: "群友".to_string(),
                sender_avatar_url: None,
                platform_message_id: Some("message-remote-media".to_string()),
                dingtalk_session_webhook: None,
                dingtalk_session_webhook_expired_time: None,
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: String::new(),
                    conversation_id: None,
                },
                payload: ChatInputPayload {
                    text: Some("fairy 看这张图".to_string()),
                    display_text: None,
                    parts: Some(vec![ChatIngressPart::Attachment {
                        path: None,
                        bytes_base64: Some(format!("@remote:{remote_url}")),
                        mime: "image/png".to_string(),
                        name: "照片.png".to_string(),
                    }]),
                    images: None,
                    audios: None,
                    attachments: None,
                    model: None,
                    extra_text_blocks: None,
                    mentions: None,
                    provider_meta: None,
                },
            },
            &state,
        )
        .await
        .expect("enqueue group media");

        assert!(
            !result.conversation_id.is_empty(),
            "群聊入站必须落到会话里，结果={result:?}"
        );
        let messages = conversation_service_v2()
            .get_raw_recent_messages(&state, &result.conversation_id, 10)
            .expect("read recent messages");
        let stored_image = messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .find_map(|part| match part {
                MessagePart::Image { bytes_base64, .. } => Some(bytes_base64.clone()),
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!("持久化后必须仍有一个图片内容项，实际消息={messages:?}")
            });
        assert_eq!(
            stored_image,
            format!("@remote:{remote_url}"),
            "未物化引用必须在持久化后原样留着，不许换成任何本地路径"
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn remote_im_private_inbound_should_enqueue_guided_message_without_keyword() {
        let state = remote_im_test_state();
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel(
                "channel-a",
                RemoteImChannelBehaviorSettings::default(),
            )],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");

        let mut contact = remote_im_test_contact("contact-private-guided", "");
        contact.remote_contact_type = "private".to_string();
        contact.remote_contact_id = "remote-private-guided".to_string();
        contact.remote_contact_name = "测试联系人".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["派".to_string()];
        contact.bound_conversation_id = None;
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("ensure private conversation");
        flush_pending_persists_blocking(&state).expect("flush private conversation");
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        set_conversation_runtime_state_and_emit(
            &state,
            &conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark conversation busy");

        let result = remote_im_enqueue_message_internal(
            RemoteImEnqueueInput {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "private".to_string(),
                remote_contact_id: "remote-private-guided".to_string(),
                remote_contact_name: Some("测试联系人".to_string()),
                sender_id: "remote-private-guided".to_string(),
                sender_name: "测试联系人".to_string(),
                sender_avatar_url: None,
                platform_message_id: Some(format!("message-{}", Uuid::new_v4())),
                dingtalk_session_webhook: None,
                dingtalk_session_webhook_expired_time: None,
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: String::new(),
                    conversation_id: None,
                },
                payload: ChatInputPayload {
                    text: Some("普通私聊消息".to_string()),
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
            },
            &state,
        )
        .await
        .expect("enqueue private message");

        assert!(result.activate_assistant);
        assert_eq!(result.conversation_id, conversation_id);
        let queue = get_queue_snapshot(&state).expect("read queue");
        let queued = queue
            .iter()
            .find(|event| event.id == result.event_id)
            .expect("guided private event should be queued");
        assert_eq!(queued.queue_mode, ChatQueueMode::Guided);
        assert_eq!(queued.message_text, "普通私聊消息");
        let recent_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &conversation_id, 8)
            .expect("read recent messages");
        assert!(!recent_messages.iter().any(|message| {
            message.parts.iter().any(|part| match part {
                MessagePart::Text { text, .. } => text == "普通私聊消息",
                _ => false,
            })
        }));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn legacy_contact_prefix_update_should_not_override_channel_behavior() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-prefixes", "conversation-prefixes");
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let updated = remote_im_update_contact_blocked_message_prefixes_inner(
            &state,
            RemoteImContactBlockedMessagePrefixesUpdateInput {
                contact_id: "contact-prefixes".to_string(),
                blocked_message_prefixes: vec!["! @".to_string(), " ! ".to_string(), "".to_string()],
            },
        )
        .expect("legacy prefix update should be tolerated");
        assert_eq!(
            updated.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );

        let restored = state_service_get_remote_im_contact(&state, "contact-prefixes")
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(
            restored.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );

        let cleared = remote_im_update_contact_blocked_message_prefixes_inner(
            &state,
            RemoteImContactBlockedMessagePrefixesUpdateInput {
                contact_id: "contact-prefixes".to_string(),
                blocked_message_prefixes: Vec::new(),
            },
        )
        .expect("legacy prefix clear should be tolerated");
        assert_eq!(
            cleared.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_contact_without_blocked_message_prefixes_should_use_defaults() {
        let contact = remote_im_test_contact("contact-legacy", "conversation-legacy");
        let mut value = serde_json::to_value(contact).expect("serialize contact");
        value
            .as_object_mut()
            .expect("contact json object")
            .remove("blockedMessagePrefixes");

        let restored: RemoteImContact = serde_json::from_value(value).expect("deserialize contact");
        assert_eq!(
            restored.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );
    }

    #[test]
    fn remote_im_legacy_contact_and_checkpoint_should_default_group_reply_fields() {
        let contact = remote_im_test_contact("contact-legacy-pacing", "conversation-legacy-pacing");
        let mut value = serde_json::to_value(contact).expect("serialize contact");
        value
            .as_object_mut()
            .expect("contact json object")
            .remove("groupReplyPacing");
        let restored: RemoteImContact = serde_json::from_value(value).expect("deserialize contact");
        assert_eq!(restored.group_reply_pacing, RemoteImGroupReplyPacing::default());

        let checkpoint: RemoteImContactCheckpoint = serde_json::from_value(serde_json::json!({
            "contactId": "contact-legacy-pacing"
        }))
        .expect("deserialize checkpoint");
        assert_eq!(checkpoint.energy, None);
        assert_eq!(checkpoint.energy_updated_at, None);
        assert_eq!(checkpoint.last_success_reply_at, None);
        assert_eq!(checkpoint.atomic_revision, 0);
        assert!(checkpoint.group_reply_delivery.is_none());
    }

    #[test]
    fn remote_im_contact_with_legacy_null_fields_should_read_with_defaults() {
        // 旧版迁移会把 Option 字段（如 groupReplyPacing）以 null 写入 config_json；
        // 当前结构这些字段已是非 Option + serde(default)，读取端应把顶层 null 键视为缺失。
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-legacy-null", "conversation-legacy-null");
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        // 直接把 DB 里的 config_json 改成旧版形态：顶层若干字段为 null
        let conn = state_db_open(&state.data_path).expect("open state db");
        let mut stmt = conn
            .prepare("SELECT config_json FROM remote_im_contacts WHERE id=?1")
            .expect("prepare select");
        let raw: String = stmt
            .query_row(rusqlite::params!["contact-legacy-null"], |row| row.get(0))
            .expect("read config_json");
        let mut value = serde_json::from_str::<serde_json::Value>(&raw).expect("parse config_json");
        if let Some(obj) = value.as_object_mut() {
            obj.insert("groupReplyPacing".to_string(), serde_json::Value::Null);
            obj.insert("lastActivatedAt".to_string(), serde_json::Value::Null);
            // 顺带覆盖一个已删除字段，确认 serde 忽略未知键仍生效
            obj.insert("boundDepartmentId".to_string(), serde_json::Value::String("legacy-dept".to_string()));
        }
        let dirty = serde_json::to_string(&value).expect("serialize dirty config");
        conn.execute(
            "UPDATE remote_im_contacts SET config_json=?1 WHERE id=?2",
            rusqlite::params![dirty, "contact-legacy-null"],
        )
        .expect("write dirty config_json");

        let restored = state_service_get_remote_im_contact(&state, "contact-legacy-null")
            .expect("read contact should tolerate legacy null fields")
            .expect("contact exists");
        assert_eq!(restored.id, "contact-legacy-null");
        assert_eq!(restored.group_reply_pacing, RemoteImGroupReplyPacing::default());
        assert_eq!(restored.last_activated_at, None);
    }

    #[test]
    fn remote_im_checkpoint_with_legacy_null_fields_should_read_with_defaults() {
        // checkpoint_json 与 config_json 同样存在旧版 Option 字段被写成 null 的迁移遗留；
        // 读取端走同一个 null 键剔除路径，保证未来字段重构（Option → 非 Option）不炸。
        let state = remote_im_test_state();
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: "contact-ckpt".to_string(),
                latest_seen_message_id: Some("m-1".to_string()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write checkpoint");

        let conn = state_db_open(&state.data_path).expect("open state db");
        let raw: String = conn
            .query_row(
                "SELECT checkpoint_json FROM remote_im_contact_checkpoints WHERE contact_id=?1",
                rusqlite::params!["contact-ckpt"],
                |row| row.get(0),
            )
            .expect("read checkpoint_json");
        let mut value = serde_json::from_str::<serde_json::Value>(&raw).expect("parse checkpoint_json");
        if let Some(obj) = value.as_object_mut() {
            obj.insert("energy".to_string(), serde_json::Value::Null);
            obj.insert("groupReplyDelivery".to_string(), serde_json::Value::Null);
        }
        let dirty = serde_json::to_string(&value).expect("serialize dirty checkpoint");
        conn.execute(
            "UPDATE remote_im_contact_checkpoints SET checkpoint_json=?1 WHERE contact_id=?2",
            rusqlite::params![dirty, "contact-ckpt"],
        )
        .expect("write dirty checkpoint_json");

        let restored = state_service_get_remote_im_contact_checkpoint(&state, "contact-ckpt")
            .expect("read checkpoint should tolerate legacy null fields")
            .expect("checkpoint exists");
        assert_eq!(restored.contact_id, "contact-ckpt");
        assert_eq!(restored.latest_seen_message_id.as_deref(), Some("m-1"));
        assert!(restored.energy.is_none());
        assert!(restored.group_reply_delivery.is_none());

        let listed = state_service_list_remote_im_contact_checkpoints(&state)
            .expect("list checkpoints should tolerate legacy null fields");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].contact_id, "contact-ckpt");
    }

    #[test]
    fn legacy_contact_behavior_update_should_not_override_channel_behavior() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-behavior", "conversation-behavior");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let mut pacing = RemoteImGroupReplyPacing::default();
        pacing.normal_reply_max_chars = 30;
        pacing.focus_reply_max_chars = 120;
        pacing.positive_energy_phrases = vec!["谢谢".to_string(), "谢谢".to_string()];
        let updated = remote_im_update_contact_behavior_inner(
            &state,
            RemoteImContactBehaviorUpdateInput {
                contact_id: "contact-behavior".to_string(),
                mute_keywords: vec!["安静".to_string()],
                unmute_keywords: vec!["继续".to_string()],
                patience_seconds: 90,
                mute_duration_seconds: 300,
                activation_cooldown_seconds: 8,
                blocked_message_prefixes: vec!["#".to_string(), "#".to_string()],
                group_reply_pacing: pacing,
            },
        )
        .expect("legacy behavior update should be tolerated");
        assert_eq!(updated.group_reply_pacing, RemoteImGroupReplyPacing::default());
        assert_eq!(
            updated.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );

        let mut invalid = updated.group_reply_pacing.clone();
        invalid.focus_reply_max_chars = 10;
        remote_im_update_contact_behavior_inner(
            &state,
            RemoteImContactBehaviorUpdateInput {
                contact_id: "contact-behavior".to_string(),
                mute_keywords: Vec::new(),
                unmute_keywords: Vec::new(),
                patience_seconds: 0,
                mute_duration_seconds: 0,
                activation_cooldown_seconds: 0,
                blocked_message_prefixes: Vec::new(),
                group_reply_pacing: invalid,
            },
        )
        .expect("legacy invalid behavior update should be tolerated");
        let persisted = state_service_get_remote_im_contact(&state, "contact-behavior")
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(persisted.group_reply_pacing, RemoteImGroupReplyPacing::default());
    }

    #[test]
    fn private_contact_behavior_save_should_ignore_invalid_group_only_pacing() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-private-behavior", "conversation-private-behavior");
        contact.group_reply_pacing.normal_reply_max_chars = 40;
        contact.group_reply_pacing.focus_reply_max_chars = 10;
        let original_pacing = contact.group_reply_pacing.clone();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let updated = remote_im_update_contact_behavior_inner(
            &state,
            RemoteImContactBehaviorUpdateInput {
                contact_id: "contact-private-behavior".to_string(),
                mute_keywords: vec!["安静".to_string()],
                unmute_keywords: vec!["继续".to_string()],
                patience_seconds: 15,
                mute_duration_seconds: 20,
                activation_cooldown_seconds: 5,
                blocked_message_prefixes: vec!["#".to_string()],
                group_reply_pacing: RemoteImGroupReplyPacing {
                    assistant_debounce_seconds: 0,
                    ..RemoteImGroupReplyPacing::default()
                },
            },
        )
        .expect("private behavior save should ignore group-only pacing");
        assert_eq!(
            updated.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );
        assert_eq!(updated.group_reply_pacing, original_pacing);
    }

    #[test]
    fn remote_im_patch_contact_settings_should_ignore_legacy_behavior_fields() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-patch", "conversation-patch");
        contact.remote_contact_type = "group".to_string();
        contact.processing_mode = "continuous".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let mut invalid_pacing = RemoteImGroupReplyPacing::default();
        invalid_pacing.assistant_debounce_seconds = 0;
        let updated = remote_im_patch_contact_settings_inner(
            &state,
            RemoteImContactSettingsPatchInput {
                contact_id: "contact-patch".to_string(),
                agent_id: None,
                processing_mode: "qa".to_string(),
                blocked_message_prefixes: vec!["#".to_string()],
                activation_mode: "always".to_string(),
                activation_keywords: vec!["唤醒".to_string()],
                mute_keywords: vec!["安静".to_string()],
                unmute_keywords: vec!["继续".to_string()],
                patience_seconds: 10,
                mute_duration_seconds: 20,
                activation_cooldown_seconds: 30,
                group_reply_pacing: invalid_pacing,
                response_strategy: "always_reply".to_string(),
                response_guidance: "请回复".to_string(),
                allow_receive: false,
                allow_send: false,
                allow_send_files: true,
            },
        )
        .expect("legacy behavior fields should not block contact settings save");
        let persisted = state_service_get_remote_im_contact(&state, "contact-patch")
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(updated.processing_mode, "qa");
        assert_eq!(persisted.processing_mode, "qa");
        assert!(!persisted.allow_receive);
        assert!(!persisted.allow_send);
        assert!(persisted.allow_send_files);
    }

    #[test]
    fn remote_im_patch_contact_settings_should_filter_group_only_fields_for_private_contact() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-private-patch", "conversation-private-patch");
        contact.group_reply_pacing.maximum_energy = 77.0;
        let expected_response_guidance = contact.response_guidance.clone();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let mut incoming_pacing = RemoteImGroupReplyPacing::default();
        incoming_pacing.maximum_energy = 12.0;

        let updated = remote_im_patch_contact_settings_inner(
            &state,
            RemoteImContactSettingsPatchInput {
                contact_id: "contact-private-patch".to_string(),
                agent_id: None,
                processing_mode: "qa".to_string(),
                blocked_message_prefixes: vec!["[bot]".to_string()],
                activation_mode: "never".to_string(),
                activation_keywords: vec!["不应保留".to_string()],
                mute_keywords: vec!["安静".to_string()],
                unmute_keywords: vec!["继续".to_string()],
                patience_seconds: 10,
                mute_duration_seconds: 20,
                activation_cooldown_seconds: 30,
                group_reply_pacing: incoming_pacing,
                response_strategy: "smart_judge".to_string(),
                response_guidance: "不应保留".to_string(),
                allow_receive: true,
                allow_send: false,
                allow_send_files: true,
            },
        )
        .expect("patch private contact");
        assert_eq!(updated.activation_mode, "always");
        assert!(updated.activation_keywords.is_empty());
        assert_eq!(updated.response_strategy, "always_reply");
        assert_eq!(updated.response_guidance, expected_response_guidance);
        assert_eq!(updated.group_reply_pacing.maximum_energy, 77.0);
        assert!(updated.allow_receive && updated.allow_send);
    }

    #[test]
    fn remote_im_patch_contact_settings_should_save_when_organization_snapshot_is_unreadable() {
        let state = remote_im_test_state();
        std::fs::create_dir_all(&state.config_path).expect("make config path unreadable as file");
        let contact = remote_im_test_contact(
            "contact-full-patch-config-degraded",
            "conversation-full-patch-config-degraded",
        );
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let updated = remote_im_patch_contact_settings_inner(
            &state,
            RemoteImContactSettingsPatchInput {
                contact_id: contact.id.clone(),
                agent_id: Some("agent-config-degraded".to_string()),
                processing_mode: "qa".to_string(),
                blocked_message_prefixes: vec!["[skip]".to_string()],
                activation_mode: "never".to_string(),
                activation_keywords: vec!["ignored-private".to_string()],
                mute_keywords: vec!["安静".to_string()],
                unmute_keywords: vec!["继续".to_string()],
                patience_seconds: 10,
                mute_duration_seconds: 20,
                activation_cooldown_seconds: 30,
                group_reply_pacing: RemoteImGroupReplyPacing::default(),
                response_strategy: "smart_judge".to_string(),
                response_guidance: "ignored-private".to_string(),
                allow_receive: true,
                allow_send: false,
                allow_send_files: true,
            },
        )
        .expect("full patch should save despite organization read failure");

        assert_eq!(
            updated.bound_agent_id.as_deref(),
            Some("agent-config-degraded")
        );
        assert_eq!(updated.processing_mode, "qa");
        assert_eq!(
            updated.blocked_message_prefixes,
            default_remote_im_contact_blocked_message_prefixes()
        );
        assert!(updated.allow_receive && updated.allow_send);
        assert!(updated.allow_send_files);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }
    #[test]
    fn group_reply_energy_cost_should_charge_every_send_and_allow_negative() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.base_reply_energy_cost = 100.0;
        behavior.group_reply_pacing.energy_cost_per_character = 0.0;
        behavior.group_reply_pacing.energy_recovery_per_second = 0.0;
        behavior.group_reply_pacing.maximum_energy = 100.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-energy-cost", "conversation-energy-cost");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(50.0),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write checkpoint");

        remote_im_apply_group_reply_energy_cost(&state, &contact, "第一条").expect("first charge");
        let after_first = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint")
            .energy
            .unwrap_or_default();
        assert!((after_first + 50.0).abs() < 0.01, "actual={after_first}");

        // 每次外发都扣一次，没有任何「这条已经扣过」的判断；扣成负数也照扣。
        remote_im_apply_group_reply_energy_cost(&state, &contact, "第一条").expect("second charge");
        let after_second = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint")
            .energy
            .unwrap_or_default();
        assert!((after_second + 100.0).abs() < 0.01, "actual={after_second}");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn atomic_runtime_mutation_should_preserve_parallel_group_checkpoint_boundaries() {
        let state = remote_im_test_state();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let mut workers = Vec::new();
        for index in 0..2_u64 {
            let state = state.clone();
            let barrier = barrier.clone();
            workers.push(std::thread::spawn(move || {
                let contact_id = format!("contact-parallel-{index}");
                barrier.wait();
                state_service_set_remote_im_contact_checkpoint(
                    &state,
                    &RemoteImContactCheckpoint {
                        contact_id: contact_id.clone(),
                        last_boundary_message_id: Some(format!("boundary-{index}")),
                        last_boundary_covers_message_id: Some(format!("boundary-{index}")),
                        ..RemoteImContactCheckpoint::default()
                    },
                )
                .expect("set checkpoint");
            }));
        }
        barrier.wait();
        for worker in workers {
            worker.join().expect("join mutation worker");
        }

        for index in 0..2_u64 {
            let contact_id = format!("contact-parallel-{index}");
            let expected_boundary = format!("boundary-{index}");
            let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact_id)
                .expect("read checkpoint")
                .expect("checkpoint exists");
            assert_eq!(
                checkpoint.last_boundary_message_id.as_deref(),
                Some(expected_boundary.as_str())
            );
        }
    }

    #[test]
    fn stale_full_runtime_write_should_preserve_atomic_group_checkpoint_fields() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact(
            "contact-stale-writer",
            "conversation-stale-writer",
        );
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                latest_seen_message_id: Some("message-new-inbound".to_string()),
                updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write latest seen checkpoint");

        // 模拟生产 get→mutate→set 模式：读取最新 checkpoint 后叠加字段再写回
        let mut merged = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read latest checkpoint")
            .expect("checkpoint exists");
        merged.energy = Some(82.0);
        merged.energy_updated_at = Some(now_iso());
        merged.last_boundary_message_id = Some("message-settled".to_string());
        merged.last_boundary_covers_message_id = Some("message-settled".to_string());
        merged.updated_at = Some(now_iso());
        state_service_set_remote_im_contact_checkpoint(&state, &merged)
            .expect("write merged checkpoint");

        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read merged checkpoint")
            .expect("checkpoint exists");
        assert_eq!(
            checkpoint.latest_seen_message_id.as_deref(),
            Some("message-new-inbound")
        );
        assert_eq!(checkpoint.energy, Some(82.0));
        assert_eq!(
            checkpoint.last_boundary_message_id.as_deref(),
            Some("message-settled")
        );
        assert_eq!(
            checkpoint.last_boundary_covers_message_id.as_deref(),
            Some("message-settled")
        );
    }

    #[test]
    fn atomic_checkpoint_reset_should_survive_stale_full_writer() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact(
            "contact-reset-checkpoint",
            "conversation-reset-checkpoint",
        );
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                atomic_revision: 1,
                energy: Some(55.0),
                last_boundary_message_id: Some("message-old".to_string()),
                last_boundary_covers_message_id: Some("message-old".to_string()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("seed checkpoint");
        let stale_revision = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read stale checkpoint")
            .expect("checkpoint exists")
            .atomic_revision;

        // 模拟生产 get→mutate→set 的原子重置：读取后清空字段、提升 revision 再写回
        let mut reset = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read latest checkpoint")
            .expect("checkpoint exists");
        reset.atomic_revision = reset.atomic_revision.saturating_add(1).max(1);
        reset.energy = None;
        reset.energy_updated_at = None;
        reset.last_boundary_message_id = None;
        reset.last_boundary_covers_message_id = None;
        reset.last_success_reply_at = None;
        reset.group_reply_delivery = None;
        reset.updated_at = Some(now_iso());
        state_service_set_remote_im_contact_checkpoint(&state, &reset)
            .expect("reset checkpoint");

        assert!(state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact")
            .is_some());
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read reset checkpoint")
            .expect("reset tombstone checkpoint");
        assert!(checkpoint.atomic_revision > stale_revision);
        assert_eq!(checkpoint.energy, None);
        assert_eq!(checkpoint.last_boundary_message_id, None);
        assert_eq!(checkpoint.last_boundary_covers_message_id, None);
        assert_eq!(checkpoint.last_success_reply_at, None);
        assert!(checkpoint.group_reply_delivery.is_none());
    }

    #[test]
    fn stale_full_writer_should_not_restore_deleted_contact_or_rollback_contact_config() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact(
            "contact-runtime-revision",
            "conversation-runtime-revision",
        );
        contact.remark_name = "旧配置".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(66.0),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("seed checkpoint");

        // 并发更新 contact 配置
        let mut updated = contact.clone();
        updated.remark_name = "新配置".to_string();
        state_service_upsert_remote_im_contact(&state, &updated).expect("update contact");
        let after_update = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read updated contact")
            .expect("contact exists");
        assert_eq!(after_update.remark_name, "新配置");
        // 无关字段（pinned）的并发写不影响 contact
        state_service_set_pinned_conversation_ids(&state, &["stale-writer-unrelated-change".to_string()])
            .expect("unrelated concurrent write");
        let after_unrelated = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact after unrelated write")
            .expect("contact exists");
        assert_eq!(after_unrelated.remark_name, "新配置");

        // 删除 contact 后 checkpoint 一并清理，且 stale 快照不会复活
        assert!(state_service_remove_remote_im_contact(&state, &contact.id).expect("delete contact"));
        assert!(state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read deleted contact")
            .is_none());
        assert!(state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read deleted checkpoint")
            .is_none());
    }

    #[test]
    fn contact_command_should_persist_after_concurrent_checkpoint_revision() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact(
            "contact-command-atomic",
            "conversation-command-atomic",
        );
        contact.allow_send = false;
        contact.allow_receive = false;
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(75.0),
                energy_updated_at: Some(now_iso()),
                atomic_revision: 1,
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("concurrent checkpoint update");

        let updated = remote_im_update_contact_allow_send_inner(
            &state,
            RemoteImContactAllowSendUpdateInput {
                contact_id: contact.id.clone(),
                allow_send: true,
            },
        )
        .expect("atomic contact update");
        assert!(updated.allow_send && updated.allow_receive);
        let persisted = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact")
            .expect("contact exists");
        assert!(persisted.allow_send && persisted.allow_receive);
        assert_eq!(
            state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
                .expect("read checkpoint")
                .expect("checkpoint exists")
                .energy,
            Some(75.0)
        );
    }

    #[test]
    fn stale_binding_resolution_should_not_overwrite_concurrent_user_binding() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact(
            "contact-binding-cas",
            "conversation-binding-old",
        );
        contact.bound_agent_id = Some("agent-old".to_string());
        let baseline = remote_im_contact_binding_snapshot(&contact);
        let mut stale_resolved = baseline.clone();
        stale_resolved.bound_conversation_id = Some("conversation-resolved-old".to_string());
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed contact");
        remote_im_mutate_contact(&state, &contact.id, |latest| {
            latest.bound_agent_id = Some("agent-new".to_string());
            latest.bound_conversation_id = Some("conversation-new".to_string());
            Ok(())
        })
        .expect("concurrent user binding");

        let applied = remote_im_mutate_contact(&state, &contact.id, |latest| {
            if !remote_im_contact_binding_matches(latest, &baseline) {
                return Ok(false);
            }
            remote_im_apply_contact_binding_snapshot(latest, &stale_resolved);
            Ok(true)
        })
        .expect("binding CAS");
        assert!(!applied);
        let persisted = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(persisted.bound_agent_id.as_deref(), Some("agent-new"));
        assert_eq!(
            persisted.bound_conversation_id.as_deref(),
            Some("conversation-new")
        );
    }

    #[test]
    fn ensure_contact_conversation_should_not_sync_routing_before_authoritative_commit() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"),
                remote_im_test_agent("agent-new", "新助理"),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let mut authoritative = remote_im_test_contact("contact-sync-order", "");
        authoritative.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        authoritative.bound_conversation_id = None;
        let conversation_id = ensure_remote_im_contact_conversation_id(
            &state,
            &mut authoritative,
        )
        .expect("create original conversation");
        state_service_upsert_remote_im_contact(&state, &authoritative)
            .expect("seed authoritative contact");
        conversation_service_v2()
            .set_preferred_api_config_id(
                &state,
                &conversation_id,
                Some("legacy-provider".to_string()),
            )
            .expect("seed legacy preferred provider");

        let mut candidate = authoritative.clone();
        candidate.bound_agent_id = Some("agent-new".to_string());
        ensure_remote_im_contact_conversation_id(&state, &mut candidate)
            .expect("reuse conversation without side effect");
        let before_commit = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation before commit");
        assert_eq!(before_commit.agent_id, DEFAULT_AGENT_ID);

        remote_im_mutate_contact(&state, &authoritative.id, |contact| {
            remote_im_apply_contact_binding_snapshot(
                contact,
                &remote_im_contact_binding_snapshot(&candidate),
            );
            Ok(())
        })
        .expect("commit authoritative binding");
        sync_remote_im_contact_conversation_binding(
            &state,
            &candidate,
            &conversation_id,
        )
        .expect("sync committed route");
        let after_commit = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation after commit");
        assert_eq!(after_commit.agent_id, "agent-new");
        // 会话首选模型归会话自己所有：绑定同步不再写它，也不该把它清掉。
        assert_eq!(
            after_commit.preferred_api_config_id.as_deref(),
            Some("legacy-provider")
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn concurrent_agent_updates_should_leave_conversation_on_authoritative_route() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"),
                remote_im_test_agent("agent-concurrent-a", "并发助理甲"),
                remote_im_test_agent("agent-concurrent-b", "并发助理乙"),
                default_user_persona(),
            ],
        )
        .expect("write agents");
        let mut contact = remote_im_test_contact("contact-agent-concurrent", "");
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        contact.bound_conversation_id = None;
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("create contact conversation");
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed contact");

        let barrier = Arc::new(std::sync::Barrier::new(3));
        let mut handles = Vec::new();
        for agent_id in ["agent-concurrent-a", "agent-concurrent-b"] {
            let state = state.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                remote_im_update_contact_agent_binding_inner(
                    &state,
                    RemoteImContactAgentBindingUpdateInput {
                        contact_id: "contact-agent-concurrent".to_string(),
                        agent_id: Some(agent_id.to_string()),
                    },
                )
            }));
        }
        barrier.wait();
        for handle in handles {
            handle
                .join()
                .expect("join concurrent update")
                .expect("concurrent update should degrade instead of abort");
        }

        let persisted = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact")
            .expect("contact exists");
        let conversation = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation");
        assert_eq!(
            conversation.agent_id,
            persisted.bound_agent_id.unwrap_or_default()
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn binding_sync_rollback_should_restore_original_route_after_postwrite_failure() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let mut contact = remote_im_test_contact("contact-sync-rollback", "");
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        contact.bound_conversation_id = None;
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("create conversation");
        let original = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read original route");
        let mut written_contact = contact.clone();
        written_contact.bound_agent_id = Some("stale-agent".to_string());
        let stale_root = remote_im_contact_conversation_key(&written_contact);
        state_update_conversation_metadata_cached(&state, &conversation_id, |conversation| {
            conversation.agent_id = "stale-agent".to_string();
            conversation.root_conversation_id = Some(stale_root);
            Ok(())
        })
        .expect("inject stale route");

        restore_remote_im_contact_conversation_binding(
            &state,
            &conversation_id,
            &original,
            &written_contact,
            "stale-agent",
        )
        .expect("restore route");

        let restored = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read restored route");
        assert_eq!(restored.agent_id, original.agent_id);
        assert_eq!(restored.root_conversation_id, original.root_conversation_id);

        state_update_conversation_metadata_cached(&state, &conversation_id, |conversation| {
            conversation.agent_id = "new-authoritative-agent".to_string();
            conversation.root_conversation_id = Some("new-authoritative-root".to_string());
            Ok(())
        })
        .expect("inject concurrent authoritative route");
        restore_remote_im_contact_conversation_binding(
            &state,
            &conversation_id,
            &original,
            &written_contact,
            "stale-agent",
        )
        .expect("skip stale rollback");
        let preserved = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read preserved route");
        assert_eq!(preserved.agent_id, "new-authoritative-agent");
        assert_eq!(
            preserved.root_conversation_id.as_deref(),
            Some("new-authoritative-root")
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn agent_binding_should_persist_when_organization_snapshot_is_unreadable() {
        let state = remote_im_test_state();
        std::fs::create_dir_all(&state.config_path).expect("make config path unreadable as file");
        let contact = remote_im_test_contact("contact-config-degraded", "conversation-existing");
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed contact");

        let updated = remote_im_update_contact_agent_binding_inner(
            &state,
            RemoteImContactAgentBindingUpdateInput {
                contact_id: contact.id.clone(),
                agent_id: Some("agent-offline".to_string()),
            },
        )
        .expect("save raw binding despite config read failure");

        assert_eq!(updated.bound_agent_id.as_deref(), Some("agent-offline"));
        let persisted = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read persisted contact")
            .expect("contact exists");
        assert_eq!(persisted.bound_agent_id.as_deref(), Some("agent-offline"));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn inbound_should_use_safe_fallback_when_config_is_unreadable() {
        let state = remote_im_test_state();
        let mut config = AppConfig::default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "channel-config-degraded".to_string(),
            name: "QQ".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: false,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        });
        state_write_config_cached(&state, &config).expect("seed trusted config cache");
        std::fs::remove_file(&state.config_path).expect("remove config file");
        std::fs::create_dir_all(&state.config_path).expect("make config path unreadable as file");
        *state
            .cached_config_mtime
            .lock()
            .expect("lock cached config mtime") = Some((0, None));
        let input = RemoteImEnqueueInput {
            channel_id: "channel-config-degraded".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-config-degraded".to_string(),
            remote_contact_name: Some("降级联系人".to_string()),
            sender_id: "sender-config-degraded".to_string(),
            sender_name: "联系人".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some("message-config-degraded".to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: Some("配置暂时读不到也要接收".to_string()),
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
        };

        let result = remote_im_enqueue_message_internal(input, &state)
            .await
            .expect("config read failure should degrade instead of aborting");

        assert!(!result.contact_id.is_empty());
        assert!(result.conversation_id.is_empty());
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn inbound_should_fail_closed_without_trusted_channel_snapshot() {
        let state = remote_im_test_state();
        std::fs::create_dir_all(&state.config_path).expect("make config path unreadable as file");
        let input = RemoteImEnqueueInput {
            channel_id: "unknown-channel".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-unknown-channel".to_string(),
            remote_contact_name: Some("未知联系人".to_string()),
            sender_id: "sender-unknown-channel".to_string(),
            sender_name: "联系人".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: String::new(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: Some("不应绕过渠道白名单".to_string()),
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
        };

        let result = remote_im_enqueue_message_internal(input, &state)
            .await
            .expect("permission snapshot failure should skip without aborting caller");

        assert!(result.event_id.is_empty());
        assert!(result.conversation_id.is_empty());
        assert!(result.contact_id.is_empty());
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn contact_runtime_state_lock_should_recover_after_poison() {
        let state = remote_im_test_state();
        let shared = state.remote_im_contact_runtime_states.clone();
        let _ = std::thread::spawn(move || {
            let _guard = shared.lock().expect("lock before poison");
            panic!("poison contact runtime state lock");
        })
        .join();
        let mut recovered = lock_remote_im_contact_runtime_states(&state)
            .expect("poisoned lock should recover");
        recovered.insert("contact-recovered".to_string(), RemoteImContactRuntimeState::default());
        assert!(recovered.contains_key("contact-recovered"));
    }

    #[test]
    fn remote_im_list_contacts_inner_should_keep_canonical_sort_order() {
        let state = remote_im_test_state();
        let mut first = remote_im_test_contact("contact-b", "conversation-b");
        first.channel_id = "channel-b".to_string();
        first.last_message_at = Some("2026-07-14T08:00:00Z".to_string());
        let mut second = remote_im_test_contact("contact-c", "conversation-c");
        second.channel_id = "channel-a".to_string();
        second.last_message_at = Some("2026-07-14T08:00:00Z".to_string());
        let mut third = remote_im_test_contact("contact-a", "conversation-a");
        third.channel_id = "channel-a".to_string();
        third.last_message_at = Some("2026-07-14T09:00:00Z".to_string());
        state_service_upsert_remote_im_contact(&state, &first).expect("write first contact");
        state_service_upsert_remote_im_contact(&state, &second).expect("write second contact");
        state_service_upsert_remote_im_contact(&state, &third).expect("write third contact");

        let contacts = remote_im_list_contacts_inner(&state).expect("list contacts");

        assert_eq!(
            contacts.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            vec!["contact-a", "contact-c", "contact-b"]
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn build_remote_im_secretary_prepared_prompt_should_include_boundary_and_latest_marker() {
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-88".to_string();
        contact.remote_contact_name = "项目群".to_string();
        let current_assistant = remote_im_test_secretary_assistant_context();
        let history_messages = vec![
            RemoteImSecretaryMessageDigest {
                time_text: "2026-06-28 10:00:00".to_string(),
                speaker: "群友 张三/user-7".to_string(),
                text: "这个报价我先看一下".to_string(),
            },
            RemoteImSecretaryMessageDigest {
                time_text: "2026-06-28 10:01:00".to_string(),
                speaker: "售前助理".to_string(),
                text: "好的，有问题随时提".to_string(),
            },
        ];
        let new_batch_messages = vec![
            RemoteImSecretaryMessageDigest {
                time_text: "2026-06-28 10:02:00".to_string(),
                speaker: "群友 李四/user-8".to_string(),
                text: "交期今天能不能定".to_string(),
            },
            RemoteImSecretaryMessageDigest {
                time_text: "2026-06-28 10:03:00".to_string(),
                speaker: "群友 张三/user-7".to_string(),
                text: "老板现在就等结论".to_string(),
            },
        ];

        let prompt = build_remote_im_secretary_prepared_prompt(
            "简体中文",
            &contact,
            &default_remote_im_contact_response_guidance(),
            &current_assistant,
            &history_messages,
            &new_batch_messages,
            "- [运行中] 委托 ID：delegate-a；任务：\"交期确认\"",
        );

        assert!(prompt.latest_user_text.contains("当前助理："));
        assert!(prompt.latest_user_text.contains("名称：售前助理"));
        assert!(prompt.latest_user_text.contains("当前联系人："));
        assert!(prompt.latest_user_text.contains("名称：项目群"));
        assert!(!prompt.latest_user_text.contains("当前人格："));
        assert!(prompt.latest_user_text.contains("最近 7 条已处理历史消息"));
        assert!(prompt
            .latest_user_text
            .contains("================ 未处理边界 ================"));
        assert!(prompt.latest_user_text.contains("最后一条是最新消息"));
        assert!(prompt.latest_user_text.contains("助理工作账本："));
        assert!(prompt.latest_user_text.contains("委托 ID：delegate-a"));
        assert!(prompt
            .latest_user_text
            .contains("[群友 张三/user-7](2026-06-28 10:03:00)（最新）：老板现在就等结论"));
    }


    #[test]
    fn remote_im_prepare_enqueue_runtime_state_should_mute_and_block_when_mute_keyword_matched() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.mute_keywords = vec!["闭嘴".to_string()];
        contact.unmute_keywords = vec!["张嘴".to_string()];
        contact.mute_duration_seconds = 600;

        let (activate_assistant, reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "现在闭嘴")
                .expect("prepare runtime state");

        assert!(!activate_assistant);
        assert!(reason.contains("闭嘴词"));
        let runtime_states =
            lock_remote_im_contact_runtime_states(&state).expect("lock runtime states");
        let runtime = runtime_states.get("contact-a").expect("runtime exists");
        assert!(runtime.mute_until.is_some());
        assert_eq!(runtime.presence_state, RemoteImPresenceState::Away);
    }

    #[test]
    fn mute_keyword_should_abort_active_reply_delegates_for_contact() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.mute_keywords = vec!["闭嘴".to_string()];
        contact.mute_duration_seconds = 600;
        lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock delegate runtimes")
            .insert(
                "delegate-muted".to_string(),
                RemoteImReplyDelegateRuntime {
                    delegate_id: "delegate-muted".to_string(),
                    contact_id: contact.id.clone(),
                    conversation_id: "conversation-a".to_string(),
                    trigger_message_id: "trigger-a".to_string(),
                    started_at: now_iso(),
                    prompt_snapshot_messages: vec![remote_im_test_group_user_message("user-a")],
                    guidance_messages: std::collections::VecDeque::new(),
                    consumed_guidance_messages: Vec::new(),
                    cancelled: false,
                    terminal: false,
                    session_agent_id: "agent-a".to_string(),
                    group_reply_focus: false,
                    group_reply_max_chars: None,
                },
            );

        let (activate_assistant, reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "现在闭嘴")
                .expect("prepare runtime state");

        assert!(!activate_assistant);
        assert!(reason.contains("闭嘴词"));
        assert!(!remote_im_reply_delegate_is_active(&state, "delegate-muted"));
        assert!(
            remote_im_reply_delegate_active_ids_for_contact(&state, &contact.id)
                .expect("list active delegates")
                .is_empty()
        );
    }

    #[test]
    fn remote_im_contact_is_muted_should_expire_and_clear_mute_until() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-a", "conversation-a");
        {
            let mut states = lock_remote_im_contact_runtime_states(&state).expect("lock states");
            remote_im_contact_runtime_state_mut(&mut states, &contact.id).mute_until =
                Some(remote_im_resolve_mute_until(now_utc() - time::Duration::seconds(5), 1));
        }

        assert!(!remote_im_contact_is_muted(&state, &contact.id).expect("check mute"));
        assert!(
            lock_remote_im_contact_runtime_states(&state)
                .expect("lock states")
                .get(&contact.id)
                .and_then(|runtime| runtime.mute_until.as_ref())
                .is_none()
        );
    }

    #[test]
    fn remote_im_prepare_enqueue_runtime_state_should_schedule_unmentioned_message_when_present() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["@助理".to_string()];
        {
            let mut runtime_states =
                lock_remote_im_contact_runtime_states(&state).expect("lock runtime states");
            let runtime = remote_im_contact_runtime_state_mut(&mut runtime_states, &contact.id);
            runtime.presence_state = RemoteImPresenceState::Present;
            runtime.work_state = RemoteImWorkState::Idle;
            runtime.has_pending = false;
            runtime.last_success_reply_at = Some(now_iso());
            runtime.last_presence_at = Some("2000-01-01T00:00:00Z".to_string());
        }

        let (activate_assistant, reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "普通新消息")
                .expect("prepare runtime state");

        assert!(activate_assistant);
        assert!(reason.contains("已在场"));
        let runtime_states =
            lock_remote_im_contact_runtime_states(&state).expect("lock runtime states");
        let runtime = runtime_states.get("contact-a").expect("runtime exists");
        assert_eq!(runtime.presence_state, RemoteImPresenceState::Present);
        assert_eq!(runtime.work_state, RemoteImWorkState::Idle);
        assert!(!runtime.has_pending);
        assert_ne!(
            runtime.last_presence_at.as_deref(),
            Some("2000-01-01T00:00:00Z")
        );
    }

    #[test]
    fn remote_im_prepare_enqueue_runtime_state_should_only_require_keyword_while_away() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-entry", "conversation-entry");
        contact.remote_contact_type = "group".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["fairy".to_string()];

        let (ordinary_activates, ordinary_reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "普通新消息")
                .expect("prepare ordinary message while away");
        assert!(!ordinary_activates);
        assert!(ordinary_reason.contains("未命中点名词"));

        let (mention_activates, mention_reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "fairy 看一下")
                .expect("prepare mentioned message while away");
        assert!(mention_activates);
        assert!(mention_reason.contains("命中点名词"));
        let runtime_states =
            lock_remote_im_contact_runtime_states(&state).expect("lock runtime states");
        let runtime = runtime_states
            .get(&contact.id)
            .expect("entry runtime exists");
        assert_eq!(runtime.presence_state, RemoteImPresenceState::Present);
        assert!(runtime.last_presence_at.is_some());
    }

    #[test]
    fn private_contact_should_bypass_presence_mute_and_secretary_state() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-private", "conversation-private");
        contact.remote_contact_type = "private".to_string();
        contact.activation_mode = "never".to_string();
        contact.mute_keywords = vec!["闭嘴".to_string()];

        let (activate_assistant, reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "闭嘴")
                .expect("prepare private runtime state");

        assert!(activate_assistant);
        assert!(reason.contains("直接调度绑定会话"));
        assert!(!lock_remote_im_contact_runtime_states(&state)
            .expect("lock runtime states")
            .contains_key(&contact.id));
    }

    #[tokio::test]
    async fn remote_reply_delegate_should_finish_atomically_with_empty_guidance_queue() {
        let state = remote_im_test_state();
        let register = |delegate_id: &str| {
            lock_remote_im_reply_delegate_runtimes(&state)
                .expect("lock delegate runtimes")
                .insert(
                    delegate_id.to_string(),
                    RemoteImReplyDelegateRuntime {
                        delegate_id: delegate_id.to_string(),
                        contact_id: "contact-a".to_string(),
                        conversation_id: "conversation-a".to_string(),
                        trigger_message_id: "trigger-a".to_string(),
                        started_at: now_iso(),
                        prompt_snapshot_messages: vec![remote_im_test_group_user_message("user-a")],
                        guidance_messages: std::collections::VecDeque::new(),
                        consumed_guidance_messages: Vec::new(),
                        cancelled: false,
                        terminal: false,
                        session_agent_id: "agent-a".to_string(),
                        group_reply_focus: false,
                        group_reply_max_chars: None,
                    },
                );
            delegate_id.to_string()
        };
        let delegate_id = register("delegate-a");
        assert_eq!(
            remote_im_reply_delegate_prompt_messages(&state, &delegate_id)
                .await
                .expect("read frozen prompt")
                .len(),
            1
        );

        let first_take = remote_im_reply_delegate_take_guidance_or_finish(&state, &delegate_id)
            .expect("take empty guidance");
        assert!(matches!(
            first_take,
            RemoteImReplyDelegateNext::Completed(runtime) if runtime.delegate_id == delegate_id
        ));
        assert!(!remote_im_reply_delegate_is_active(&state, &delegate_id));
        assert!(remote_im_reply_delegate_enqueue_guidance(
            &state,
            &delegate_id,
            remote_im_test_group_user_message("user-a"),
            None,
        )
        .is_err());

        let next_delegate_id = register("delegate-b");
        remote_im_reply_delegate_enqueue_guidance(
            &state,
            &next_delegate_id,
            remote_im_test_group_user_message("user-b"),
            Some(RemoteImGroupReplyDispatchPolicy {
                focus: false,
                max_chars: 33,
            }),
        )
        .expect("enqueue guidance before finish");
        let guidance = remote_im_reply_delegate_take_guidance_or_finish(&state, &next_delegate_id)
            .expect("take queued guidance");
        let guidance = match guidance {
            RemoteImReplyDelegateNext::Guidance(messages) => messages,
            _ => panic!("delegate should remain active for queued guidance"),
        };
        assert_eq!(guidance.len(), 1);
        assert!(guidance[0]
            .extra_text_blocks
            .first()
            .map(|block| block.contains("33"))
            .unwrap_or(false));
        assert!(guidance[0].extra_text_blocks.len() >= 2);
        let policy_max_chars = lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock runtimes")
            .get(&next_delegate_id)
            .and_then(|runtime| runtime.group_reply_max_chars);
        assert_eq!(policy_max_chars, Some(33));
        assert_eq!(
            remote_im_reply_delegate_prompt_messages(&state, &next_delegate_id)
                .await
                .expect("read prompt with consumed guidance")
                .len(),
            2
        );
        assert!(matches!(
            remote_im_reply_delegate_take_guidance_or_finish(&state, &next_delegate_id)
                .expect("finish after guidance"),
            RemoteImReplyDelegateNext::Completed(runtime) if runtime.delegate_id == next_delegate_id
        ));
    }

    /// 委托快照生成前必须把本轮未物化媒体落地：成功换落盘形态，失败标注不可用但本轮照常。
    #[tokio::test]
    async fn reply_delegate_prompt_should_materialize_remote_media_parts() {
        use httpmock::{Method::GET, MockServer};
        let server = MockServer::start();
        let ok_mock = server.mock(|when, then| {
            when.method(GET).path("/ok.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("IMG-BYTES");
        });
        server.mock(|when, then| {
            when.method(GET).path("/gone.png");
            then.status(404);
        });
        let ok_url = format!("{}/ok.png", server.base_url());
        let gone_url = format!("{}/gone.png", server.base_url());

        let state = remote_im_test_state();
        let mut message = remote_im_test_group_user_message("user-a");
        let base_len = message.parts.len();
        message.parts.push(MessagePart::Image {
            mime: "image/png".to_string(),
            bytes_base64: format!("@remote:{ok_url}"),
            name: Some("好图.png".to_string()),
            compressed: false,
        });
        message.parts.push(MessagePart::Image {
            mime: "image/png".to_string(),
            bytes_base64: format!("@remote:{gone_url}"),
            name: Some("过期图.png".to_string()),
            compressed: false,
        });
        let delegate_id = "delegate-media".to_string();
        lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock delegate runtimes")
            .insert(
                delegate_id.clone(),
                RemoteImReplyDelegateRuntime {
                    delegate_id: delegate_id.clone(),
                    contact_id: "contact-missing".to_string(),
                    conversation_id: "conversation-a".to_string(),
                    trigger_message_id: message.id.clone(),
                    started_at: now_iso(),
                    prompt_snapshot_messages: vec![message],
                    guidance_messages: std::collections::VecDeque::new(),
                    consumed_guidance_messages: Vec::new(),
                    cancelled: false,
                    terminal: false,
                    session_agent_id: "agent-a".to_string(),
                    group_reply_focus: false,
                    group_reply_max_chars: None,
                },
            );

        let messages = remote_im_reply_delegate_prompt_messages(&state, &delegate_id)
            .await
            .expect("read prompt");
        let parts = &messages[0].parts;
        assert_eq!(ok_mock.calls(), 1, "可用的那一张必须真的下载一次");
        match &parts[base_len] {
            MessagePart::Attachment { path, mime, .. } => {
                assert_eq!(mime, "image/png");
                assert!(std::path::Path::new(path).is_file(), "必须换成落盘形态，实际={path}");
                assert_eq!(
                    std::fs::read(path).expect("read materialized media"),
                    b"IMG-BYTES".to_vec()
                );
            }
            other => panic!("可用的图片必须换成 Attachment，实际={other:?}"),
        }
        match parts.last().expect("必须有追加的文本") {
            MessagePart::Text { text, .. } => {
                assert!(text.contains("图片不可用"), "失败必须标注图片不可用，实际={text}");
            }
            other => panic!("失败原因必须写成文本，实际={other:?}"),
        }

        // 物化结果回写运行态快照：快照里再点一次不该重下同一张图，否则多轮委托每轮重下一遍。
        let snapshot_part = lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock runtimes")
            .get(&delegate_id)
            .and_then(|runtime| runtime.prompt_snapshot_messages.first().cloned())
            .and_then(|message| message.parts.get(base_len).cloned())
            .expect("运行态快照必须还在");
        match snapshot_part {
            MessagePart::Attachment { path, .. } => assert!(
                std::path::Path::new(&path).is_file(),
                "运行态快照必须回写成落盘形态，实际={path}"
            ),
            other => panic!("运行态快照必须回写成 Attachment，实际={other:?}"),
        }
        let _ = remote_im_reply_delegate_prompt_messages(&state, &delegate_id)
            .await
            .expect("read prompt again");
        assert_eq!(
            ok_mock.calls(),
            1,
            "回写之后同一张图不许按轮次再下一遍"
        );
    }

    #[tokio::test]
    async fn presence_timeout_should_not_depart_while_reply_delegate_is_active() {
        let state = remote_im_test_state();
        let presence_at = now_iso();
        lock_remote_im_contact_runtime_states(&state)
            .expect("lock contact states")
            .insert(
                "contact-a".to_string(),
                RemoteImContactRuntimeState {
                    presence_state: RemoteImPresenceState::Present,
                    last_presence_at: Some(presence_at),
                    ..RemoteImContactRuntimeState::default()
                },
            );
        lock_remote_im_reply_delegate_runtimes(&state)
            .expect("lock delegate runtimes")
            .insert(
                "delegate-a".to_string(),
                RemoteImReplyDelegateRuntime {
                    delegate_id: "delegate-a".to_string(),
                    contact_id: "contact-a".to_string(),
                    conversation_id: "conversation-a".to_string(),
                    trigger_message_id: "trigger-a".to_string(),
                    started_at: now_iso(),
                    prompt_snapshot_messages: vec![remote_im_test_group_user_message("user-a")],
                    guidance_messages: std::collections::VecDeque::new(),
                    consumed_guidance_messages: Vec::new(),
                    cancelled: false,
                    terminal: false,
                    session_agent_id: "agent-a".to_string(),
                    group_reply_focus: false,
                    group_reply_max_chars: None,
                },
            );

        remote_im_schedule_presence_timeout(&state, "contact-a", 0)
            .expect("schedule timeout");
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;

        assert!(!remote_im_contact_is_away(&state, "contact-a").expect("read presence"));
    }

    #[test]
    fn group_reply_state_should_keep_entry_inspection_level_for_later_messages() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.remote_contact_type = "group".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["@助理".to_string()];
        contact.group_reply_pacing.assistant_debounce_seconds = 3600;
        contact.group_reply_pacing.secretary_inspection_seconds = 3600;
        let event = |id: &str, sender_id: &str, text: &str| {
            let mut message = remote_im_test_group_user_message(sender_id);
            message.id = format!("message-{id}");
            message.parts = vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }];
            create_pending_event(
                format!("event-{id}"),
                "conversation-a".to_string(),
                vec![message],
                true,
                ChatSessionInfo {
                    agent_id: "agent-a".to_string(),
                },
                RemoteImMessageSource {
                    channel_id: "channel-a".to_string(),
                    platform: RemoteImPlatform::OnebotV11,
                    im_name: "QQ".to_string(),
                    remote_contact_type: "group".to_string(),
                    remote_contact_id: "group-88".to_string(),
                    remote_contact_name: "项目群".to_string(),
                    sender_id: sender_id.to_string(),
                    sender_name: sender_id.to_string(),
                    sender_avatar_url: None,
                    platform_message_id: None,
                },
            )
        };

        observe_remote_im_persisted_event(&state, &contact, &event("normal", "user-a", "普通消息"));
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let (initial_due_at, initial_anchor) = {
            let store = lock_remote_im_inspection_schedule_store();
            let entry = store.next_inspection.get(&key).expect("non mention scheduled");
            assert_eq!(entry.kind, RemoteImGroupReplyTimerKind::NonMention);
            assert_eq!(entry.anchor_message_id, "message-normal");
            assert!(entry.event.messages.is_empty());
            (entry.due_at, entry.anchor_message_id.clone())
        };
        // 入站判定只认在场状态与入场配置（56d871725 起不再读观察员的排期表）：
        // 这条联系人始终是 Away，后续未点名消息静默入库，既不激活主助理，也不惊动已排期的看群闹钟。
        let (activate_assistant, reason) =
            remote_im_prepare_enqueue_runtime_state(&state, &contact, "未点名的后续消息")
                .expect("prepare active inspection");
        assert!(!activate_assistant);
        assert!(reason.contains("未命中点名词"), "reason={reason}");
        // 等常规周期时群里继续刷：周期不重置，起点不动。
        observe_remote_im_persisted_event(&state, &contact, &event("normal-2", "user-b", "普通跟话"));
        {
            let store = lock_remote_im_inspection_schedule_store();
            let entry = store.next_inspection.get(&key).expect("same inspection");
            assert_eq!(entry.kind, RemoteImGroupReplyTimerKind::NonMention);
            assert_eq!(entry.due_at, initial_due_at);
            assert_eq!(entry.anchor_message_id, initial_anchor);
        }
        // 等周期时突然被点名：升级成本轮点名，提前看，起点仍不动。
        observe_remote_im_persisted_event(&state, &contact, &event("wake", "user-b", "@助理 看这里"));
        {
            let store = lock_remote_im_inspection_schedule_store();
            let entry = store.next_inspection.get(&key).expect("same inspection");
            assert_eq!(entry.kind, RemoteImGroupReplyTimerKind::Mention);
            assert_ne!(entry.due_at, initial_due_at);
            assert_eq!(entry.anchor_message_id, initial_anchor);
        }
        clear_remote_im_debounces_for_contact(&state, &contact.id).expect("clear schedule");
    }

    #[test]
    fn group_reply_missing_contact_should_stop_inspection_chain() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-retry", "conversation-retry");
        let mut message = remote_im_test_group_user_message("user-a");
        message.id = "message-retry-start".to_string();
        let event = create_pending_event(
            "event-retry".to_string(),
            "conversation-retry".to_string(),
            vec![message],
            true,
            ChatSessionInfo {
                agent_id: "agent-a".to_string(),
            },
            RemoteImMessageSource {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-retry".to_string(),
                remote_contact_name: "重试群".to_string(),
                sender_id: "user-a".to_string(),
                sender_name: "user-a".to_string(),
                sender_avatar_url: None,
                platform_message_id: None,
            },
        );
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let due_at = std::time::Instant::now();
        lock_remote_im_inspection_schedule_store().next_inspection.insert(
            key.clone(),
            RemoteImInspectionSchedule {
                kind: RemoteImGroupReplyTimerKind::NonMention,
                due_at,
                anchor_message_id: "message-retry-start".to_string(),
                event,
            },
        );

        // 联系人未写入 state 数据库（已删除）：定时器醒来应清理排期，看群闹钟不再重排
        test_runtime().block_on(remote_im_group_reply_handle_timer(
            &state,
            RemoteImGroupReplyTimerAction {
                state_key: key.clone(),
                contact_id: contact.id.clone(),
                kind: RemoteImGroupReplyTimerKind::NonMention,
                due_at,
                delay: std::time::Duration::from_secs(0),
            },
        ));
        assert!(
            lock_remote_im_inspection_schedule_store()
                .next_inspection
                .get(&key)
                .is_none(),
            "schedule should be cleared when contact is gone"
        );
    }

    #[test]
    fn mute_should_clear_pending_group_reply_state() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-a", "conversation-a");
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["@助理".to_string()];
        let mut message = remote_im_test_group_user_message("user-a");
        message.parts = vec![MessagePart::Text {
            text: "@助理 回答".to_string(),
            reasoning_content: None,
        }];
        let event = create_pending_event(
            "event-wake".to_string(),
            "conversation-a".to_string(),
            vec![message],
            true,
            ChatSessionInfo {
                agent_id: "agent-a".to_string(),
            },
            RemoteImMessageSource {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-88".to_string(),
                remote_contact_name: "项目群".to_string(),
                sender_id: "user-a".to_string(),
                sender_name: "张三".to_string(),
                sender_avatar_url: None,
                platform_message_id: None,
            },
        );
        contact.group_reply_pacing.assistant_debounce_seconds = 3600;
        observe_remote_im_persisted_event(&state, &contact, &event);
        {
            let mut states = lock_remote_im_contact_runtime_states(&state).expect("lock states");
            remote_im_contact_runtime_state_mut(&mut states, &contact.id).mute_until =
                Some(remote_im_resolve_mute_until(now_utc(), 60));
        }
        observe_remote_im_persisted_event(&state, &contact, &event);
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let store = lock_remote_im_inspection_schedule_store();
        assert!(!store.next_inspection.contains_key(&key));
    }

    #[test]
    fn channel_behavior_should_be_shared_per_channel_and_ignore_legacy_contact_values() {
        let state = remote_im_test_state();
        let mut behavior_a = RemoteImChannelBehaviorSettings::default();
        behavior_a.response_guidance = "渠道 A 规则".to_string();
        behavior_a.group_reply_pacing.assistant_debounce_seconds = 31;
        behavior_a.group_reply_pacing.maximum_energy = 73.0;
        let mut behavior_b = RemoteImChannelBehaviorSettings::default();
        behavior_b.response_guidance = "渠道 B 规则".to_string();
        behavior_b.group_reply_pacing.assistant_debounce_seconds = 47;
        behavior_b.group_reply_pacing.maximum_energy = 29.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![
                    remote_im_test_channel("channel-a", behavior_a),
                    remote_im_test_channel("channel-b", behavior_b),
                ],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");

        let mut first = remote_im_test_contact("contact-a-1", "conversation-a-1");
        first.remote_contact_type = "group".to_string();
        first.response_guidance = "联系人旧规则 A".to_string();
        first.group_reply_pacing.assistant_debounce_seconds = 1;
        first.group_reply_pacing.maximum_energy = 1.0;
        let mut second = remote_im_test_contact("contact-a-2", "conversation-a-2");
        second.remote_contact_type = "group".to_string();
        second.response_guidance = "联系人旧规则 B".to_string();
        second.group_reply_pacing.assistant_debounce_seconds = 2;
        second.group_reply_pacing.maximum_energy = 2.0;
        let mut other_channel = remote_im_test_contact("contact-b-1", "conversation-b-1");
        other_channel.channel_id = "channel-b".to_string();
        other_channel.remote_contact_type = "group".to_string();
        other_channel.response_guidance = "联系人旧规则 C".to_string();

        let first_pacing = effective_remote_im_group_reply_pacing(&state, &first);
        let second_pacing = effective_remote_im_group_reply_pacing(&state, &second);
        let other_pacing = effective_remote_im_group_reply_pacing(&state, &other_channel);
        assert_eq!(first_pacing.assistant_debounce_seconds, 31);
        assert_eq!(second_pacing.assistant_debounce_seconds, 31);
        assert_eq!(first_pacing.maximum_energy, 73.0);
        assert_eq!(other_pacing.assistant_debounce_seconds, 47);
        assert_eq!(other_pacing.maximum_energy, 29.0);
        assert_eq!(
            effective_remote_im_channel_response_guidance(&state, &first),
            "渠道 A 规则"
        );
        assert_eq!(
            effective_remote_im_channel_response_guidance(&state, &second),
            "渠道 A 规则"
        );
        assert_eq!(
            effective_remote_im_channel_response_guidance(&state, &other_channel),
            "渠道 B 规则"
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn channel_behavior_energy_ledger_should_remain_contact_scoped() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.positive_energy_phrases = vec!["谢谢".to_string()];
        behavior.group_reply_pacing.positive_energy_delta = 6.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut first = remote_im_test_contact("contact-energy-a", "conversation-energy-a");
        first.remote_contact_type = "group".to_string();
        let mut second = remote_im_test_contact("contact-energy-b", "conversation-energy-b");
        second.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &first).expect("write first contact");
        state_service_upsert_remote_im_contact(&state, &second).expect("write second contact");

        remote_im_apply_inbound_group_energy(&state, &first, "sender-a", "谢谢")
            .expect("settle first contact energy");
        let first_checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &first.id)
            .expect("read first checkpoint")
            .expect("first checkpoint");
        assert!(first_checkpoint.energy.is_some());
        assert!(state_service_get_remote_im_contact_checkpoint(&state, &second.id)
            .expect("read second checkpoint")
            .is_none());
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn group_reply_gate_should_skip_energy_and_cooldown_for_mention_but_keep_permission_checks() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.energy_recovery_per_second = 0.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-energy-mention", "conversation-energy-mention");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(0.0),
                energy_updated_at: Some(now_iso()),
                last_success_reply_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write contact energy");

        // 非点名：能量为 0 且刚回复过，拒绝。
        let blocked = remote_im_group_reply_gate(&state, &contact, false, false)
            .expect("read non-mention gate");
        assert!(!blocked.allowed);

        // 点名：跳过能量与回复冷却，放行。
        // 点名走焦点档，字数上限取 focus_reply_max_chars（默认 200）；常规档才是 20。
        let mention = remote_im_group_reply_gate(&state, &contact, true, true)
            .expect("read mention gate");
        assert!(mention.allowed);
        assert_eq!(mention.max_chars, 200);

        // 点名也不能绕过收发许可。
        let mut denied_contact = contact.clone();
        denied_contact.allow_send = false;
        let denied = remote_im_group_reply_gate(&state, &denied_contact, true, true)
            .expect("read denied mention gate");
        assert!(!denied.allowed);

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn group_reply_gate_should_not_estimate_reply_cost_before_generation() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.base_reply_energy_cost = 100.0;
        behavior.group_reply_pacing.energy_cost_per_character = 100.0;
        behavior.group_reply_pacing.energy_recovery_per_second = 0.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-energy-gate", "conversation-energy-gate");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(0.01),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write contact energy");

        let gate = remote_im_group_reply_gate(&state, &contact, false, false)
            .expect("read reply gate");
        assert!(gate.allowed);
        assert_eq!(gate.max_chars, 20);
        assert!((gate.energy - 0.01).abs() < 0.01);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn inspection_energy_should_count_same_positive_phrase_once_per_batch() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.positive_energy_phrases = vec!["谢谢".to_string()];
        behavior.group_reply_pacing.positive_energy_delta = 6.0;
        behavior.group_reply_pacing.energy_recovery_per_second = 0.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-energy-batch", "conversation-energy-batch");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(0.0),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write contact");
        let mut first = remote_im_test_group_user_message("sender-a");
        first.id = "energy-batch-1".to_string();
        first.parts = vec![MessagePart::Text {
            text: "谢谢，收到".to_string(),
            reasoning_content: None,
        }];
        let mut second = remote_im_test_group_user_message("sender-b");
        second.id = "energy-batch-2".to_string();
        second.parts = vec![MessagePart::Text {
            text: "再次谢谢".to_string(),
            reasoning_content: None,
        }];
        remote_im_apply_group_energy_for_messages(&state, &contact, &[first, second])
            .expect("settle inspection batch energy");
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read batch checkpoint")
            .expect("checkpoint exists");
        assert_eq!(checkpoint.energy, Some(6.0));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn inspection_negative_energy_should_stop_at_negative_maximum() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.negative_energy_phrases = vec!["烦".to_string()];
        behavior.group_reply_pacing.negative_energy_delta = -15.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact(
            "contact-negative-energy-batch",
            "conversation-negative-energy-batch",
        );
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(-95.0),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write contact");
        let mut message = remote_im_test_group_user_message("sender-a");
        message.id = "negative-energy-batch-1".to_string();
        message.parts = vec![MessagePart::Text {
            text: "太烦了".to_string(),
            reasoning_content: None,
        }];

        remote_im_apply_group_energy_for_messages(&state, &contact, &[message])
            .expect("settle negative inspection energy");
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read negative checkpoint")
            .expect("checkpoint exists");
        assert_eq!(checkpoint.energy, Some(-100.0));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn contact_dashboard_snapshot_should_use_backend_energy_presence_and_watermark() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.maximum_energy = 100.0;
        behavior.group_reply_pacing.energy_recovery_per_second = 0.0;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-dashboard", "conversation-dashboard");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                atomic_revision: 7,
                energy: Some(-25.0),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write dashboard checkpoint");
        lock_remote_im_contact_runtime_states(&state)
            .expect("lock dashboard runtime")
            .insert(
                contact.id.clone(),
                RemoteImContactRuntimeState {
                    presence_state: RemoteImPresenceState::Present,
                    last_presence_at: Some("2026-07-19T00:00:00Z".to_string()),
                    ..RemoteImContactRuntimeState::default()
                },
            );

        let snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read dashboard snapshot");
        assert_eq!(snapshot.contact_id, contact.id);
        assert_eq!(snapshot.presence, "present");
        assert_eq!(snapshot.energy, -25.0);
        assert_eq!(snapshot.maximum_energy, 100.0);
        assert_eq!(snapshot.energy_percent, -25.0);
        assert!(snapshot.watermark.contains("checkpoint:7"));
        assert!(snapshot.watermark.contains("presence:present"));
        assert!(snapshot.busy_kinds.is_empty());
        assert!(snapshot.watermark.contains("busy:|"));

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 仪表盘忙状态测试的共用底座：一个群聊联系人与一份可写入的运行态。
    fn remote_im_dashboard_busy_test_state() -> (AppState, RemoteImContact) {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-busy", "conversation-busy");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write busy contact");
        lock_remote_im_contact_runtime_states(&state)
            .expect("lock busy runtime")
            .insert(
                contact.id.clone(),
                RemoteImContactRuntimeState {
                    presence_state: RemoteImPresenceState::Present,
                    ..RemoteImContactRuntimeState::default()
                },
            );
        (state, contact)
    }

    fn remote_im_dashboard_busy_test_register_delegate(state: &AppState, contact_id: &str) {
        lock_remote_im_reply_delegate_runtimes(state)
            .expect("lock delegate runtimes")
            .insert(
                "delegate-busy".to_string(),
                RemoteImReplyDelegateRuntime {
                    delegate_id: "delegate-busy".to_string(),
                    contact_id: contact_id.to_string(),
                    conversation_id: "conversation-busy".to_string(),
                    trigger_message_id: "trigger-busy".to_string(),
                    started_at: now_iso(),
                    prompt_snapshot_messages: vec![remote_im_test_group_user_message("user-busy")],
                    guidance_messages: std::collections::VecDeque::new(),
                    consumed_guidance_messages: Vec::new(),
                    cancelled: false,
                    terminal: false,
                    session_agent_id: "agent-busy".to_string(),
                    group_reply_focus: false,
                    group_reply_max_chars: None,
                },
            );
    }

    #[test]
    fn contact_dashboard_busy_kinds_should_report_running_reply_delegate() {
        let (state, contact) = remote_im_dashboard_busy_test_state();
        remote_im_dashboard_busy_test_register_delegate(&state, &contact.id);

        let snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read dashboard snapshot");
        assert_eq!(snapshot.busy_kinds, vec!["replyDelegate".to_string()]);
        assert!(snapshot.watermark.contains("busy:replyDelegate"));

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn contact_dashboard_busy_kinds_should_follow_inspection_work_state() {
        let (state, contact) = remote_im_dashboard_busy_test_state();
        remote_im_apply_inspection_work_state(&state, &contact.id, RemoteImWorkState::Busy);

        let busy_snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read busy dashboard snapshot");
        assert_eq!(busy_snapshot.busy_kinds, vec!["inspection".to_string()]);
        assert!(busy_snapshot.watermark.contains("busy:inspection"));

        // 巡检结束出口必须把 work_state 收回空闲，否则仪表盘会永远亮着「巡检执行中」。
        remote_im_finish_inspection(&state, Some(&contact), &contact.id, "单测收尾");
        let idle_snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read idle dashboard snapshot");
        assert!(idle_snapshot.busy_kinds.is_empty());

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn contact_dashboard_busy_kinds_should_order_delegate_before_inspection() {
        let (state, contact) = remote_im_dashboard_busy_test_state();
        remote_im_dashboard_busy_test_register_delegate(&state, &contact.id);
        remote_im_apply_inspection_work_state(&state, &contact.id, RemoteImWorkState::Busy);

        let snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read dashboard snapshot");
        assert_eq!(
            snapshot.busy_kinds,
            vec!["replyDelegate".to_string(), "inspection".to_string()]
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn unreadable_channel_behavior_config_should_fall_back_without_interrupting_group_processing() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-fallback", "conversation-fallback");
        contact.remote_contact_type = "group".to_string();
        contact.group_reply_pacing.maximum_energy = 1.0;
        contact.response_guidance = "联系人旧规则".to_string();
        let pacing = effective_remote_im_group_reply_pacing(&state, &contact);
        assert_eq!(pacing, RemoteImGroupReplyPacing::default());
        assert_eq!(
            effective_remote_im_channel_response_guidance(&state, &contact),
            default_remote_im_contact_response_guidance()
        );
        assert!(!remote_im_group_reply_focus_matches(&state, &contact, "任意文本"));
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_channel_behavior_save_should_reschedule_next_inspection() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.assistant_debounce_seconds = 3600;
        behavior.group_reply_pacing.secretary_inspection_seconds = 3600;
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write channel behavior config");
        let mut contact = remote_im_test_contact("contact-reconfigure", "conversation-reconfigure");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let mut message = remote_im_test_group_user_message("user-a");
        message.id = "message-reconfigure".to_string();
        let event = create_pending_event(
            "event-reconfigure".to_string(),
            "conversation-reconfigure".to_string(),
            vec![message],
            true,
            ChatSessionInfo {
                agent_id: "agent-a".to_string(),
            },
            RemoteImMessageSource {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-reconfigure".to_string(),
                remote_contact_name: "重排群".to_string(),
                sender_id: "user-a".to_string(),
                sender_name: "用户A".to_string(),
                sender_avatar_url: None,
                platform_message_id: None,
            },
        );
        observe_remote_im_persisted_event(&state, &contact, &event);
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let (previous_due_at, previous_anchor) = {
            let store = lock_remote_im_inspection_schedule_store();
            let entry = store.next_inspection.get(&key).expect("scheduled group state");
            (entry.due_at, entry.anchor_message_id.clone())
        };

        let result = remote_im_reconfigure_channel_behavior_inner(&state, "channel-a");
        assert_eq!(result.reconfigured_contacts, 1);
        assert_eq!(result.skipped_contacts, 0);
        let mut store = lock_remote_im_inspection_schedule_store();
        let reconfigured = store.next_inspection.get(&key).expect("reconfigured group state");
        assert_ne!(reconfigured.due_at, previous_due_at);
        assert_eq!(reconfigured.anchor_message_id, previous_anchor);
        assert_eq!(reconfigured.kind, RemoteImGroupReplyTimerKind::NonMention);
        store.next_inspection.remove(&key);
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_reply_delegate_title_should_use_trigger_message_snippet() {
        let now = now_iso();
        let message = test_text_message("user", "  fairy，今天有什么新闻  ", &now);
        let title = remote_im_reply_delegate_title("contact-uuid", &message);
        assert_eq!(title, "远程应答 · fairy，今天有什么新闻");
    }

    #[test]
    fn remote_im_reply_delegate_title_should_truncate_and_fall_back_to_contact_id() {
        let now = now_iso();
        let long = test_text_message("user", &"字".repeat(40), &now);
        let title = remote_im_reply_delegate_title("contact-uuid", &long);
        assert_eq!(title, format!("远程应答 · {}…", "字".repeat(24)));

        let blank = test_text_message("user", "   ", &now);
        let fallback = remote_im_reply_delegate_title("contact-uuid", &blank);
        assert_eq!(fallback, "远程应答 · contact-uuid");
    }

    // ==================== 联系人自定义分组与批量设置 ====================

    fn seed_remote_im_test_contact(
        state: &AppState,
        channel_id: &str,
        remote_contact_type: &str,
        remote_contact_id: &str,
    ) -> String {
        let contact_id = Uuid::new_v4().to_string();
        let contact = RemoteImContact {
            id: contact_id.clone(),
            channel_id: channel_id.to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: remote_contact_type.to_string(),
            remote_contact_id: remote_contact_id.to_string(),
            remote_contact_name: String::new(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: false,
            allow_send_files: false,
            allow_receive: false,
            activation_mode: "never".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: Vec::new(),
            unmute_keywords: Vec::new(),
            patience_seconds: 0,
            mute_duration_seconds: 0,
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: None,
            processing_mode: "continuous".to_string(),
            response_strategy: "smart_judge".to_string(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: Vec::new(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(state, &contact).expect("seed remote im contact");
        contact_id
    }

    fn create_remote_im_test_group(state: &AppState, channel_id: &str, name: &str) -> RemoteImContactGroup {
        remote_im_create_contact_group_inner(
            state,
            RemoteImContactGroupCreateInput {
                channel_id: channel_id.to_string(),
                name: name.to_string(),
            },
        )
        .expect("create contact group")
    }

    #[test]
    fn remote_im_contact_group_create_should_reject_duplicate_name_within_channel() {
        let state = remote_im_test_state();
        let created = create_remote_im_test_group(&state, "c1", "  工作  ");
        assert_eq!(created.name, "工作");
        assert_eq!(created.channel_id, "c1");

        assert!(
            remote_im_create_contact_group_inner(
                &state,
                RemoteImContactGroupCreateInput {
                    channel_id: "c1".to_string(),
                    name: "工作".to_string(),
                },
            )
            .is_err(),
            "同渠道重名必须拒绝"
        );
        assert!(
            remote_im_create_contact_group_inner(
                &state,
                RemoteImContactGroupCreateInput {
                    channel_id: "c1".to_string(),
                    name: "   ".to_string(),
                },
            )
            .is_err(),
            "空名必须拒绝"
        );

        // 另一个渠道同名可建，且两侧列表互不可见
        let other = create_remote_im_test_group(&state, "c2", "工作");
        assert_ne!(created.id, other.id);
        assert_eq!(
            state_service_list_remote_im_contact_groups(&state, "c1")
                .expect("list c1 groups")
                .len(),
            1
        );
        assert_eq!(
            state_service_list_remote_im_contact_groups(&state, "c2")
                .expect("list c2 groups")
                .len(),
            1
        );
    }

    #[test]
    fn remote_im_contact_group_delete_should_detach_members_to_ungrouped() {
        let state = remote_im_test_state();
        let group = create_remote_im_test_group(&state, "c1", "工作");
        let contact_a = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let contact_b = seed_remote_im_test_contact(&state, "c1", "group", "g2");

        let moved = remote_im_set_contact_group_inner(
            &state,
            RemoteImSetContactGroupInput {
                channel_id: "c1".to_string(),
                contact_ids: vec![contact_a.clone(), contact_b.clone()],
                group_id: Some(group.id.clone()),
            },
        )
        .expect("move contacts into group");
        assert_eq!(moved.moved_contact_count, 2);
        assert_eq!(
            state_service_get_remote_im_contact(&state, &contact_a)
                .expect("read contact")
                .expect("contact exists")
                .group_id
                .as_deref(),
            Some(group.id.as_str())
        );

        let deleted = remote_im_delete_contact_group_inner(
            &state,
            RemoteImContactGroupDeleteInput {
                group_id: group.id.clone(),
            },
        )
        .expect("delete group");
        assert_eq!(deleted.detached_contact_count, 2);
        assert!(state_service_list_remote_im_contact_groups(&state, "c1")
            .expect("list groups")
            .is_empty());
        // 联系人本身保留，只是不再属于任何分组
        assert!(state_service_get_remote_im_contact(&state, &contact_a)
            .expect("read contact")
            .expect("contact exists")
            .group_id
            .is_none());
        assert!(remote_im_delete_contact_group_inner(
            &state,
            RemoteImContactGroupDeleteInput {
                group_id: group.id,
            },
        )
        .is_err());
    }

    #[test]
    fn remote_im_set_contact_group_should_reject_other_channel_contact() {
        let state = remote_im_test_state();
        let group = create_remote_im_test_group(&state, "c1", "工作");
        let other_channel_contact = seed_remote_im_test_contact(&state, "c2", "group", "g9");

        let err = remote_im_set_contact_group_inner(
            &state,
            RemoteImSetContactGroupInput {
                channel_id: "c1".to_string(),
                contact_ids: vec![other_channel_contact.clone()],
                group_id: Some(group.id.clone()),
            },
        )
        .expect_err("跨渠道移动必须拒绝");
        assert!(err.contains("不属于该渠道"), "unexpected error: {err}");
        assert!(state_service_get_remote_im_contact(&state, &other_channel_contact)
            .expect("read contact")
            .expect("contact exists")
            .group_id
            .is_none());
    }

    #[test]
    fn remote_im_batch_patch_contact_settings_should_apply_selected_fields() {
        let state = remote_im_test_state();
        let group_contact = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let private_contact = seed_remote_im_test_contact(&state, "c1", "private", "u1");

        let result = remote_im_batch_patch_contact_settings_inner(
            &state,
            RemoteImBatchContactSettingsInput {
                contact_ids: vec![group_contact.clone(), private_contact.clone()],
                agent_id: None,
                processing_mode: Some("qa".to_string()),
                activation_mode: Some("keyword".to_string()),
                activation_keywords: Some(vec!["你好".to_string()]),
                response_strategy: Some("always_reply".to_string()),
                allow_communication: Some(true),
                allow_send_files: Some(true),
                workspace_access: None,
            },
        )
        .expect("batch patch");
        assert_eq!(result.updated_contact_ids.len(), 2);
        assert!(result
            .updated_contact_ids
            .iter()
            .any(|id| id == &group_contact));

        let group_after = state_service_get_remote_im_contact(&state, &group_contact)
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(group_after.processing_mode, "qa");
        assert_eq!(group_after.activation_mode, "keyword");
        assert_eq!(group_after.activation_keywords, vec!["你好".to_string()]);
        assert_eq!(group_after.response_strategy, "always_reply");
        assert!(group_after.allow_receive);
        assert!(group_after.allow_send);
        assert!(group_after.allow_send_files);
        // 未勾选的项（处理人格）必须保持原样
        assert!(group_after.bound_agent_id.is_none());

        // 私有联系人恒为始终入场 + 始终回复，且不保留点名关键词
        let private_after = state_service_get_remote_im_contact(&state, &private_contact)
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(private_after.processing_mode, "qa");
        assert_eq!(private_after.activation_mode, "always");
        assert!(private_after.activation_keywords.is_empty());
        assert_eq!(private_after.response_strategy, "always_reply");
    }

    #[test]
    fn remote_im_batch_patch_contact_settings_should_abort_when_contact_missing() {
        let state = remote_im_test_state();
        let existing = seed_remote_im_test_contact(&state, "c1", "group", "g1");

        let err = remote_im_batch_patch_contact_settings_inner(
            &state,
            RemoteImBatchContactSettingsInput {
                contact_ids: vec![existing.clone(), "missing-contact".to_string()],
                agent_id: None,
                processing_mode: Some("qa".to_string()),
                activation_mode: None,
                activation_keywords: None,
                response_strategy: None,
                allow_communication: None,
                allow_send_files: None,
                workspace_access: None,
            },
        )
        .expect_err("含不存在联系人时必须整体拒绝");
        assert!(err.contains("未找到远程联系人"), "unexpected error: {err}");

        // 已存在的联系人不能被写入半截
        let after = state_service_get_remote_im_contact(&state, &existing)
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(after.processing_mode, "continuous");

        assert!(
            remote_im_batch_patch_contact_settings_inner(
                &state,
                RemoteImBatchContactSettingsInput {
                    contact_ids: vec![existing.clone()],
                    agent_id: None,
                    processing_mode: None,
                    activation_mode: None,
                    activation_keywords: None,
                    response_strategy: None,
                    allow_communication: None,
                    allow_send_files: None,
                    workspace_access: None,
                },
            )
            .is_err(),
            "一项变更都没有时必须拒绝"
        );
    }

    #[test]
    fn remote_im_batch_patch_contact_settings_should_unify_workspace_access() {
        let state = remote_im_test_state();
        let contact_id = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        contact.shell_workspaces = vec![
            ShellWorkspaceConfig {
                id: "ws-1".to_string(),
                name: "story".to_string(),
                path: "E:/github/story".to_string(),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string(),
                built_in: false,
            },
            ShellWorkspaceConfig {
                id: "ws-2".to_string(),
                name: "easy_call_ai".to_string(),
                path: "E:/github/easy_call_ai".to_string(),
                level: "secondary".to_string(),
                access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                built_in: false,
            },
        ];
        state_service_upsert_remote_im_contact(&state, &contact).expect("seed workspaces");

        let result = remote_im_batch_patch_contact_settings_inner(
            &state,
            RemoteImBatchContactSettingsInput {
                contact_ids: vec![contact_id.clone()],
                agent_id: None,
                processing_mode: None,
                activation_mode: None,
                activation_keywords: None,
                response_strategy: None,
                allow_communication: None,
                allow_send_files: None,
                workspace_access: Some("full_access".to_string()),
            },
        )
        .expect("batch patch workspaces");
        assert_eq!(result.updated_workspace_contact_count, 1);

        let after = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(after.shell_workspaces.len(), 2);
        assert!(after
            .shell_workspaces
            .iter()
            .all(|workspace| workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS));
        // 路径与层级不能被改动
        assert_eq!(after.shell_workspaces[0].path, "E:/github/story");
        assert_eq!(after.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_MAIN);
    }

    #[test]
    fn remote_im_contact_group_id_should_default_to_none_for_legacy_record() {
        let state = remote_im_test_state();
        let platform_value =
            serde_json::to_value(RemoteImPlatform::OnebotV11).expect("serialize platform");
        let platform_str = platform_value.as_str().expect("platform is string").to_string();
        let legacy_json = serde_json::json!({
            "id": "legacy-contact",
            "channelId": "c1",
            "platform": platform_value,
            "remoteContactType": "group",
            "remoteContactId": "g1",
            "remoteContactName": "旧记录",
            "activationMode": "never",
        })
        .to_string();
        {
            let conn = state_db_open(&state.data_path).expect("open state db");
            conn.execute(
                "INSERT INTO remote_im_contacts(id, channel_id, platform, remote_contact_type, remote_contact_id, config_json)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params!["legacy-contact", "c1", platform_str, "group", "g1", legacy_json],
            )
            .expect("insert legacy contact");
        }

        let contact = state_service_get_remote_im_contact(&state, "legacy-contact")
            .expect("read legacy contact")
            .expect("legacy contact exists");
        assert!(contact.group_id.is_none());
        assert_eq!(contact.activation_mode, "never");
        assert_eq!(contact.remote_contact_name, "旧记录");
    }

    // ==================== 巡检游标读取起点 ====================

    fn cursor_test_conversation(conversation_id: &str, messages: Vec<ChatMessage>) -> Conversation {
        Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: conversation_id.to_string(),
            title: "巡检游标测试".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "inactive".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages,
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None,
            team: TeamState::default(),
            last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        }
    }

    fn cursor_test_contact_message(
        message_id: &str,
        text: &str,
        contact: &RemoteImContact,
    ) -> ChatMessage {
        ChatMessage {
            id: message_id.to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "origin": {
                    "kind": "remote_im",
                    "channel_id": contact.channel_id,
                    "contact_type": contact.remote_contact_type,
                    "contact_id": contact.remote_contact_id,
                    "platform_message_id": message_id
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        }
    }

    fn cursor_test_compaction_message(message_id: &str) -> ChatMessage {
        ChatMessage {
            id: message_id.to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "历史压缩摘要".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "messageMeta": { "kind": "context_compaction" }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        }
    }

    #[test]
    fn cursor_missing_message_should_read_from_after_latest_compaction_summary() {
        let state = remote_im_test_state();
        let mut contact =
            remote_im_test_contact("contact-cursor-gone", "conversation-cursor-gone");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let conversation_id = "conversation-cursor-gone";
        let conversation = cursor_test_conversation(
            conversation_id,
            vec![
                cursor_test_contact_message("cursor-before-summary", "摘要之前", &contact),
                cursor_test_compaction_message("cursor-summary"),
                cursor_test_contact_message("cursor-after-summary", "厉害", &contact),
            ],
        );
        let paths = message_store::message_store_paths(&state.data_path, conversation_id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&paths, &conversation).expect("write snapshot");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                processed_cursor_message_id: Some("cursor-message-gone".to_string()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write cursor");

        let origin = remote_im_cursor_read_origin_sequence(
            &state,
            &contact,
            conversation_id,
            Some("cursor-message-gone"),
        )
        .expect("read origin");
        assert!(origin.is_some(), "应从摘要之后开始，而不是会话开头");

        let range =
            remote_im_read_cursor_range(&state, conversation_id, origin, "cursor-after-summary")
                .expect("read range");
        assert_eq!(range.len(), 1, "区间只应包含摘要之后那条消息");
        assert_eq!(range[0].id, "cursor-after-summary");

        let advanced = remote_im_advance_contact_cursor(
            &state,
            &contact,
            conversation_id,
            "cursor-after-summary",
        )
        .expect("advance cursor");
        assert!(advanced, "游标应推进到最新一条");
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint exists");
        assert_eq!(
            checkpoint.processed_cursor_message_id.as_deref(),
            Some("cursor-after-summary")
        );
        // 正负词只结算一次：摘要里没有正向词，只算摘要之后那条。
        assert!(
            checkpoint.energy.unwrap_or_default() > 0.0,
            "摘要之后那条的正向词应已结算，energy={:?}",
            checkpoint.energy
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn cursor_missing_without_summary_should_read_from_conversation_start() {
        let state = remote_im_test_state();
        let mut contact =
            remote_im_test_contact("contact-cursor-nosummary", "conversation-cursor-nosummary");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let conversation_id = "conversation-cursor-nosummary";
        let conversation = cursor_test_conversation(
            conversation_id,
            vec![
                cursor_test_contact_message("cursor-first", "第一条", &contact),
                cursor_test_contact_message("cursor-second", "第二条", &contact),
            ],
        );
        let paths = message_store::message_store_paths(&state.data_path, conversation_id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&paths, &conversation).expect("write snapshot");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                processed_cursor_message_id: Some("cursor-message-gone".to_string()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write cursor");

        let origin = remote_im_cursor_read_origin_sequence(
            &state,
            &contact,
            conversation_id,
            Some("cursor-message-gone"),
        )
        .expect("read origin");
        assert!(origin.is_none(), "没有摘要时应从会话第一条开始");

        let range = remote_im_read_cursor_range(&state, conversation_id, origin, "cursor-second")
            .expect("read range");
        assert_eq!(
            range.iter().map(|message| message.id.as_str()).collect::<Vec<_>>(),
            vec!["cursor-first", "cursor-second"]
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn cursor_existing_message_should_keep_reading_after_cursor_only() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-cursor-ok", "conversation-cursor-ok");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let conversation_id = "conversation-cursor-ok";
        let conversation = cursor_test_conversation(
            conversation_id,
            vec![
                cursor_test_contact_message("cursor-kept-1", "旧消息", &contact),
                cursor_test_contact_message("cursor-kept-2", "新消息", &contact),
            ],
        );
        let paths = message_store::message_store_paths(&state.data_path, conversation_id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&paths, &conversation).expect("write snapshot");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                processed_cursor_message_id: Some("cursor-kept-1".to_string()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write cursor");

        let origin = remote_im_cursor_read_origin_sequence(
            &state,
            &contact,
            conversation_id,
            Some("cursor-kept-1"),
        )
        .expect("read origin");
        assert!(origin.is_some(), "游标消息存在时应从它之后读");
        let range = remote_im_read_cursor_range(&state, conversation_id, origin, "cursor-kept-2")
            .expect("read range");
        assert_eq!(
            range.iter().map(|message| message.id.as_str()).collect::<Vec<_>>(),
            vec!["cursor-kept-2"],
            "游标消息本身不应再进区间"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    // ==================== 看群闹钟是否重排 ====================

    fn chain_test_event(
        event_id: &str,
        conversation_id: &str,
        contact: &RemoteImContact,
        message_id: &str,
    ) -> ChatPendingEvent {
        let mut message = remote_im_test_group_user_message("user-a");
        message.id = message_id.to_string();
        create_pending_event(
            event_id.to_string(),
            conversation_id.to_string(),
            vec![message],
            true,
            ChatSessionInfo {
                agent_id: "agent-a".to_string(),
            },
            RemoteImMessageSource {
                channel_id: contact.channel_id.clone(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: contact.remote_contact_type.clone(),
                remote_contact_id: contact.remote_contact_id.clone(),
                remote_contact_name: contact.remote_contact_name.clone(),
                sender_id: "user-a".to_string(),
                sender_name: "user-a".to_string(),
                sender_avatar_url: None,
                platform_message_id: None,
            },
        )
    }

    #[test]
    fn alarm_should_disappear_right_after_the_watch_starts() {
        let state = remote_im_test_state();
        // 渠道要存在且启用，否则准入会拦住这一轮，走不到「到点看群」。
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel(
                    "channel-a",
                    RemoteImChannelBehaviorSettings::default(),
                )],
                ..AppConfig::default()
            },
        )
        .expect("write channel config");
        let mut contact = remote_im_test_contact("contact-alarm", "conversation-alarm");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let due_at = std::time::Instant::now();
        lock_remote_im_inspection_schedule_store().next_inspection.insert(
            key.clone(),
            RemoteImInspectionSchedule {
                // 用点名路径：跳过能量门，直接走到点看群，避免能量不足的重置干扰本测试。
                kind: RemoteImGroupReplyTimerKind::Mention,
                due_at,
                anchor_message_id: "alarm-1".to_string(),
                event: chain_test_event("alarm-event", "conversation-alarm", &contact, "alarm-1"),
            },
        );

        test_runtime().block_on(remote_im_group_reply_handle_timer(
            &state,
            RemoteImGroupReplyTimerAction {
                state_key: key.clone(),
                contact_id: contact.id.clone(),
                kind: RemoteImGroupReplyTimerKind::Mention,
                due_at,
                delay: std::time::Duration::ZERO,
            },
        ));

        assert!(
            lock_remote_im_inspection_schedule_store()
                .next_inspection
                .get(&key)
                .is_none(),
            "到点看群之后不应留下闹钟项"
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn inspection_chain_should_restart_from_new_inbound_after_stop() {
        let state = remote_im_test_state();
        let mut contact =
            remote_im_test_contact("contact-chain-restart", "conversation-chain-restart");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let event = chain_test_event(
            "chain-restart-event",
            "conversation-chain-restart",
            &contact,
            "chain-restart-1",
        );

        // 停链后没有排期项：新消息入库应重新排第一轮。
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        assert!(!lock_remote_im_inspection_schedule_store()
            .next_inspection
            .contains_key(&key));

        observe_remote_im_persisted_event(&state, &contact, &event);

        assert!(
            lock_remote_im_inspection_schedule_store()
                .next_inspection
                .contains_key(&key),
            "新消息入库后应重新排第一轮"
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn mention_delay_should_shorten_remaining_without_extending_it() {
        let mut pacing = RemoteImGroupReplyPacing::default();
        pacing.assistant_debounce_seconds = 3;
        let mention = RemoteImGroupReplyTimerKind::Mention;
        // 常规周期还剩 20 秒：用点名加速秒数 3 秒。
        assert_eq!(
            remote_im_group_reply_timer_delay(
                &pacing,
                mention,
                Some(std::time::Duration::from_secs(20))
            ),
            std::time::Duration::from_secs(3)
        );
        // 只剩 1 秒：保持 1 秒，绝不被拉长。
        assert_eq!(
            remote_im_group_reply_timer_delay(
                &pacing,
                mention,
                Some(std::time::Duration::from_secs(1))
            ),
            std::time::Duration::from_secs(1)
        );
        // 只剩 100 毫秒：保留毫秒精度，不退化成整秒。
        assert_eq!(
            remote_im_group_reply_timer_delay(
                &pacing,
                mention,
                Some(std::time::Duration::from_millis(100))
            ),
            std::time::Duration::from_millis(100)
        );
        // 没有排期项（第一条消息就是点名）：直接用点名加速秒数。
        assert_eq!(
            remote_im_group_reply_timer_delay(&pacing, mention, None),
            std::time::Duration::from_secs(3)
        );
        // 点名秒数与剩余都为 0：结果就是 0。
        pacing.assistant_debounce_seconds = 0;
        assert_eq!(
            remote_im_group_reply_timer_delay(&pacing, mention, Some(std::time::Duration::ZERO)),
            std::time::Duration::ZERO
        );
    }

    #[test]
    fn onebot_group_member_cache_should_be_written_by_group_identity() {
        let state = remote_im_test_state();
        let mut contact =
            remote_im_test_contact("contact-member-cache", "conversation-member-cache");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-member-cache".to_string();
        contact.channel_id = "channel-a".to_string();
        contact.onebot_group_members = Vec::new();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let member = RemoteImGroupMemberInfo {
            user_id: "user-1".to_string(),
            nickname: "甲".to_string(),
            card: String::new(),
            display_name: "甲".to_string(),
            updated_at: Some(now_iso()),
            raw: None,
        };
        // 入站走缓冲后入队不再返回联系人 ID：按群身份自己查，能查到就写。
        onebot_persist_group_member_cache(
            &state,
            "channel-a",
            "group-member-cache",
            vec![member.clone()],
        )
        .expect("persist group member cache");

        let stored = state_service_get_remote_im_contact(&state, &contact.id)
            .expect("read contact")
            .expect("contact exists");
        assert!(
            stored
                .onebot_group_members
                .iter()
                .any(|item| item.user_id == "user-1"),
            "群成员应写入联系人：{:?}",
            stored.onebot_group_members
        );

        // 联系人尚未建立（群第一条消息）：跳过且不报错。
        onebot_persist_group_member_cache(
            &state,
            "channel-a",
            "group-not-created",
            vec![member],
        )
        .expect("skip when contact is missing");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn inbound_message_should_not_reset_countdown_while_sleeping() {
        let state = remote_im_test_state();
        let mut contact =
            remote_im_test_contact("contact-countdown", "conversation-countdown");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let key = remote_im_group_reply_state_key(&state, &contact.id);

        observe_remote_im_persisted_event(
            &state,
            &contact,
            &chain_test_event("countdown-event-1", "conversation-countdown", &contact, "countdown-1"),
        );
        let before = lock_remote_im_inspection_schedule_store()
            .next_inspection
            .get(&key)
            .expect("scheduled")
            .due_at;

        // 等待期间又来一条普通消息：周期不重置。
        observe_remote_im_persisted_event(
            &state,
            &contact,
            &chain_test_event("countdown-event-2", "conversation-countdown", &contact, "countdown-2"),
        );
        let after = lock_remote_im_inspection_schedule_store()
            .next_inspection
            .get(&key)
            .expect("still scheduled")
            .due_at;
        assert_eq!(before, after, "等待期间来消息不应重置倒计时");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn reset_countdown_should_start_new_alarm_after_the_watch_ended() {
        // 一轮看群结束后闹钟项消失：此后入库的消息会重新起一轮。
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-after-watch", "conversation-after-watch");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        assert!(!lock_remote_im_inspection_schedule_store()
            .next_inspection
            .contains_key(&key));

        observe_remote_im_persisted_event(
            &state,
            &contact,
            &chain_test_event(
                "after-watch-event",
                "conversation-after-watch",
                &contact,
                "after-watch-1",
            ),
        );

        assert!(
            lock_remote_im_inspection_schedule_store()
                .next_inspection
                .contains_key(&key),
            "没有闹钟时新消息应起新一轮"
        );
        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    // 外发落点每发一次就扣一次能量：第二次外发后能量必须更低。
    #[tokio::test]
    async fn each_sent_text_should_charge_energy_once() {
        let state = remote_im_test_state();
        let channel = RemoteImChannelConfig {
            short_id: None,
            id: "channel-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({ "mockSend": true }),
            receive_files: false,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        };
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![channel],
                ..AppConfig::default()
            },
        )
        .expect("write channel config");
        let mut contact =
            remote_im_test_contact("contact-round-send", "conversation-round-send");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-round-send".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let source = RemoteImActivationSource {
            channel_id: contact.channel_id.clone(),
            platform: contact.platform.clone(),
            remote_contact_type: contact.remote_contact_type.clone(),
            remote_contact_id: contact.remote_contact_id.clone(),
            remote_contact_name: contact.remote_contact_name.clone(),
        };

        // 每轮正文都在产出点各发一次、各扣一次能量。
        spawn_remote_im_auto_send_intermediate_text(
            state.clone(),
            source.clone(),
            "第一轮正文".to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let energy_after_first = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint exists")
            .energy
            .unwrap_or_default();

        spawn_remote_im_auto_send_intermediate_text(
            state.clone(),
            source.clone(),
            "第二轮正文".to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;

        let energy_after_second = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint exists")
            .energy
            .unwrap_or_default();
        assert!(
            energy_after_second < energy_after_first,
            "每条发出的正文各扣一次能量：first={energy_after_first}，second={energy_after_second}"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    // 正文产出点就是唯一发送点：两处收尾返回之前必须已经发出，带工具调用的一轮必须在执行工具之前发出。
    // 只断言「调一次发一次」挡不住发送调用被挪到 return 之后或工具执行之后，所以这里读源码钉位置。
    #[test]
    fn remote_im_send_should_sit_before_final_return_and_before_tool_execution() {
        const SEND_CALL: &str = "maybe_spawn_remote_im_round_intermediate_send(";
        // 轮次体现在只有一处：`tool_loop/tool_loop_runtime.rs`。
        // 旧线性流程那两份轮次体（流式一套、非流式一套）已随旧调度链从 `tool_loop.rs` 物理删除，
        // 所以这里不再逐文件拼数，锚点跟着代码走。
        // 仍然按文件扫、不跨文件拼接：将来若再拆成两个文件，一半在 A、一半在 B 拼起来也能过，
        // 那等于把断言放宽了。
        let cases: [(&str, &str); 1] = [(
            "tool_loop/tool_loop_runtime.rs",
            "return Ok(ToolLoopRequestStep::Finished)",
        )];
        for (relative, return_marker) in cases {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("features")
                .join("chat")
                .join("model_runtime")
                .join("provider_and_stream")
                .join(relative);
            let content = std::fs::read_to_string(&file).expect("read tool loop");

            let mut final_returns = 0usize;
            let mut middle_rounds = 0usize;
            let mut cursor = 0usize;
            // 一次轮次收尾 = 最后一轮分支 + 其后紧邻的中间轮分支。
            while let Some(offset) = content[cursor..].find("if turn_tool_calls.is_empty() {") {
                let branch_at = cursor + offset;
                let remainder = &content[branch_at..];
                let return_offset = remainder
                    .find(return_marker)
                    .unwrap_or_else(|| panic!("{relative}：最后一轮分支必须以收尾返回结束"));
                let final_section = &remainder[..return_offset];
                let send_offset = final_section
                    .rfind(SEND_CALL)
                    .unwrap_or_else(|| {
                        panic!("{relative}：最后一轮正文必须在收尾返回之前发出")
                    });
                assert!(
                    send_offset < return_offset,
                    "{relative}：最后一轮正文的发送调用必须排在收尾返回之前"
                );
                final_returns += 1;

                let after_return = &remainder[return_offset..];
                let push_offset = after_return
                    .find("messages.push(assistant_message)")
                    .unwrap_or_else(|| {
                        panic!("{relative}：带工具调用的一轮必须把助手消息写入 messages")
                    });
                assert!(
                    after_return[..push_offset].contains(SEND_CALL),
                    "{relative}：带工具调用的一轮必须在执行工具之前发出本轮正文"
                );
                middle_rounds += 1;

                cursor = branch_at + return_offset + push_offset;
            }

            assert_eq!(final_returns, 1, "{relative}：收尾返回只有一处");
            assert_eq!(middle_rounds, 1, "{relative}：带工具调用的中间轮只有一处");
        }
    }

    // smart_judge 走动态边界时压缩被禁用，tool_loop 上下文为 None；逐轮外发不能再搭它的车，
    // 否则整轮零发送。这条钉住两件事：发送目标在动态边界判断之前构造、发送点只用发送目标。
    #[test]
    fn round_send_target_should_not_depend_on_compaction_context() {
        let provider_and_stream = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("model_runtime")
            .join("provider_and_stream");
        // 流式与非流式轮次已收敛到同一个 `step_request`：发送点只有那两处（收尾轮与中间轮）。
        // 旧的 tool_loop.rs 里那两份轮次体（流式一套、非流式一套）已随旧调度链物理删除，
        // 这里不再逐文件拼数，直接钉当前唯一落点。
        let relative = "tool_loop/tool_loop_runtime.rs";
        {
            let content = std::fs::read_to_string(provider_and_stream.join(relative))
                .expect("read tool loop");
            assert_eq!(
                content
                    .matches(
                        "maybe_spawn_remote_im_round_intermediate_send(send_state, send_target, &turn_text)"
                    )
                    .count(),
                2,
                "{relative}：两个发送点（收尾轮与中间轮）都应只依赖发送目标"
            );
            assert!(
                !content.contains(
                    "maybe_spawn_remote_im_round_intermediate_send(send_state, send_context"
                ),
                "{relative}：发送点不得再依赖压缩上下文：动态边界下它是 None，外发会整轮丢失"
            );
            assert!(
                !content.contains("(tool_abort_state, auto_compaction_context)"),
                "{relative}：引导切点与逐轮外发都不能挂在压缩上下文上，动态边界下它整轮是 None"
            );
        }

        // 准备上下文与压缩段都在 dispatch_exec.rs：只扫这份文件，不拼接其它文件，
        // 否则「一半在 A、一半在 B」拼起来也能过，等于把断言放宽了。
        // 注意这类扫描只能防「代码被删掉」，防不住语义漂移。
        let dispatch_exec = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("chat_and_runtime")
            .join("core_send_inner")
            .join("dispatch_exec.rs");
        let inner = std::fs::read_to_string(&dispatch_exec).expect("read dispatch exec");
        let target_at = inner
            .find("let remote_im_round_send_target")
            .expect("发送目标构造存在");
        let target_block_end = inner[target_at..]
            .find("let tool_loop_auto_compaction_context")
            .map(|offset| target_at + offset)
            .unwrap_or(inner.len());
        let target_block = &inner[target_at..target_block_end];
        assert!(
            !target_block.contains("remote_im_dynamic_boundary"),
            "发送目标不得受动态边界影响：smart_judge 那条链正是被它整轮关掉的"
        );
        assert!(
            !target_block.contains("is_runtime_conversation"),
            "发送目标不得跟随运行时会话一起置空"
        );
    }
    #[test]
    fn quote_cursor_should_continue_after_reload() {
        let state = remote_im_test_state();
        let contact_id = "contact-quote-cursor";
        assert_eq!(remote_im_next_quote_no(&state, contact_id).expect("1"), 1);
        assert_eq!(remote_im_next_quote_no(&state, contact_id).expect("2"), 2);
        assert_eq!(remote_im_next_quote_no(&state, contact_id).expect("3"), 3);
        // 从磁盘重读：游标随联系人落盘，不是只在内存里。
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, contact_id)
            .expect("read checkpoint")
            .expect("checkpoint exists");
        assert_eq!(checkpoint.quote_cursor, 3);
        // 再分配一次：接着 3 往后编，不回头占已丢编号。
        assert_eq!(remote_im_next_quote_no(&state, contact_id).expect("4"), 4);
    }

    
    #[test]
    fn quote_lookup_should_find_stored_quote_no_and_miss_unknown() {
        let state = remote_im_test_state();
        let conversation_id = "conversation-quote-lookup";
        let mut contact = remote_im_test_contact("contact-quote-lookup", conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.platform = RemoteImPlatform::OnebotV11;
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let mut message = cursor_test_contact_message("quote-msg-3", "第三条", &contact);
        message.provider_meta = Some(serde_json::json!({
            "origin": {
                "kind": "remote_im",
                "contact_type": "group",
                "contact_id": contact.remote_contact_id,
                "sender_id": "user-7",
                "sender_name": "张三",
                "platform_message_id": "msg-3",
                "quote_no": 3
            }
        }));
        let conversation = cursor_test_conversation(conversation_id, vec![message]);
        let paths = message_store::message_store_paths(&state.data_path, conversation_id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&paths, &conversation).expect("write snapshot");

        // 查得到：编号 → platform_message_id 的映射真的通。
        assert_eq!(
            remote_im_lookup_quote_target(&state, &contact, 3).expect("lookup 3"),
            Some("msg-3".to_string())
        );
        // 查不到：失效编号返回 None，外发因此不带 reply 段、正文照发。
        assert_eq!(
            remote_im_lookup_quote_target(&state, &contact, 99).expect("lookup 99"),
            None
        );

        // 空表的会话里查任何编号都落到 None。
        let empty_conversation_id = "conversation-quote-empty";
        let mut empty_contact =
            remote_im_test_contact("contact-quote-empty", empty_conversation_id);
        empty_contact.remote_contact_type = "group".to_string();
        empty_contact.platform = RemoteImPlatform::OnebotV11;
        state_service_upsert_remote_im_contact(&state, &empty_contact).expect("write contact");
        assert_eq!(
            remote_im_lookup_quote_target(&state, &empty_contact, 3).expect("lookup empty"),
            None
        );
    }

    /// 写命令必须在联系人门闩上排队：门闩被占用时，另起线程的写命令不得越过它完成。
    ///
    /// 反向变异可咬：把 `remote_im_update_contact_remark_inner` 入口的
    /// `lock_contact_mutation()` 去掉，本用例会在「200ms 内已返回」处失败。
    #[test]
    fn remote_im_contact_write_should_queue_on_contact_mutation_gate() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact("contact-gate", "conversation-gate");
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let gate = lock_contact_mutation().expect("acquire contact gate");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker_state = state.clone();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).expect("signal worker start");
            let result = remote_im_update_contact_remark_inner(
                &worker_state,
                RemoteImContactRemarkUpdateInput {
                    contact_id: "contact-gate".to_string(),
                    remark_name: "并发备注".to_string(),
                },
            );
            done_tx.send(result.is_ok()).expect("signal worker done");
        });

        started_rx.recv().expect("worker started");
        std::thread::sleep(std::time::Duration::from_millis(200));
        match done_rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            other => panic!("写命令没有在联系人门闩上排队，提前返回：{other:?}"),
        }

        drop(gate);
        assert!(
            done_rx.recv().expect("worker finished after gate released"),
            "释放门闩后写命令应成功"
        );
        worker.join().expect("worker join");
    }

    fn seed_remote_im_compaction_test_fixture(
        state: &AppState,
        contact_id: &str,
        conversation_id: &str,
        is_remote_im_contact: bool,
        context_window_tokens: u32,
        message_count: usize,
        message_text_repeat: usize,
    ) -> (RemoteImContact, Vec<ChatMessage>) {
        let mut config = state_read_config_cached(state).expect("read config");
        config.api_configs = vec![ApiConfig {
            id: "api-remote-70".to_string(),
            name: "remote-70".to_string(),
            context_window_tokens,
            ..ApiConfig::default()
        }];
        config.expert_api_config_id = "api-remote-70".to_string();
        state_write_config_cached(state, &config).expect("write config");

        let contact = remote_im_test_contact(contact_id, conversation_id);
        state_service_upsert_remote_im_contact(state, &contact).expect("write contact");

        let now = now_iso();
        let messages: Vec<ChatMessage> = (0..message_count)
            .map(|idx| {
                let mut msg = test_text_message(
                    "user",
                    &format!("msg-{idx:02} {}", "hello world ".repeat(message_text_repeat)),
                    &now,
                );
                msg.id = format!("{conversation_id}-m-{idx:02}");
                msg
            })
            .collect();
        let mut conv = test_chat_conversation(conversation_id, "active", &now);
        conv.conversation_kind = if is_remote_im_contact {
            CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string()
        } else {
            CONVERSATION_KIND_CHAT.to_string()
        };
        conv.preferred_api_config_id = Some("api-remote-70".to_string());
        conv.messages = messages.clone();
        state_schedule_conversation_persist(state, &conv).expect("persist conversation");
        (contact, messages)
    }

    #[test]
    fn remote_im_reply_delegate_register_compacts_at_70_percent_and_preserves_post_cursor_messages() {
        let state = remote_im_test_state();
        // 18 条消息，每条约 45 token（共 ~810 token），窗口设 1_000：
        // 810 / 1000 = 0.81（已过 70%，未到全局 90%）。
        let (contact, messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-compact-70",
            "conv-compact-70",
            true,
            1_000,
            18,
            20,
        );
        // 游标设在 m-14；m-14..=m-17 属于游标及之后的新鲜消息，压缩后必须原样保留。
        remote_im_reset_contact_cursor(&state, &contact, &messages[14].id).expect("set cursor");

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-compact-70",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        assert!(
            runtime
                .prompt_snapshot_messages
                .first()
                .map(|m| is_context_compaction_message(m, m.role.trim()))
                .unwrap_or(false),
            "超过 70% 阈值后，冻结快照首条应为压缩摘要消息"
        );
        let tail_ids: Vec<&str> = runtime
            .prompt_snapshot_messages
            .iter()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.id.as_str())
            .collect();
        let expected_tail_ids: Vec<&str> = messages[14..].iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            tail_ids, expected_tail_ids,
            "游标（m-14）及之后的 4 条消息必须原封不动保留在末尾"
        );
    }

    #[test]
    fn remote_im_reply_delegate_register_skips_compaction_below_70_percent() {
        let state = remote_im_test_state();
        let (contact, messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-below-70",
            "conv-below-70",
            true,
            10_000,
            18,
            20,
        );
        remote_im_reset_contact_cursor(&state, &contact, &messages[14].id).expect("set cursor");

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-below-70",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        assert_eq!(runtime.prompt_snapshot_messages.len(), 18);
        assert!(
            !runtime
                .prompt_snapshot_messages
                .iter()
                .any(|m| is_context_compaction_message(m, m.role.trim())),
            "未达 70% 阈值时不应插入压缩摘要"
        );
    }

    #[test]
    fn remote_im_reply_delegate_register_does_not_block_when_compaction_fails() {
        let state = remote_im_test_state();
        // is_remote_im_contact = false 会让 remote_im_apply_dynamic_wake_compaction 返回 Err，
        // 但兜底压缩失败不能阻断委托创建。
        let (contact, messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-fail-nonblock",
            "conv-fail-nonblock",
            false,
            1_000,
            18,
            20,
        );

        let trigger = messages.last().expect("trigger").clone();
        // 先直接验证门禁确实命中并进入压缩分支（返回 Err 而非 SkippedBelowThreshold）。
        let direct_err = conversation_service_v2()
            .remote_im_apply_dynamic_wake_compaction(
                &state,
                "conv-fail-nonblock",
                &trigger.id,
                None,
                RemoteImWakeCompactionMode::FallbackIfDue {
                    context_window_tokens: 1_000,
                    snapshot_messages: &messages,
                },
            )
            .expect_err("超 70% 阈值后应命中压缩并因非远程会话而返回 Err");
        assert!(
            direct_err.contains("目标不是远程联系人会话"),
            "应真正走到压缩执行失败，实际：{direct_err}"
        );

        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-fail-nonblock",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("压缩失败时委托仍应正常创建");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        assert_eq!(
            runtime.prompt_snapshot_messages.len(),
            18,
            "压缩失败时应沿用未压缩的原始快照继续执行"
        );
    }

    #[test]
    fn remote_im_reply_delegate_register_compacts_below_14_messages_when_tokens_exceed_70_percent() {
        let state = remote_im_test_state();
        // 仅 6 条消息（远少于 14 条低频门禁），但每条约 140 token（共 ~840 token），
        // 窗口设 1_000（占比 0.84 >= 0.70）：条数保底不得否决超 token 的兜底压缩。
        let (contact, messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-low-count-high-token",
            "conv-low-count-high-token",
            true,
            1_000,
            6,
            65,
        );
        // 游标设在 m-04；m-04、m-05 必须原样保留。
        remote_im_reset_contact_cursor(&state, &contact, &messages[4].id).expect("set cursor");

        // 同批对比：正常入场整理（EntryWithHistory）在 < 14 条时仍应受低频门禁保护跳过。
        let entry_outcome = conversation_service_v2()
            .remote_im_apply_dynamic_wake_compaction(
                &state,
                "conv-low-count-high-token",
                &messages[5].id,
                Some(&messages[4].id),
                RemoteImWakeCompactionMode::EntryWithHistory,
            )
            .expect("entry check");
        assert!(
            matches!(
                entry_outcome,
                RemoteImDynamicWakeCompactionOutcome::SkippedLowFrequency {
                    block_message_count: 6
                }
            ),
            "正常入场整理仍应受 14 条保底保护，实际：{entry_outcome:?}"
        );

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-low-count-high-token",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        assert!(
            runtime
                .prompt_snapshot_messages
                .first()
                .map(|m| is_context_compaction_message(m, m.role.trim()))
                .unwrap_or(false),
            "少于 14 条但超过 70% token 时必须压缩"
        );
        let tail_ids: Vec<&str> = runtime
            .prompt_snapshot_messages
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.id.as_str())
            .collect();
        let expected_tail_ids: Vec<&str> = messages[4..].iter().map(|m| m.id.as_str()).collect();
        assert_eq!(tail_ids, expected_tail_ids, "游标及之后消息必须保留");
    }

    #[test]
    fn remote_im_reply_delegate_register_compacts_when_idle_over_24_hours_even_below_token_threshold() {
        let state = remote_im_test_state();
        // 最后一条 assistant 消息在 25 小时前（>= 24 小时），token 远低于 70%，消息数少于 14：
        // 必须触发超时兜底压缩（生成新摘要），且游标及之后消息完整保留。
        let (contact, mut messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-idle-24h",
            "conv-idle-24h",
            true,
            10_000,
            8,
            2,
        );
        let stale_at = (now_utc() - time::Duration::hours(25))
            .format(&time::format_description::well_known::Rfc3339)
            .expect("format rfc3339");
        for msg in &mut messages[..7] {
            msg.created_at = stale_at.clone();
        }
        messages[6].role = "assistant".to_string();
        let mut conv = state_read_conversation_cached(&state, "conv-idle-24h").expect("read conv");
        conv.messages = messages.clone();
        state_schedule_conversation_persist(&state, &conv).expect("persist stale assistant");
        remote_im_reset_contact_cursor(&state, &contact, &messages[6].id).expect("set cursor");

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-idle-24h",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        let first = runtime
            .prompt_snapshot_messages
            .first()
            .expect("first message exists");
        assert!(
            is_context_compaction_message(first, first.role.trim()),
            "token 未超但最后一条 assistant 消息超过 24 小时时必须触发兜底压缩"
        );
        let tail_ids: Vec<&str> = runtime
            .prompt_snapshot_messages
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.id.as_str())
            .collect();
        let expected_tail_ids: Vec<&str> = messages[6..].iter().map(|m| m.id.as_str()).collect();
        assert_eq!(tail_ids, expected_tail_ids, "游标及之后消息必须保留");
    }

    #[test]
    fn remote_im_reply_delegate_register_skips_when_last_assistant_within_23_hours() {
        let state = remote_im_test_state();
        // 最后一条 assistant 消息在 23 小时前（< 24 小时），token 远低于 70%：不应触发压缩。
        let (contact, mut messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-idle-23h",
            "conv-idle-23h",
            true,
            10_000,
            8,
            2,
        );
        let within_23h = (now_utc() - time::Duration::hours(23))
            .format(&time::format_description::well_known::Rfc3339)
            .expect("format rfc3339");
        for msg in &mut messages[..7] {
            msg.created_at = within_23h.clone();
        }
        messages[6].role = "assistant".to_string();
        let mut conv = state_read_conversation_cached(&state, "conv-idle-23h").expect("read conv");
        conv.messages = messages.clone();
        state_schedule_conversation_persist(&state, &conv).expect("persist 23h assistant");
        remote_im_reset_contact_cursor(&state, &contact, &messages[6].id).expect("set cursor");

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-idle-23h",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        assert_eq!(runtime.prompt_snapshot_messages.len(), 8);
        assert!(
            !runtime
                .prompt_snapshot_messages
                .iter()
                .any(|m| is_context_compaction_message(m, m.role.trim())),
            "最后一条 assistant 仅 23 小时前且 token 未超时不应触发压缩"
        );
    }

    #[test]
    fn remote_im_reply_delegate_register_evicts_old_messages_beyond_26kib_before_cursor() {
        let state = remote_im_test_state();
        // 18 条消息，每条约 3 KiB（游标 m-16 之前共 16 条 ≈ 48 KiB > 26 KiB 保留窗口），
        // 压缩后必须真正删掉最旧的游标前消息，新块呈「摘要 + 保留窗口 + 游标及之后原样」。
        let (contact, messages) = seed_remote_im_compaction_test_fixture(
            &state,
            "contact-evict-26kib",
            "conv-evict-26kib",
            true,
            1_000,
            18,
            250,
        );
        remote_im_reset_contact_cursor(&state, &contact, &messages[16].id).expect("set cursor");

        let trigger = messages.last().expect("trigger").clone();
        let delegate_id = remote_im_reply_delegate_register(
            &state,
            &contact.id,
            "conv-evict-26kib",
            &trigger,
            &ChatSessionInfo {
                agent_id: contact.bound_agent_id.clone().unwrap_or_else(|| "agent-a".to_string()),
            },
            false,
            None,
        )
        .expect("register delegate");

        let runtimes = lock_remote_im_reply_delegate_runtimes(&state).expect("lock runtimes");
        let runtime = runtimes.get(&delegate_id).expect("runtime exists");
        let snap = &runtime.prompt_snapshot_messages;
        assert!(
            snap.first()
                .map(|m| is_context_compaction_message(m, m.role.trim()))
                .unwrap_or(false),
            "首条应为新摘要"
        );
        assert!(
            snap.len() < messages.len(),
            "超出 26KiB 的旧消息必须被真正删掉（压缩前 {} 条，压缩后 {} 条）",
            messages.len(),
            snap.len()
        );
        assert!(
            !snap.iter().any(|m| m.id == messages[0].id),
            "最旧消息 m-00 必须已从新块消失"
        );
        let tail_ids: Vec<&str> = snap
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.id.as_str())
            .collect();
        let expected_tail_ids: Vec<&str> = messages[16..].iter().map(|m| m.id.as_str()).collect();
        assert_eq!(tail_ids, expected_tail_ids, "游标 m-16 及之后 m-17 必须原样保留");
    }
