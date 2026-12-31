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
            ..Default::default()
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
        assert!(guidance.contains("就助理刚才的回答"));
        assert!(guidance.contains("无论首次还是后续"));
        assert!(guidance.contains("实质相近的问题"));
        assert!(!guidance.contains("有人首次点评、质疑、纠正、评价或反馈"));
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
            config_path: root.join("app_config.json"),
            data_path: root.join("config_mark"),
            llm_workspace_path: root.join("llm-workspace"),
            ..AppState::default()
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
            behavior_settings,
            ..Default::default()
        }
    }

    fn qq_test_turn(kind: &str) -> (AppState, RemoteImActivationSource, RemoteImChannelConfig) {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("qq-record", "qq-turn");
        contact.platform = RemoteImPlatform::QqOfficial;
        contact.remote_contact_type = kind.to_string();
        contact.allow_send = false;
        let mut channel = remote_im_test_channel("channel-a", Default::default());
        channel.platform = RemoteImPlatform::QqOfficial;
        channel.credentials = serde_json::json!({"mockSend": true});
        channel.qq_scenes.group.tool_access = QqToolAccess::Manage;
        let contacts = match kind {
            "private" => &mut channel.qq_scenes.private.contacts,
            "group" => &mut channel.qq_scenes.group.contacts,
            "guild" => &mut channel.qq_scenes.guild.contacts,
            _ => panic!("未知测试场景"),
        };
        contacts.insert(
            contact.id.clone(),
            QqContactOverride {
                enabled: Some(true),
                tool_access: Some(QqToolAccess::Manage),
                allow_send_files: Some(true),
                board_ids: vec!["board-a".into(), "board-b".into()],
                ..Default::default()
            },
        );
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![channel.clone()],
                ..Default::default()
            },
        )
        .expect("写入合成 QQ 配置");
        state_service_upsert_remote_im_contact(&state, &contact).expect("写入测试绑定");
        let sender = RemoteImMessageSource {
            channel_id: channel.id.clone(),
            platform: channel.platform.clone(),
            im_name: "QQ".into(),
            remote_contact_type: kind.to_string(),
            remote_contact_id: contact.remote_contact_id,
            remote_contact_name: contact.remote_contact_name,
            sender_id: "member".into(),
            sender_name: "测试成员".into(),
            sender_avatar_url: None,
            platform_message_id: Some("trigger".into()),
        };
        let mut message = remote_im_test_group_user_message("member");
        message.provider_meta = Some(serde_json::json!({
            "guildId": "remote-a", "channelId": "board-a", "messageId": "trigger"
        }));
        let mut messages = vec![message];
        if kind == "group" {
            let mut old = remote_im_test_group_user_message("other");
            old.provider_meta = Some(serde_json::json!({"messageId":"history"}));
            messages.insert(0, old);
        }
        let event = ChatPendingEvent {
            id: "event".into(),
            conversation_id: "qq-turn".into(),
            created_at: now_iso(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::RemoteIm,
            queue_mode: ChatQueueMode::Guided,
            held: false,
            messages,
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: "agent".into(),
            },
            runtime_context: None,
            sender_info: Some(sender),
        };
        let sources = collect_remote_im_sources_matching(&[event], &[true], |event| {
            !remote_im_event_requires_reply_delegate(event)
                || remote_im_event_is_guided_direct_dispatch(event)
        });
        let source = resolve_bound_remote_im_activation_source(&sources).expect("本轮唯一来源");
        (state, source, channel)
    }

    #[test]
    fn qq_private_and_secretary_group_need_real_current_activation() {
        for kind in ["private", "group"] {
            let (state, source, _) = qq_test_turn(kind);
            let resolve =
                || resolve_remote_im_auto_send_source(&state, "qq-turn", true).expect("解析外发");
            let tools = || remote_im_bound_contact_context_from_runtime(&state, "agent::qq-turn");
            assert!(resolve().is_none());
            assert!(tools().is_err());
            assert_eq!(source.qq_message_id.as_deref(), Some("trigger"));
            set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![source.clone()])
                .expect("激活");
            assert_eq!(resolve(), Some(source.clone()));
            let target = tools().expect("有效绑定");
            assert!(remote_im_contact_file_tool_enabled(
                &target.channel,
                &target.contact
            ));
            assert_eq!(
                qq_enabled_tool(&target.channel, &target.contact),
                (kind == "group").then_some("qq_group")
            );
            if kind == "group" {
                let route = |path: &str| {
                    qq_authorized_path(
                        &target,
                        "qq_group",
                        &qq_test_args(serde_json::json!({"action":"api", "path":path})),
                    )
                };
                assert_eq!(
                    route("members/user").expect("本群"),
                    "/v2/groups/remote-a/members/user"
                );
                assert!(route("groups/another/members").is_err());
                assert!(route("messages").is_err());
            }
            let mut missing = source.clone();
            missing.qq_message_id = None;
            let mut rebound = source.clone();
            rebound.qq_conversation_id = Some("different-conversation".into());
            for invalid in [missing, rebound] {
                set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![invalid])
                    .expect("失效来源");
                assert!(resolve().is_none());
                assert!(tools().is_err());
            }
            set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![]).expect("结束轮次");
            assert!(resolve().is_none());
            assert!(tools().is_err());
        }
    }

    fn qq_test_args(value: Value) -> QqQueryArgs {
        serde_json::from_value(value).expect("QQ 工具参数")
    }

    #[tokio::test]
    async fn qq_remote_guild_mounts_only_readonly_builtin_and_rechecks_execution() {
        let (state, source, mut channel) = qq_test_turn("guild");
        let session = "agent::qq-turn";
        let agent = default_agent();
        let api = ApiConfig { enable_tools: true, ..Default::default() };
        let config = state_read_config_cached(&state).expect("读取合成配置");
        let activate = |sources| {
            set_conversation_remote_im_activation_sources(&state, "qq-turn", sources)
                .expect("更新测试轮次")
        };
        activate(vec![source.clone()]);
        let assembly = assemble_runtime_tools(&config, &api, &agent, Some(&state), session).await;
        let definitions = resolve_runtime_tool_definitions(&config, &api, &agent, Some(&state), session);
        assert_eq!(assembly.tool_definitions, definitions);
        assert_eq!(definitions.len(), 1);
        let definition = &definitions[0];
        assert_eq!(definition.name, "qq_channel");
        let props = &definition.parameters["properties"];
        assert_eq!(props["method"]["enum"], serde_json::json!(["GET"]));
        assert!(props.get("body").is_none());
        assert_eq!(props["action"]["enum"], serde_json::json!(["get_guild_info", "channel", "api"]));
        assert_eq!(assembly.tools.len(), 1);
        let tool = &assembly.tools[0];
        assert!(!tool.is_mcp_tool());
        assert_eq!(tool.name(), "qq_channel");
        let write = r#"{"action":"api","method":"POST","path":"guild/roles"}"#;
        let denied = tool.call_json(write.into()).await.expect_err("远端不能写");
        assert!(denied.contains("本机频道"));
        for name in ["read", "exec", "update_todo", "get_tool", "qq_group", "contact_send_files", "advise"] {
            assert!(runtime_builtin_tool_authorization_error(&state, name, session, &agent.id).is_some());
            assert!(call_runtime_tool_by_name(&assembly.tools, name, "{}").await.is_err());
        }
        // 即使曾在本机装配，授权包装也必须在本轮拦住与 qq_channel 同名的 MCP。
        struct SameNameMcp;
        impl RuntimeToolDyn for SameNameMcp {
            fn name(&self) -> String {
                "qq_channel".into()
            }
            fn is_mcp_tool(&self) -> bool {
                true
            }
            fn call_json(&self, _: String) -> RuntimeToolCallFuture<'_> {
                panic!("远端频道不能执行已缓存的 MCP")
            }
        }
        let stale = session_checked_tool(&state, session, &agent.id, std::sync::Arc::new(SameNameMcp));
        let denied = stale.call_json("{}".into()).await.expect("同名 MCP 拦截回执");
        assert!(denied.is_error && denied.output.contains(QQ_GUILD_TOOL_DENIED));
        let get_tool = BuiltinGetMcpTool {
            app_state: state.clone(),
            session_id: session.into(),
            available_builtins: Default::default(),
            unavailable_builtin_reasons: Default::default(),
        };
        let denied = get_tool.call_json(r#"{"tool_names":["qq_channel"]}"#.into()).await.expect("动态拿取回执");
        assert!(denied.is_error && denied.output.contains(QQ_GUILD_TOOL_DENIED));

        let mut next = source.clone();
        next.qq_board_id = Some("board-b".into());
        next.qq_message_id = Some("other".into());
        activate(vec![next.clone()]);
        let denied = tool.call_json(write.into()).await.expect_err("旧工具不能借下一轮执行");
        assert!(denied.contains("轮次已结束"));
        activate(vec![source.clone(), next]);
        assert!(discoverable_runtime_tools_for_session(&state, session).is_empty());
        activate(vec![source]);
        channel.qq_scenes.guild.contacts.get_mut("qq-record").expect("频道").enabled = Some(false);
        state_write_config_cached(&state, &AppConfig {
            remote_im_channels: vec![channel],
            ..Default::default()
        }).expect("撤销查询许可");
        // 仍传旧配置，实际授权必须读最新值。即使是已装配的执行器也要在发请求前拒绝。
        let denied = tool.call_json(r#"{"action":"channel"}"#.into()).await.expect("撤权回执");
        assert!(denied.is_error);
        let empty = assemble_runtime_tools(&config, &api, &agent, Some(&state), session).await;
        assert!(empty.tools.is_empty() && empty.tool_definitions.is_empty());
        assert!(resolve_runtime_tool_definitions(&config, &api, &agent, Some(&state), session).is_empty());
    }

    #[tokio::test]
    async fn qq_guild_local_manage_has_no_reply_and_remote_cannot_write_or_switch_boards() {
        let (state, source, mut channel) = qq_test_turn("guild");
        let session = "agent::qq-turn";
        let tools = || remote_im_bound_contact_context_from_runtime(&state, session);
        let resolve = || resolve_remote_im_auto_send_source(&state, "qq-turn", true).expect("解析外发");
        assert!(tools().is_err(), "空闲绑定不能授予本机权限");
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("测试轮次");
            let slot = conversation_slot_mut(&mut slots, "qq-turn");
            slot.round_owner = "local".into();
            slot.local_qq_guild_turn = true;
            slot.state = MainSessionState::AssistantStreaming;
        }
        let local = tools().expect("本机对话");
        let policy = runtime_tool_policy_from_session(Some(&state), session, true);
        assert!(!policy.remote_qq_guild);
        assert!(policy.local_conversation);
        assert_eq!(policy.qq_tool, Some("qq_channel"));
        assert!(policy.tool_unavailable_reason("get_tool").is_none());
        assert!(resolve().is_none());
        assert!(!remote_im_contact_file_tool_enabled(
            &local.channel,
            &local.contact
        ));
        let route = |target: &RemoteImToolTarget, value| {
            qq_authorized_path(target, "qq_channel", &qq_test_args(value))
        };
        let write = serde_json::json!({"action":"api","method":"POST","path":"guild/roles","body":{"name":"测试"}});
        assert_eq!(
            route(&local, write.clone()).expect("本机管理"),
            "/guilds/remote-a/roles"
        );
        let boards = qq_official_parse_guild_boards(&serde_json::json!([{"id":"42","type":10007}])).expect("列表");
        assert!(qq_require_guild_board(&boards, "42").is_ok());
        assert!(qq_require_guild_board(&boards, "other").is_err());
        for (method, path) in [("GET", "threads"), ("GET", "threads/t1"), ("PUT", "threads"),
            ("POST", "threads/t1/comment"), ("DELETE", "threads/t1"), ("POST", "messages")] {
            let args = serde_json::json!({"action":"api","boardId":"42","method":method,"path":format!("channel/{path}")});
            assert_eq!(route(&local, args).expect("本机指定板块"), format!("/channels/42/{path}"));
        }
        assert_eq!(route(&local, serde_json::json!({"action":"channel","boardId":"42"})).expect("板块"), "/channels/42");
        let server = httpmock::MockServer::start_async().await;
        let list = server.mock_async(|when, then| {
            when.method(httpmock::Method::GET).path("/guilds/remote-a/channels");
            then.json_body(serde_json::json!([{"id":"42", "type":10007}]));
        }).await;
        let posts = server.mock_async(|when, then| {
            when.method(httpmock::Method::GET).path("/channels/42/threads").header("authorization", "QQBot test");
            then.json_body(serde_json::json!({"threads":[{"thread_info":{"title":"板块内帖子"}}]}));
        }).await;
        let foreign = server.mock_async(|when, then| {
            when.path("/channels/999/threads");
            then.status(200);
        }).await;
        let client = reqwest::Client::new();
        let base = server.base_url();
        let endpoint = QqBoundEndpoint { client: &client, base: &base, token: "test" };
        for board in ["42", "999"] {
            let args = qq_test_args(serde_json::json!({"action":"api", "path":"channel/threads", "boardId":board}));
            let path = qq_authorized_path(&local, "qq_channel", &args).expect("板块路径");
            let result = endpoint.execute(&local, "qq_channel", &args, &path, std::future::ready(tools())).await;
            if board == "42" {
                assert_eq!(result.expect("读取帖子")["threads"][0]["thread_info"]["title"], "板块内帖子");
            } else {
                assert!(result.expect_err("拒绝外部板块").contains("当前频道可见列表"));
            }
        }
        list.assert_calls_async(2).await;
        posts.assert_calls_async(1).await;
        foreign.assert_calls_async(0).await;
        let mut disabled = tools().expect("本机轮次");
        disabled.channel.qq_scenes.guild.contacts.get_mut("qq-record").expect("频道").enabled = Some(false);
        assert!(route(&disabled, write.clone()).is_err());
        assert!(route(&disabled, serde_json::json!({"action":"get_guild_info"})).is_err());
        assert!(builtin_tool_requires_execution_reauthorization(
            "qq_channel"
        ));
        assert!(builtin_tool_requires_execution_reauthorization("qq_group"));
        let local_turn = RemoteImToolTurn::current(&state, "qq-turn").expect("读取本机轮次");
        let credential_error = qq_bound_query(&state, session, &local_turn, "qq_channel", qq_test_args(write.clone()))
            .await
            .expect_err("已授权的本机管理应直接进入凭据校验，合成渠道没有凭据");
        assert!(credential_error.contains("appId/appSecret"), "{credential_error}");
        for req in [
            serde_json::json!({"action":"channel"}),
            serde_json::json!({"action":"api","path":"channel"}),
            serde_json::json!({"action":"api","method":"POST","path":"guild/announces"}),
            serde_json::json!({"action":"api","method":"POST","path":"channel/messages"}),
            serde_json::json!({"action":"api","method":"POST","path":"guild/roles","body":{"channel":{"id":"board-b"}}}),
        ] {
            assert!(route(&local, req).is_err());
        }
        set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![source.clone()])
            .expect("远程激活");
        let remote = tools().expect("远程查询");
        assert!(local.check_same_qq_turn(&remote).is_err());
        assert!(route(&remote, write).is_err());
        for req in [
            serde_json::json!({"action":"channel"}),
            serde_json::json!({"action":"api","path":"channel"}),
        ] {
            assert_eq!(route(&remote, req).expect("本轮板块"), "/channels/board-a");
        }
        for req in [
            serde_json::json!({"action":"get_guild_channel_list"}),
            serde_json::json!({"action":"api","path":"guild/channels"}),
            serde_json::json!({"action":"channel","query":{"channel_id":"board-b"}}),
            serde_json::json!({"action":"api","path":"channel/threads","boardId":"board-b"}),
            serde_json::json!({"action":"api","method":"POST","path":"channel/messages"}),
            serde_json::json!({"action":"api","method":"DELETE","path":"channel/threads/t1"}),
        ] {
            assert!(route(&remote, req).is_err());
        }
        let frozen = resolve().expect("冻结本轮来源");
        let mut other = source.clone();
        other.qq_board_id = Some("board-b".into());
        other.qq_message_id = Some("next".into());
        set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![source, other.clone()])
            .expect("冲突");
        assert!(resolve().is_none());
        assert!(tools().is_err());
        set_conversation_remote_im_activation_sources(&state, "qq-turn", vec![other]).expect("下一轮");
        assert_eq!(
            resolve().expect("板块 B").qq_board_id.as_deref(),
            Some("board-b")
        );
        let reply = remote_im_auto_send_assistant_reply_to_source(&state, &frozen, "hello", None)
            .await
            .expect("使用 mock SDK")
            .expect("板块 A");
        assert!(reply.1.iter().any(|event| event["content"]
            .as_str()
            .is_some_and(|text| text.contains("mock:channel-a:board-a:5"))));
        channel
            .qq_scenes
            .guild
            .contacts
            .get_mut("qq-record")
            .expect("覆盖")
            .board_ids
            .clear();
        state_write_config_cached(
            &state,
            &AppConfig {
                remote_im_channels: vec![channel],
                ..Default::default()
            },
        )
        .expect("撤销板块");
        assert!(tools().is_err());
        assert!(resolve().is_none());
        assert!(
            remote_im_auto_send_assistant_reply_to_source(&state, &frozen, "hello", None)
                .await
                .is_err()
        );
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
            id: agent_id.to_string(),
            name: agent_name.to_string(),
            created_at: now_iso(),
            updated_at: now_iso(),
            ..AgentProfile::default()
        }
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
        // 默认助理会由内置人格合并逻辑自动补齐，使用真正不存在的自定义人格。
        let missing_agent = "missing-custom-agent";
        contact.bound_agent_id = Some(missing_agent.to_owned());

        let err = remote_im_resolve_contact_assistant_context(&state, &contact)
            .expect_err("missing agent profile should fail");

        assert!(err.contains("路由人格不存在"));
        assert!(err.contains(missing_agent));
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

    /// 存量群：读取绑定不建秘书会话——秘书会话只由「群消息来时没有就创建」产生。
    ///
    /// 钉住的退化：读取路径顺手补建空壳，会让「读一次」凭空多出一个会话。
    #[test]
    fn remote_im_ensure_group_contact_conversation_should_not_create_secretary() {
        let state = remote_im_test_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");
        let expert = conversation_service_v2()
            .create_remote_im_contact_conversation(
                &state,
                "补建秘书测试群",
                DEFAULT_AGENT_ID,
                "remote_im_contact:channel-a:group:group-backfill-secretary",
            )
            .expect("create expert conversation");
        let expert_id = expert.id.clone();
        assert_eq!(
            remote_im_find_secretary_conversation(&state, &expert_id)
                .expect("find secretary before backfill"),
            None,
            "前置条件：存量群库里不应有秘书会话"
        );
        let seeded_id = expert
            .messages
            .last()
            .expect("expert conversation seeded message")
            .id
            .clone();
        let mut contact = remote_im_test_contact("contact-backfill-secretary", &expert_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-backfill-secretary".to_string();
        contact.remote_contact_name = "补建秘书测试群".to_string();
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                processed_cursor_message_id: Some(seeded_id.clone()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write cursor");

        let resolved = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("ensure contact conversation");
        assert_eq!(resolved, expert_id);
        assert_eq!(
            remote_im_find_secretary_conversation(&state, &expert_id)
                .expect("find secretary after ensure"),
            None,
            "读取绑定不得创建秘书会话"
        );

        let expert_after = state_read_conversation_cached(&state, &expert_id)
            .expect("read expert conversation after ensure");
        assert_eq!(expert_after.messages.len(), 1, "读取绑定不得搬走或复制专家会话消息");
        assert_eq!(expert_after.messages[0].id, seeded_id);
        let cursor = remote_im_contact_processed_cursor(&state, &contact.id)
            .expect("read cursor after ensure");
        assert_eq!(
            cursor.as_deref(),
            Some(seeded_id.as_str()),
            "读取绑定不得移动游标"
        );

        let again = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("ensure contact conversation again");
        assert_eq!(again, expert_id);
        assert_eq!(
            remote_im_find_secretary_conversation(&state, &expert_id)
                .expect("find secretary again"),
            None,
            "重复读取绑定同样不得创建秘书会话"
        );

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
            id: "agent-sales".to_string(),
            name: "售前助理".to_string(),
            created_at: now_iso(),
            updated_at: now_iso(),
            ..AgentProfile::default()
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
            ..Default::default()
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

    fn qq_scene_fixture(kind: &str) -> (RemoteImChannelConfig, RemoteImContact) {
        let mut channel = remote_im_test_channel("channel-a", Default::default());
        channel.platform = RemoteImPlatform::QqOfficial;
        let mut contact = remote_im_test_contact(kind, "");
        contact.bound_conversation_id = None;
        contact.platform = channel.platform.clone();
        contact.remote_contact_type = kind.to_owned();
        contact.remote_contact_id = format!("remote-{kind}");
        contact.allow_send = false;
        contact.allow_receive = false;
        (channel, contact)
    }

    fn qq_scene_input(contact: &RemoteImContact, meta: Value) -> RemoteImEnqueueInput {
        let mut input = remote_im_test_group_enqueue_input(
            &contact.remote_contact_id, "合成会话", &Uuid::new_v4().to_string(), "同一句话",
        );
        input.remote_contact_type = contact.remote_contact_type.clone();
        input.platform = contact.platform.clone();
        input.payload.provider_meta = Some(meta);
        input
    }

    #[test]
    fn qq_scene_settings_inherit_only_within_their_scene_and_limit_grants() {
        let (mut bot, mut private) = qq_scene_fixture("private");
        let (_, group) = qq_scene_fixture("group");
        let (_, guild) = qq_scene_fixture("guild");
        private.bound_agent_id = Some("auto-assigned".into());
        bot.qq_scenes.private.agent_id = "private-agent".into();
        bot.qq_scenes.group.agent_id = "group-agent".into();
        bot.qq_scenes.guild.contacts.entry(guild.id.clone()).or_default().agent_id = Some("guild-agent".into());
        bot.qq_scenes.group.response_guidance = "群规".into();
        bot.qq_scenes.guild.contacts.entry(guild.id.clone()).or_default().response_guidance = Some("频道职责".into());
        assert_eq!(qq_contact_agent(&bot, &private), "private-agent");
        assert_eq!(qq_contact_agent(&bot, &group), "group-agent");
        assert_eq!(qq_contact_agent(&bot, &guild), "guild-agent");
        assert_eq!(qq_scene_guidance(&bot, &group), "群规");
        assert_eq!(qq_scene_guidance(&bot, &guild), "频道职责");
        assert!(!qq_contact_enabled(&bot, &private));
        let enabled = QqContactOverride { enabled: Some(true), ..Default::default() };
        bot.qq_scenes.private.contacts.insert(private.id.clone(), QqContactOverride {
            response_guidance: Some("私信偏好".into()), allow_send_files: Some(true), ..enabled.clone()
        });
        bot.qq_scenes.guild.contacts.insert(guild.id.clone(), enabled.clone());
        bot.qq_scenes.group.contacts.insert(group.id.clone(), enabled);
        assert_eq!(qq_scene_guidance(&bot, &private), "私信偏好");
        assert_eq!(qq_contact_tool_access(&bot, &private), QqToolAccess::Off);
        assert!(qq_contact_files_allowed(&bot, &private));
        bot.qq_scenes.private.allow_send_files = false;
        assert!(!qq_contact_files_allowed(&bot, &private));
        assert!(!qq_contact_files_allowed(&bot, &group));
        bot.qq_scenes.private.enabled = false;
        assert!(!qq_contact_enabled(&bot, &private));
        assert!(qq_contact_enabled(&bot, &group));
        assert_eq!(qq_contact_tool_access(&bot, &guild), QqToolAccess::Read);
        bot.qq_scenes.guild.contacts.entry(guild.id.clone()).or_default().tool_access = Some(QqToolAccess::Manage);
        assert_eq!(qq_contact_tool_access(&bot, &guild), QqToolAccess::Read);
        assert!(!qq_board_allowed(&bot, &guild, "board-a"));
        bot.qq_scenes.guild.contacts.entry(guild.id.clone()).or_default().tool_access = Some(QqToolAccess::Read);
        assert_eq!(qq_contact_tool_access(&bot, &guild), QqToolAccess::Read);
        bot.qq_scenes.guild.contacts.entry(guild.id.clone()).or_default().enabled = Some(false);
        assert_eq!(qq_contact_tool_access(&bot, &guild), QqToolAccess::Off);
        assert!(qq_contact_enabled(&bot, &group));
    }

    #[tokio::test]
    async fn qq_scene_mention_requires_an_actual_at_even_while_present() {
        let state = remote_im_test_state();
        let (mut bot, group) = qq_scene_fixture("group");
        bot.qq_scenes.group.contacts.insert(group.id.clone(), QqContactOverride {
            enabled: Some(true), ..Default::default()
        });
        let config = AppConfig { remote_im_channels: vec![bot], ..Default::default() };
        write_config(&state.config_path, &config).expect("save robot");
        state_service_upsert_remote_im_contact(&state, &group).expect("save group");
        let key = remote_im_group_reply_state_key(&state, &group.id);
        let mut mention_id = None;
        for mentioned in [false, true, false] {
            let input = qq_scene_input(&group, serde_json::json!({"qqGroupAt": mentioned}));
            if mentioned { mention_id = input.platform_message_id.clone(); }
            let result = remote_im_enqueue_message_internal(input, &state).await.expect("group ingress");
            assert_eq!(result.activate_assistant, mentioned, "群聊只接受真实 @");
            let store = lock_remote_im_inspection_schedule_store();
            let scheduled = store.next_inspection.get(&key);
            if let Some(id) = mention_id.as_deref() {
                let current = scheduled.expect("@ must schedule inspection");
                assert_eq!(current.kind, RemoteImGroupReplyTimerKind::Mention);
                let sender = current.event.sender_info.as_ref().expect("current gateway sender");
                assert_eq!(sender.platform_message_id.as_deref(), Some(id));
            } else {
                assert!(scheduled.is_none());
            }
        }
        clear_remote_im_debounces_for_contact(&state, &group.id).expect("clear test timer");
    }

    #[tokio::test]
    async fn qq_guild_gateway_events_share_one_chat_but_reply_to_each_original_board() {
        let state = remote_im_test_state();
        let (mut bot, mut guild) = qq_scene_fixture("guild");
        guild.remote_contact_id = "123".into();
        bot.qq_scenes.guild.contacts.insert(
            guild.id.clone(),
            QqContactOverride {
                reply_mode: Some(QqReplyMode::Direct),
                enabled: Some(true),
                board_ids: vec!["11".into(), "22".into()],
                ..Default::default()
            },
        );
        let config = AppConfig {
            remote_im_channels: vec![bot.clone()],
            ..Default::default()
        };
        state_write_config_cached(&state, &config).expect("保存合成机器人");
        state_service_upsert_remote_im_contact(&state, &guild).expect("登记频道");
        let (_, id, bound) = remote_im_resolve_contact_session_target_atomic(
            &state, &guild.id, guild.clone(),
        )
        .expect("绑定频道会话");
        // 主会话忙时也必须立即交给独立客服，测试只截获启动参数。
        let mut jobs = Vec::new();
        set_conversation_runtime_state(&state, &id, MainSessionState::AssistantStreaming)
            .expect("模拟已有轮次");
        let cases = [("11", "msg-a", "甲"), ("11", "msg-c", "丙"), ("22", "msg-b", "乙")];
        for (board, msg, text) in cases {
            let raw = serde_json::json!({
                "id":msg, "guild_id":"123", "channel_id":board, "content":text,
                "author":{"id":"789", "username":"成员"}
            });
            let scene = QqOfficialInboundScene::Channel;
            let sender = qq_official_parse_inbound_identity(&raw, scene).expect("解析频道事件");
            let input = qq_official_build_enqueue_input(
                &bot, &sender, &raw, vec![ChatIngressPart::Text { text: text.into() }], scene, false,
            );
            let accepted = remote_im_enqueue_with_guild_delegate(input, &state, |_, event, source, task| {
                jobs.push((event, source, task));
            }).await.expect("投递");
            assert!(!accepted.activate_assistant);
            assert_eq!(accepted.conversation_id, id);
        }
        assert_eq!(jobs.len(), cases.len());
        assert_eq!(jobs.iter().map(|job| &job.2).collect::<std::collections::HashSet<_>>().len(), cases.len());
        for ((board, msg, text), (event, source, _)) in cases.into_iter().zip(jobs) {
            let batch = [event];
            let prompt = qq_guild_round_prompt(&id, &batch, std::slice::from_ref(&source))
                .expect("组装频道输入").expect("频道模型输入");
            assert_eq!(prompt.latest_user_text, format!("成员：{text}"));
            assert_eq!(source.qq_message_id.as_deref(), Some(msg));
            let mut attempts = 0;
            qq_store_claimed_guild_history(&state, &batch[0], &source, || {
                attempts += 1;
                std::future::ready(Err("合成历史写入失败".to_owned()))
            }).await.expect("历史故障不能吞掉仍获授权的回复");
            assert_eq!(attempts, 2);
            assert!(qq_claim_reply_event(&state, &batch[0]).expect("查询重复事件").is_none());
            let mut invalid = source.clone();
            invalid.qq_board_id = Some("999".into());
            assert!(qq_store_claimed_guild_history(&state, &batch[0], &invalid, || {
                std::future::ready(Err("合成历史写入失败".to_owned()))
            }).await.is_err());
            let delivery = qq_reply_delivery(&bound, &source).expect("解析回源板块");
            assert_eq!(delivery.remote_contact_type, "channel");
            assert_eq!(delivery.remote_contact_id, board);
        }
        assert!(!conversation_has_pending_queue_events(&state, &id).expect("查询队列"));
    }

    #[tokio::test]
    async fn qq_scene_closed_or_mismatched_board_cannot_enter_the_guild_conversation() {
        let state = remote_im_test_state();
        let (mut bot, guild) = qq_scene_fixture("guild");
        bot.qq_scenes.guild.contacts.insert(guild.id.clone(), QqContactOverride {
            enabled: Some(true), board_ids: vec!["a".into()], ..Default::default()
        });
        let valid = qq_scene_input(&guild, serde_json::json!({"guildId":"remote-guild", "channelId":"a"}));
        assert!(qq_accept_inbound(&bot, &guild, &valid));
        let config = AppConfig { remote_im_channels: vec![bot], ..Default::default() };
        write_config(&state.config_path, &config).expect("save robot");
        state_service_upsert_remote_im_contact(&state, &guild).expect("save guild");
        for meta in [serde_json::json!({"guildId":"other", "channelId":"a"}),
                     serde_json::json!({"guildId":"remote-guild", "channelId":"b"}),
                     serde_json::json!({"guildId":"remote-guild"})] {
            let input = qq_scene_input(&guild, meta);
            let result = remote_im_enqueue_message_internal(input, &state).await.expect("guild ingress");
            assert!(!result.activate_assistant && result.event_id.is_empty());
            assert!(remote_im_get_contact_by_id(&state, &guild.id).expect("contact").bound_conversation_id.is_none());
        }
    }

    #[test]
    fn qq_scene_cross_kind_and_cross_bot_settings_reject_the_entire_change() {
        let state = remote_im_test_state();
        let (bot, private) = qq_scene_fixture("private");
        let (_, group) = qq_scene_fixture("group");
        let mut other = private.clone();
        other.id = "other".into();
        other.channel_id = "channel-b".into();
        for contact in [&private, &group, &other] {
            state_service_upsert_remote_im_contact(&state, contact).expect("save contact");
        }
        let base = AppConfig { remote_im_channels: vec![bot], ..Default::default() };
        let mut next = base.clone();
        let grant = QqContactOverride { enabled: Some(true), ..Default::default() };
        next.remote_im_channels[0].qq_scenes.private.contacts.insert(private.id.clone(), grant.clone());
        assert!(qq_validate_scene_changes(&state, &base, &next).expect("valid grant"));
        for foreign in [&group, &other] {
            let mut invalid = next.clone();
            invalid.remote_im_channels[0].qq_scenes.private.contacts.insert(foreign.id.clone(), grant.clone());
            assert!(qq_validate_scene_changes(&state, &base, &invalid).is_err());
            let input = serde_json::from_value(serde_json::json!({
                "contactIds": [private.id, foreign.id], "allowCommunication": true
            })).expect("batch input");
            assert!(remote_im_batch_patch_contact_settings_inner(&state, input).is_err());
            assert!(!remote_im_get_contact_by_id(&state, &private.id).expect("contact").allow_receive);
        }
        let input = RemoteImContactAllowSendUpdateInput { contact_id: private.id.clone(), allow_send: true };
        assert!(remote_im_update_contact_allow_send_inner(&state, input).is_err());
        assert!(!remote_im_get_contact_by_id(&state, &private.id).expect("unchanged").allow_send);
    }

    fn remote_im_test_group_enqueue_input(
        remote_contact_id: &str,
        remote_contact_name: &str,
        platform_message_id: &str,
        text: &str,
    ) -> RemoteImEnqueueInput {
        RemoteImEnqueueInput {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "group".to_string(),
            remote_contact_id: remote_contact_id.to_string(),
            remote_contact_name: Some(remote_contact_name.to_string()),
            sender_id: "member-a".to_string(),
            sender_name: "群友".to_string(),
            sender_avatar_url: None,
            platform_message_id: Some(platform_message_id.to_string()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            session: SessionSelector {
                api_config_id: None,
                agent_id: String::new(),
                conversation_id: None,
            },
            payload: ChatInputPayload {
                text: Some(text.to_string()),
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
        }
    }

    fn remote_im_test_count_delegate_records(state: &AppState, kind: &str) -> i64 {
        let path = delegate_store_db_path(&state.data_path);
        if !path.exists() {
            return 0;
        }
        let conn = rusqlite::Connection::open(&path).expect("open delegate db");
        conn.query_row(
            "SELECT COUNT(*) FROM delegate_record WHERE kind = ?1",
            [kind],
            |row| row.get::<_, i64>(0),
        )
        .expect("count delegate records")
    }

    /// 切片 1：群聊闲聊只进秘书子会话的流水，不许惊动专家会话。
    ///
    /// 钉住的退化：入站落盘目标退回专家会话、或巡检对未点名消息也发起调度。
    #[tokio::test]
    async fn remote_im_group_chitchat_should_only_land_in_secretary_conversation() {
        let state = remote_im_test_state();
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel(
                "channel-a",
                RemoteImChannelBehaviorSettings::default(),
            )],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");

        let mut contact = remote_im_test_contact("contact-secretary-chat", "");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-secretary-chat".to_string();
        contact.remote_contact_name = "秘书流水测试群".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["fairy".to_string()];
        contact.bound_conversation_id = None;
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let result = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-secretary-chat",
                "秘书流水测试群",
                &format!("chitchat-{}", Uuid::new_v4()),
                "今天天气不错，大家随便聊",
            ),
            &state,
        )
        .await
        .expect("enqueue group chitchat");

        assert!(!result.activate_assistant, "未点名闲聊不应触发入场");
        let notice = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read dashboard snapshot")
            .notice
            .expect("未触发必须在面板留下提示");
        assert_eq!(notice.level, "info");
        assert!(
            notice.text.contains("已入库、未触发"),
            "面板提示应说明已入库未触发，实际={}",
            notice.text
        );
        assert!(
            !result.conversation_id.is_empty(),
            "群聊入站必须落到会话里，结果={result:?}"
        );
        let expert_conversation_id = result.conversation_id.clone();

        let secretary_conversation_id =
            remote_im_find_secretary_conversation(&state, &expert_conversation_id)
                .expect("find secretary")
                .expect("群聊入站应挂出秘书子会话");
        let secretary_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_conversation_id, 10)
            .expect("read secretary messages");
        assert_eq!(
            secretary_messages.len(),
            1,
            "秘书流水应恰好有这一条消息，实际={secretary_messages:?}"
        );
        let landed = &secretary_messages[0];
        assert_eq!(message_origin_string(landed, "kind"), Some("remote_im"));
        assert_eq!(message_origin_string(landed, "contact_type"), Some("group"));
        assert!(
            render_message_content_for_model(landed).contains("今天天气不错"),
            "秘书流水里应是原始入站正文"
        );

        let expert_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &expert_conversation_id, 10)
            .expect("read expert messages");
        assert!(
            expert_messages
                .iter()
                .all(|message| remote_im_origin_from_message(message).is_none()),
            "闲聊不许直接落专家会话，实际={expert_messages:?}"
        );
        let expert_queue_len = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_conversation_id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(expert_queue_len, 0, "专家会话待办队列必须为空");
        assert_eq!(
            get_conversation_runtime_state(&state, &expert_conversation_id)
                .expect("read expert runtime state"),
            MainSessionState::Idle,
            "专家会话必须保持闲置（本轮没有模型调度）"
        );
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        assert!(
            !lock_remote_im_inspection_schedule_store()
                .next_inspection
                .contains_key(&key),
            "未点名闲聊不应排巡检、更不应触发模型调度"
        );
        assert_eq!(
            remote_im_test_count_delegate_records(&state, "remote_im_reply"),
            0
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    fn qq_group_inspection_fixture(mode: Option<QqReplyMode>) -> (AppState, RemoteImContact) {
        let state = remote_im_test_state();
        let (mut bot, contact) = qq_scene_fixture("group");
        bot.qq_scenes.group.agent_id = DEFAULT_AGENT_ID.into();
        bot.qq_scenes.group.behavior.group_reply_pacing.assistant_debounce_seconds = 300;
        bot.qq_scenes.group.contacts.insert(contact.id.clone(), QqContactOverride {
            enabled: Some(true),
            reply_mode: mode,
            ..Default::default()
        });
        state_write_config_cached(&state, &AppConfig {
            remote_im_channels: vec![bot],
            ..Default::default()
        }).expect("合成 QQ 群设置");
        state_write_agents_cached(&state, &[
            remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona(),
        ]).expect("合成群负责人");
        state_service_upsert_remote_im_contact(&state, &contact).expect("合成群联系人");
        (state, contact)
    }

    fn qq_group_inspection_action(state: &AppState, contact: &RemoteImContact) -> RemoteImGroupReplyTimerAction {
        let key = remote_im_group_reply_state_key(state, &contact.id);
        let store = lock_remote_im_inspection_schedule_store();
        let scheduled = store.next_inspection.get(&key).expect("真实点名已排期");
        assert_eq!(scheduled.kind, RemoteImGroupReplyTimerKind::Mention);
        RemoteImGroupReplyTimerAction {
            state_key: key,
            contact_id: contact.id.clone(),
            kind: scheduled.kind,
            due_at: scheduled.due_at,
            delay: std::time::Duration::ZERO,
        }
    }

    #[tokio::test]
    async fn qq_group_inspection_delegates_one_batch_with_real_history_ids_without_guided_ingress() {
        let (state, group) = qq_group_inspection_fixture(None);
        let mut inputs = Vec::new();
        for mentioned in [false, true, true, false] {
            let input = qq_scene_input(&group, serde_json::json!({"qqGroupAt": mentioned}));
            inputs.push(input.platform_message_id.clone().expect("平台号"));
            let result = remote_im_enqueue_message_internal(input, &state).await.expect("群入站");
            assert_eq!(result.activate_assistant, mentioned);
            if inputs.len() == 1 {
                let key = remote_im_group_reply_state_key(&state, &group.id);
                assert!(!lock_remote_im_inspection_schedule_store().next_inspection.contains_key(&key));
            }
        }
        let action = qq_group_inspection_action(&state, &group);
        let contact = state_service_get_remote_im_contact(&state, &group.id).expect("查绑定").expect("群");
        let expert = contact.bound_conversation_id.as_deref().expect("专家会话");
        let history = remote_im_secretary_storage_conversation_id(&state, expert, &contact).expect("秘书仓");
        let records = conversation_service_v2().get_conversation_recent_messages(&state, &history, 10)
            .expect("已落库群流水");
        let last = records.last().expect("最后一条跟话");
        set_conversation_runtime_state(&state, expert, MainSessionState::AssistantStreaming).expect("专家忙");
        // 替代真正的模型执行。只写本测试临时目录，保留每一次调用和未去重的本地 ID。
        remote_im_group_reply_inspect(&state, action.clone(), |app, event| {
            let (source, _) = qq_claim_reply_event(app, &event)?.ok_or("重复认领")?;
            let (_, trigger) = qq_reply_trigger(&event, &source)?;
            let captured = serde_json::json!({
                "trigger": trigger.id,
                "ids": event.messages.iter().map(|m| &m.id).collect::<Vec<_>>(),
                "platform": source.qq_message_id,
            });
            std::fs::write(app.data_path.with_extension("batch"), captured.to_string())
                .map_err(|err| err.to_string())
        }).await;
        let captured: Value = serde_json::from_slice(&std::fs::read(state.data_path.with_extension("batch"))
            .expect("收到一次群委托")).expect("读取批次");
        assert_eq!(captured["platform"], inputs[2]);
        assert_eq!(captured["trigger"], records[records.len() - 2].id);
        assert_eq!(captured["ids"], serde_json::json!(records[records.len() - 3..].iter().map(|m| &m.id).collect::<Vec<_>>()));
        assert_eq!(remote_im_contact_processed_cursor(&state, &group.id).expect("游标").as_deref(), Some(last.id.as_str()));
        assert!(!lock_remote_im_inspection_schedule_store().next_inspection.contains_key(&action.state_key));
        assert!(!read_conversation_runtime_snapshot(&state, expert).expect("专家状态").has_pending_queue);
        assert!(get_conversation_remote_im_activation_sources(&state, expert).expect("专家来源").is_empty());
        let runtime = lock_remote_im_contact_runtime_states(&state).expect("群状态");
        assert_eq!(runtime[&group.id].work_state, RemoteImWorkState::Idle);
        assert_eq!(runtime[&group.id].presence_state, RemoteImPresenceState::Present);
        assert!(runtime[&group.id].last_success_reply_at.is_none());
        // 尾部跟话未触发，但不应覆盖这批点名的应答来源。
        assert_eq!(runtime[&group.id].notice.as_ref().map(|n| n.level), Some(RemoteImContactNoticeLevel::Info));
    }

    #[tokio::test]
    async fn qq_group_first_mention_can_guide_and_only_confirmed_text_enters_history() {
        let (state, group) = qq_group_inspection_fixture(Some(QqReplyMode::Direct));
        let input = qq_scene_input(&group, serde_json::json!({"qqGroupAt": true}));
        let expert = remote_im_enqueue_message_internal(input, &state).await.expect("首条点名").conversation_id;
        let contact = state_service_get_remote_im_contact(&state, &group.id).expect("查绑定").expect("群");
        let history = remote_im_secretary_storage_conversation_id(&state, &expert, &contact).expect("秘书仓");
        let recent = || conversation_service_v2().get_conversation_recent_messages(&state, &history, 10).expect("秘书流水");
        let before = recent();
        set_conversation_runtime_state(&state, &expert, MainSessionState::AssistantStreaming).expect("专家忙");
        let action = qq_group_inspection_action(&state, &group);
        remote_im_group_reply_inspect(&state, action, |_, _| Err("不应委托".into())).await;
        let event = {
            let slots = state.conversation_runtime_slots.lock().expect("专家槽");
            let queue = &slots[&expert].pending_queue;
            assert_eq!(queue.len(), 1);
            queue[0].clone()
        };
        assert!(remote_im_event_is_guided_direct_dispatch(&event));
        assert_eq!(event.messages.len(), 1);
        assert_eq!(event.messages[0].id, before.last().expect("本地原文").id);
        let sources = collect_remote_im_sources_matching(&[event], &[true], |_| true);
        let source = resolve_bound_remote_im_activation_source(&sources).expect("唯一群来源");
        remote_im_writeback_group_intermediate_to_secretary(&state, &source, "未确认正文").await;
        remote_im_writeback_group_files_to_secretary(&state, &contact, &["local.txt".into()]).await;
        assert_eq!(recent().len(), before.len());
        qq_append_sent_history(&state, &source, "实际已发").await.expect("发送确认");
        let after = recent();
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(message_text_parts(after.last().expect("回执")), Some("实际已发".to_owned()));
    }

    #[tokio::test]
    async fn qq_group_missing_first_anchor_stops_without_requeue_or_cursor_advance() {
        let (state, group) = qq_group_inspection_fixture(None);
        let input = qq_scene_input(&group, serde_json::json!({"qqGroupAt": true}));
        let expert = remote_im_enqueue_message_internal(input, &state).await.expect("群入站").conversation_id;
        let action = qq_group_inspection_action(&state, &group);
        lock_remote_im_inspection_schedule_store().next_inspection.get_mut(&action.state_key)
            .expect("首轮排期").anchor_message_id = "missing-anchor".into();
        remote_im_group_reply_inspect(&state, action.clone(), |_, _| panic!("失效原文不能发起委托")).await;
        assert!(!lock_remote_im_inspection_schedule_store().next_inspection.contains_key(&action.state_key));
        assert!(remote_im_contact_processed_cursor(&state, &group.id).expect("读取游标").is_none());
        assert!(!read_conversation_runtime_snapshot(&state, &expert).expect("专家状态").has_pending_queue);
        let runtime = lock_remote_im_contact_runtime_states(&state).expect("群状态");
        assert_eq!(runtime[&group.id].work_state, RemoteImWorkState::Idle);
    }

    #[tokio::test]
    async fn qq_group_delegate_failure_closes_inspection_and_never_falls_back_to_expert() {
        let (state, group) = qq_group_inspection_fixture(None);
        let input = qq_scene_input(&group, serde_json::json!({"qqGroupAt": true}));
        let expert = remote_im_enqueue_message_internal(input, &state).await.expect("群入站").conversation_id;
        set_conversation_runtime_state(&state, &expert, MainSessionState::AssistantStreaming).expect("专家忙");
        let action = qq_group_inspection_action(&state, &group);
        remote_im_group_reply_inspect(&state, action.clone(), |_, _| Err("合成拒绝".into())).await;
        assert!(remote_im_contact_processed_cursor(&state, &group.id).expect("游标").is_some());
        assert!(!lock_remote_im_inspection_schedule_store().next_inspection.contains_key(&action.state_key));
        assert!(!read_conversation_runtime_snapshot(&state, &expert).expect("专家状态").has_pending_queue);
        let runtime = lock_remote_im_contact_runtime_states(&state).expect("群状态");
        assert_eq!(runtime[&group.id].work_state, RemoteImWorkState::Idle);
        assert!(runtime[&group.id].notice.as_ref().expect("启动失败需提示").text.contains("合成拒绝"));
    }

    /// 点名后由巡检把秘书流水里的待回应片段搬成专家会话的 1 条 Guided 事件，
    /// 不再创建 `remote_im_reply` 应答委托。
    ///
    /// 钉住的退化：群聊点名仍走 Normal、或仍然起应答委托。
    #[test]
    fn remote_im_group_mention_should_hand_pending_slice_to_expert_as_guided_event() {
        let state = remote_im_test_state();
        // 定时器参数取自渠道行为设置（不是联系人字段）：点到 300 秒，
        // 测试内不会有真定时器抢跑，唯一的巡检由下面手动触发。
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.assistant_debounce_seconds = 300;
        behavior.group_reply_pacing.secretary_inspection_seconds = 300;
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");

        let mut contact = remote_im_test_contact("contact-guided-handoff", "");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-guided-handoff".to_string();
        contact.remote_contact_name = "点名移交测试群".to_string();
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["fairy".to_string()];
        contact.bound_conversation_id = None;
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let runtime = test_runtime();
        let (first, second) = runtime.block_on(async {
            let first = remote_im_enqueue_message_internal(
                remote_im_test_group_enqueue_input(
                    "group-guided-handoff",
                    "点名移交测试群",
                    &format!("guided-mention-1-{}", Uuid::new_v4()),
                    "fairy 在吗",
                ),
                &state,
            )
            .await
            .expect("enqueue first mention");
            let second = remote_im_enqueue_message_internal(
                remote_im_test_group_enqueue_input(
                    "group-guided-handoff",
                    "点名移交测试群",
                    &format!("guided-mention-2-{}", Uuid::new_v4()),
                    "fairy 你看一下这条",
                ),
                &state,
            )
            .await
            .expect("enqueue second mention");
            (first, second)
        });
        assert!(first.activate_assistant, "点名必须入场");
        assert!(second.activate_assistant, "已在场时后续消息仍应交巡检");
        assert_eq!(first.conversation_id, second.conversation_id);
        let expert_conversation_id = first.conversation_id.clone();
        let secretary_conversation_id =
            remote_im_find_secretary_conversation(&state, &expert_conversation_id)
                .expect("find secretary")
                .expect("群聊点名也应只把流水落进秘书子会话");

        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let scheduled = lock_remote_im_inspection_schedule_store()
            .next_inspection
            .get(&key)
            .cloned()
            .expect("group inspection scheduled");
        assert_eq!(scheduled.kind, RemoteImGroupReplyTimerKind::Mention);
        assert_eq!(
            scheduled.event.conversation_id, expert_conversation_id,
            "巡检排期挂在专家会话上，片段从秘书子会话读"
        );

        // 专家会话故意置为「正在跑一轮」：引导消息进待办队列，测试不真的跑模型。
        set_conversation_runtime_state(
            &state,
            &expert_conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("set expert streaming");

        runtime.block_on(remote_im_group_reply_handle_timer(
            &state,
            RemoteImGroupReplyTimerAction {
                state_key: key.clone(),
                contact_id: contact.id.clone(),
                kind: scheduled.kind,
                due_at: scheduled.due_at,
                delay: std::time::Duration::ZERO,
            },
        ));

        let guided_events = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_conversation_id)
            .map(|slot| slot.pending_queue.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        assert_eq!(
            guided_events.len(),
            1,
            "专家会话队列应恰好收到 1 条引导事件，实际={guided_events:?}"
        );
        let event = &guided_events[0];
        assert_eq!(event.conversation_id, expert_conversation_id);
        assert_eq!(event.queue_mode, ChatQueueMode::Guided);
        assert!(matches!(&event.source, ChatEventSource::RemoteIm));
        assert!(event.activate_assistant);
        let sender = event.sender_info.as_ref().expect("guided event sender");
        assert_eq!(sender.remote_contact_type, "group");
        assert_eq!(sender.remote_contact_id, "group-guided-handoff");
        assert!(
            event
                .messages
                .iter()
                .any(|message| render_message_content_for_model(message).contains("你看一下这条")),
            "搬运的片段必须来自秘书子会话的新消息，实际={:?}",
            event.messages
        );

        // 旧委托入口保持没有被调用。
        assert_eq!(
            remote_im_test_count_delegate_records(&state, "remote_im_reply"),
            0,
            "点名后不许再生成 remote_im_reply 委托记录"
        );

        // 引导片段仍在队列，专家会话历史此刻不应有群聊流水。
        let expert_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &expert_conversation_id, 10)
            .expect("read expert messages");
        assert!(
            expert_messages
                .iter()
                .all(|message| remote_im_origin_from_message(message).is_none()),
            "专家会话历史只能等引导轮次跑起来后再落片段"
        );
        let secretary_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_conversation_id, 10)
            .expect("read secretary messages");
        assert_eq!(
            secretary_messages.len(),
            2,
            "两条群聊流水都应留在秘书子会话"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 切片 2b：群聊外发成功后，同一段正文要同步追加进秘书流水（assistant）。
    ///
    /// 钉住的退化：外发成功只更新群内状态、不回写秘书，导致秘书流水只有入站没有出站；
    /// 或秘书会话不存在时跳过不建；或回写顺带入队/触发调度，把只读流水仓变成第二个前台会话。
    #[tokio::test]
    async fn remote_im_group_outbound_should_writeback_sent_text_to_secretary() {
        let state = remote_im_test_state();
        let mut channel = remote_im_test_channel(
            "channel-a",
            RemoteImChannelBehaviorSettings::default(),
        );
        channel.credentials = serde_json::json!({ "mockSend": true });
        write_config(
            &state.config_path,
            &AppConfig {
                remote_im_channels: vec![channel],
                ..AppConfig::default()
            },
        )
        .expect("write config");

        let expert_conversation_id = "conversation-group-outbound";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact = remote_im_test_contact("contact-group-outbound", expert_conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-outbound".to_string();
        contact.remote_contact_name = "外发回写测试群".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        assert_eq!(
            remote_im_find_secretary_conversation(&state, expert_conversation_id)
                .expect("find secretary before outbound"),
            None,
            "前置条件：外发前不得预置秘书会话"
        );

        let channel = remote_im_channel_by_id(
            &state_read_config_cached(&state).expect("read config"),
            "channel-a",
        )
        .cloned()
        .expect("channel exists");
        let sent_text = "这句话已经发到群里";
        remote_im_writeback_group_intermediate_to_secretary(
            &state,
            &RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: contact.channel_id.clone(),
                platform: RemoteImPlatform::OnebotV11,
                remote_contact_type: "group".to_string(),
                remote_contact_id: contact.remote_contact_id.clone(),
                remote_contact_name: contact.remote_contact_name.clone(),
            },
            sent_text,
        )
        .await;
        remote_im_send_content_payload(
            &state,
            &channel,
            &contact,
            vec![serde_json::json!({ "type": "text", "text": sent_text })],
            false,
            "reply_async",
        )
        .await
        .expect("group outbound succeeds");

        let secretary_id = remote_im_find_secretary_conversation(&state, expert_conversation_id)
            .expect("find secretary after outbound")
            .expect("外发回写在没有秘书会话时要创建出来");
        let secretary_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_id, 10)
            .expect("read secretary messages");
        assert_eq!(
            secretary_messages.len(),
            1,
            "外发回写应恰好追加一条 assistant 消息，实际={secretary_messages:?}"
        );
        let outbound = &secretary_messages[0];
        assert_eq!(outbound.role.trim(), "assistant");
        let outbound_text = outbound
            .parts
            .iter()
            .filter_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            outbound_text.trim(),
            sent_text,
            "回写只记发到群里的那段文本，不带工具细节"
        );

        // 纯追加：秘书会话与专家会话都不得因此进入调度。
        assert_eq!(
            get_conversation_runtime_state(&state, &secretary_id).expect("secretary runtime"),
            MainSessionState::Idle,
            "回写不许触发秘书会话调度"
        );
        let secretary_queue_len = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&secretary_id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(secretary_queue_len, 0, "回写不许入队");
        assert_eq!(
            get_conversation_runtime_state(&state, expert_conversation_id).expect("expert runtime"),
            MainSessionState::Idle,
            "回写不许惊动专家会话"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 切片 2b：私聊外发不触发回写——私聊入站本来就落专家会话，再写一遍就是重复；
    /// 更不许为了回写凭空创建秘书会话。
    #[tokio::test]
    async fn remote_im_private_outbound_should_not_create_or_write_secretary() {
        let state = remote_im_test_state();
        let mut channel = remote_im_test_channel(
            "channel-a",
            RemoteImChannelBehaviorSettings::default(),
        );
        channel.credentials = serde_json::json!({ "mockSend": true });
        write_config(
            &state.config_path,
            &AppConfig {
                remote_im_channels: vec![channel],
                ..AppConfig::default()
            },
        )
        .expect("write config");

        let expert_conversation_id = "conversation-private-outbound";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let contact = remote_im_test_contact("contact-private-outbound", expert_conversation_id);
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        assert!(
            remote_im_find_secretary_conversation(&state, expert_conversation_id)
                .expect("find secretary before outbound")
                .is_none(),
            "私聊场景不应预先存在秘书会话"
        );

        let channel = remote_im_channel_by_id(
            &state_read_config_cached(&state).expect("read config"),
            "channel-a",
        )
        .cloned()
        .expect("channel exists");
        let sent_text = "私聊直接回复";
        remote_im_send_content_payload(
            &state,
            &channel,
            &contact,
            vec![serde_json::json!({ "type": "text", "text": sent_text })],
            false,
            "reply_async",
        )
        .await
        .expect("private outbound succeeds");

        assert!(
            remote_im_find_secretary_conversation(&state, expert_conversation_id)
                .expect("find secretary after outbound")
                .is_none(),
            "私聊外发不许为了回写创建秘书会话"
        );
        let expert_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, expert_conversation_id, 10)
            .expect("read expert messages");
        assert!(
            expert_messages.iter().all(|message| !render_message_content_for_model(message)
                .contains(sent_text)),
            "私聊外发不许回写到任何会话，实际={expert_messages:?}"
        );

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
        let secretary_conversation_id =
            remote_im_find_secretary_conversation(&state, &result.conversation_id)
                .expect("定位秘书子会话")
                .unwrap_or_else(|| panic!("群聊入站必须落在秘书子会话，专家会话={}", result.conversation_id));
        let messages = conversation_service_v2()
            .get_raw_recent_messages(&state, &secretary_conversation_id, 10)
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
        let expert_messages = conversation_service_v2()
            .get_raw_recent_messages(&state, &result.conversation_id, 10)
            .expect("read expert messages");
        assert!(
            expert_messages
                .iter()
                .all(|message| remote_im_origin_from_message(message).is_none()),
            "群聊流水只落秘书子会话，专家会话不该有这条群消息，实际={expert_messages:?}"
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
            ..Default::default()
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
        let blocked = remote_im_group_reply_gate(&state, &contact, false)
            .expect("read non-mention gate");
        assert!(!blocked.allowed);

        // 点名：只跳过能量与回复冷却，放行；是否焦点仍只看焦点词判定。
        let mention = remote_im_group_reply_gate(&state, &contact, true)
            .expect("read mention gate");
        assert!(mention.allowed);
        let pacing = effective_remote_im_group_reply_pacing(&state, &contact);
        assert_eq!(effective_remote_im_group_reply_max_chars(&pacing, false), 20);
        assert_eq!(effective_remote_im_group_reply_max_chars(&pacing, true), 200);

        // 点名也不能绕过收发许可。
        let mut denied_contact = contact.clone();
        denied_contact.allow_send = false;
        let denied = remote_im_group_reply_gate(&state, &denied_contact, true)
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

        let gate = remote_im_group_reply_gate(&state, &contact, false)
            .expect("read reply gate");
        assert!(gate.allowed);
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
    fn contact_dashboard_busy_kinds_should_report_expert_reply_while_conversation_is_running() {
        let (state, contact) = remote_im_dashboard_busy_test_state();
        let conversation_id = contact
            .bound_conversation_id
            .clone()
            .expect("busy contact bound conversation");
        set_conversation_runtime_state(
            &state,
            &conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark expert conversation running");

        let snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read replaying dashboard snapshot");
        assert_eq!(snapshot.busy_kinds, vec!["expertReply".to_string()]);
        assert!(snapshot.watermark.contains("busy:expertReply"));

        set_conversation_runtime_state(&state, &conversation_id, MainSessionState::Idle)
            .expect("mark expert conversation idle");
        let idle_snapshot = remote_im_contact_dashboard_snapshot_inner(&state, &contact.id)
            .expect("read idle dashboard snapshot");
        assert!(idle_snapshot.busy_kinds.is_empty());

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
    fn ensure_remote_im_contact_conversation_id_should_seed_independent_workspace() {
        let state = remote_im_test_state();
        let contact_id = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");

        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("ensure contact conversation");
        let expected_dir = state
            .llm_workspace_path
            .join("remote-contacts")
            .join(&contact_id);
        assert!(expected_dir.is_dir(), "独立工作区目录应被创建");
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1);
        assert_eq!(meta.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_MAIN);
        assert_eq!(meta.shell_workspaces[0].access, SHELL_WORKSPACE_ACCESS_READ_ONLY);
        assert_eq!(
            std::fs::canonicalize(&meta.shell_workspaces[0].path).expect("canonical workspace"),
            std::fs::canonicalize(&expected_dir).expect("canonical expected dir")
        );
        assert!(contact.shell_workspaces.is_empty(), "联系人旧字段不应写入");

        state_service_upsert_remote_im_contact(&state, &contact).expect("persist contact binding");
        let mut again = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let again_conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut again)
            .expect("ensure contact conversation again");
        assert_eq!(again_conversation_id, conversation_id, "重入不应新建会话");
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1, "重入不应追加工作区");

        // 路径侧补齐：已有会话的工作区被清空后，下一次初始化必须重新落盘默认独立空间。
        conversation_service_v2()
            .update_shell_workspace(
                &state,
                &conversation_id,
                None,
                Some(Vec::new()),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("clear conversation workspaces");
        let mut emptied = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let refilled_conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut emptied)
            .expect("ensure contact conversation after clear");
        assert_eq!(refilled_conversation_id, conversation_id);
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1, "空会话必须自动补回独立空间");
        assert_eq!(meta.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_MAIN);
        assert_eq!(
            meta.shell_workspaces[0].access,
            SHELL_WORKSPACE_ACCESS_READ_ONLY
        );
        assert!(emptied.shell_workspaces.is_empty(), "联系人旧字段不应写入");
    }

    #[test]
    fn remote_im_update_contact_workspace_should_write_bound_conversation() {
        let state = remote_im_test_state();
        let contact_id = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("bind contact conversation");
        state_service_upsert_remote_im_contact(&state, &contact).expect("persist contact binding");

        let workspace_dir = state.llm_workspace_path.join("shared-project");
        std::fs::create_dir_all(&workspace_dir).expect("create workspace dir");
        let output = remote_im_update_contact_workspace_inner(
            &state,
            RemoteImContactWorkspaceUpdateInput {
                contact_id: contact_id.clone(),
                shell_workspaces: vec![ShellWorkspaceConfig {
                    id: "shared".to_string(),
                    name: "shared".to_string(),
                    path: workspace_dir.to_string_lossy().to_string(),
                    level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                    access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                    built_in: false,
                }],
            },
        )
        .expect("save contact workspace");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1);
        assert_eq!(meta.shell_workspaces[0].path, workspace_dir.to_string_lossy().to_string());
        assert_eq!(output.shell_workspaces.len(), 1, "返回值应带出绑定会话的工作区");
        let contact_after = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        assert!(contact_after.shell_workspaces.is_empty(), "联系人旧字段不再写入");
    }

    #[test]
    fn remote_im_ensure_conversation_workspaces_should_refill_for_read_entry() {
        let state = remote_im_test_state();
        let contact_id = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("bind contact conversation");
        state_service_upsert_remote_im_contact(&state, &contact).expect("persist contact binding");
        conversation_service_v2()
            .update_shell_workspace(
                &state,
                &conversation_id,
                None,
                Some(Vec::new()),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("clear conversation workspaces");

        assert!(
            remote_im_ensure_conversation_workspaces(&state, &conversation_id)
                .expect("refill conversation workspaces"),
            "空工作区的远程会话必须补默认独立空间"
        );
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1, "补齐后只应有一条默认工作区");
        assert_eq!(meta.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_MAIN);
        assert_eq!(
            meta.shell_workspaces[0].access,
            SHELL_WORKSPACE_ACCESS_READ_ONLY
        );
        assert_eq!(
            std::fs::canonicalize(&meta.shell_workspaces[0].path).expect("canonical workspace"),
            std::fs::canonicalize(
                state
                    .llm_workspace_path
                    .join("remote-contacts")
                    .join(&contact_id)
            )
            .expect("canonical expected dir")
        );
        assert!(
            !remote_im_ensure_conversation_workspaces(&state, &conversation_id)
                .expect("second ensure"),
            "已有可用工作区时不应重复补"
        );
    }

    fn seed_bound_contact_conversation(state: &AppState) -> (String, String) {
        let contact_id = seed_remote_im_test_contact(state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let conversation_id = ensure_remote_im_contact_conversation_id(state, &mut contact)
            .expect("bind contact conversation");
        state_service_upsert_remote_im_contact(state, &contact).expect("persist contact binding");
        (contact_id, conversation_id)
    }

    #[test]
    fn ide_sidebar_ensure_workspace_should_reject_remote_contact_conversation() {
        let state = remote_im_test_state();
        let (_, conversation_id) = seed_bound_contact_conversation(&state);
        let before = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");

        let err = ide_chat_ensure_sidebar_workspace(
            &state,
            &conversation_id,
            &state.llm_workspace_path.to_string_lossy(),
            None,
        )
        .expect_err("远程联系人会话必须拒绝侧边栏写入");
        assert_eq!(err, "远程联系人会话不支持从侧边栏设置工作区");

        let after = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(after.shell_workspaces, before.shell_workspaces, "拒绝后不得写入任何工作区");
    }

    #[test]
    fn ide_sidebar_select_workspace_permission_should_reject_remote_contact_conversation() {
        let state = remote_im_test_state();
        let (_, conversation_id) = seed_bound_contact_conversation(&state);
        let before = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");

        let err = ide_chat_select_workspace_permission(
            &state,
            serde_json::json!({
                "conversationId": conversation_id,
                "access": SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
                "workspacePath": state.llm_workspace_path.to_string_lossy(),
            }),
        )
        .expect_err("远程联系人会话必须拒绝侧边栏提权");
        assert_eq!(err, "远程联系人会话不支持从侧边栏设置工作区");

        let after = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(after.shell_workspaces, before.shell_workspaces, "拒绝后不得写入任何工作区");
    }

    #[test]
    fn remote_im_refill_should_recheck_under_lock_and_keep_user_workspaces() {
        let state = remote_im_test_state();
        let (contact_id, conversation_id) = seed_bound_contact_conversation(&state);
        let contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let saved = vec![ShellWorkspaceConfig {
            id: "user-saved".to_string(),
            name: "user-saved".to_string(),
            path: state
                .llm_workspace_path
                .join("projects")
                .join("saved")
                .to_string_lossy()
                .to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        conversation_service_v2()
            .update_shell_workspace(
                &state,
                &conversation_id,
                None,
                Some(saved),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("save user workspaces");

        assert!(
            !remote_im_ensure_contact_conversation_workspaces(&state, &contact, &conversation_id)
                .expect("refill after user save"),
            "锁内复检发现已有用户条目时必须放弃写入"
        );
        assert!(
            !remote_im_ensure_conversation_workspaces(&state, &conversation_id)
                .expect("read entry ensure after user save"),
            "读取入口同样不得覆盖用户已保存的条目"
        );
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 1, "补齐不得追加或覆盖用户条目");
        assert_eq!(meta.shell_workspaces[0].id, "user-saved");
    }

    #[test]
    fn remote_im_ensure_conversation_workspaces_should_skip_missing_contact_silently() {
        let state = remote_im_test_state();
        let (contact_id, conversation_id) = seed_bound_contact_conversation(&state);
        conversation_service_v2()
            .update_shell_workspace(
                &state,
                &conversation_id,
                None,
                Some(Vec::new()),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("clear conversation workspaces");
        assert!(
            state_service_remove_remote_im_contact(&state, &contact_id).expect("remove contact"),
            "测试准备：联系人必须被删除"
        );

        assert!(
            !remote_im_ensure_conversation_workspaces(&state, &conversation_id)
                .expect("orphan conversation ensure must not fail"),
            "联系人已删除的孤儿会话应静默跳过"
        );
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert!(meta.shell_workspaces.is_empty(), "孤儿会话不得被补出默认工作区");
    }

    #[test]
    fn remote_im_batch_patch_contact_settings_should_unify_workspace_access() {
        let state = remote_im_test_state();
        let contact_id = seed_remote_im_test_contact(&state, "c1", "group", "g1");
        let mut contact = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        let conversation_id = ensure_remote_im_contact_conversation_id(&state, &mut contact)
            .expect("bind contact conversation");
        state_service_upsert_remote_im_contact(&state, &contact).expect("persist contact binding");
        let custom_workspaces = vec![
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
        conversation_service_v2()
            .update_shell_workspace(
                &state,
                &conversation_id,
                None,
                Some(custom_workspaces),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("seed conversation workspaces");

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

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read conversation meta");
        assert_eq!(meta.shell_workspaces.len(), 2);
        assert!(meta
            .shell_workspaces
            .iter()
            .all(|workspace| workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS));
        // 路径与层级不能被改动
        assert_eq!(meta.shell_workspaces[0].path, "E:/github/story");
        assert_eq!(meta.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_MAIN);
        // 联系人自身字段不再写入
        let contact_after = state_service_get_remote_im_contact(&state, &contact_id)
            .expect("read contact")
            .expect("contact exists");
        assert!(contact_after.shell_workspaces.is_empty());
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
        // 真建专家会话与秘书会话：巡检读的是秘书会话的流水，会话不存在时读区间会失败，
        // 走的是「重排下一次看群」那条分支，测不到本用例要锁的正常出口。
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");
        let expert = conversation_service_v2()
            .create_remote_im_contact_conversation(
                &state,
                "闹钟测试群",
                DEFAULT_AGENT_ID,
                "remote_im_contact:channel-a:group:group-alarm",
            )
            .expect("create expert conversation");
        let expert_id = expert.id.clone();
        let seeded_id = expert
            .messages
            .last()
            .expect("expert conversation seeded message")
            .id
            .clone();
        let mut contact = remote_im_test_contact("contact-alarm", &expert_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-alarm".to_string();
        contact.remote_contact_name = "闹钟测试群".to_string();
        contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        // 游标指向专家会话的种子消息：它只存在于专家会话，巡检按秘书会话读游标时查不到，
        // 走 cursor.rs 的「原游标消息已不存在 → 从会话开头读」兜底；秘书会话零消息，
        // 于是区间为空，到点处理走到「区间内没有新的联系人消息」这条出口。
        // 本用例锁的是「到点之后不留闹钟项」：失败分支会重排并重新插入闹钟项，这里必须没有。
        // 边界：联系人不匹配、联系人闭嘴这两条早退同样不留闹钟项，本用例不区分它们。
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                processed_cursor_message_id: Some(seeded_id),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write cursor");
        remote_im_resolve_or_create_secretary_conversation(&state, &expert_id, &contact)
            .expect("create secretary conversation");
        let key = remote_im_group_reply_state_key(&state, &contact.id);
        let due_at = std::time::Instant::now();
        lock_remote_im_inspection_schedule_store().next_inspection.insert(
            key.clone(),
            RemoteImInspectionSchedule {
                // 用点名路径：跳过能量门，直接走到点看群，避免能量不足的重置干扰本测试。
                kind: RemoteImGroupReplyTimerKind::Mention,
                due_at,
                anchor_message_id: "alarm-1".to_string(),
                event: chain_test_event("alarm-event", &expert_id, &contact, "alarm-1"),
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
            ..Default::default()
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
            qq_board_id: None,
            qq_message_id: None,
            qq_conversation_id: None,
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

    fn remote_im_test_message_text(message: &ChatMessage) -> String {
        message
            .parts
            .iter()
            .filter_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 群聊 + 秘书子会话的外发验收底座：渠道、专家会话、联系人、秘书会话各就位。
    fn remote_im_group_secretary_outbound_test_state(
        channel_id: &str,
        channel_credentials: Value,
        contact_id: &str,
        group_id: &str,
    ) -> (AppState, RemoteImContact, String, String) {
        let state = remote_im_test_state();
        let mut channel = remote_im_test_channel(
            channel_id,
            RemoteImChannelBehaviorSettings::default(),
        );
        channel.credentials = channel_credentials;
        write_config(
            &state.config_path,
            &AppConfig {
                remote_im_channels: vec![channel],
                ..AppConfig::default()
            },
        )
        .expect("write config");

        let expert_conversation_id = format!("conversation-{contact_id}");
        persist_session_with_model(
            &state,
            &expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact = remote_im_test_contact(contact_id, &expert_conversation_id);
        contact.channel_id = channel_id.to_string();
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = group_id.to_string();
        contact.remote_contact_name = "外发验收群".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let secretary_id = remote_im_resolve_or_create_secretary_conversation(
            &state,
            &expert_conversation_id,
            &contact,
        )
        .expect("create secretary");
        (state, contact, expert_conversation_id, secretary_id)
    }

    /// 设计 5.1：两个群各自点名时，流水、引导队列、游标必须各自归位，不许串到对方会话。
    ///
    /// 钉住的退化：巡检用错秘书会话、引导事件带错 sender、游标写进别人的流。
    #[tokio::test]
    async fn remote_im_two_groups_should_not_cross_contaminate() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.assistant_debounce_seconds = 300;
        behavior.group_reply_pacing.secretary_inspection_seconds = 300;
        write_config(
            &state.config_path,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");

        let contact_for = |contact_id: &str, group_id: &str, group_name: &str, keyword: &str| {
            let mut contact = remote_im_test_contact(contact_id, "");
            contact.remote_contact_type = "group".to_string();
            contact.remote_contact_id = group_id.to_string();
            contact.remote_contact_name = group_name.to_string();
            contact.activation_mode = "keyword".to_string();
            contact.activation_keywords = vec![keyword.to_string()];
            contact.bound_conversation_id = None;
            contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
            contact
        };
        let contact_a = contact_for("contact-cross-a", "group-cross-a", "交叉测试群甲", "fairy");
        let contact_b = contact_for("contact-cross-b", "group-cross-b", "交叉测试群乙", "muse");
        state_service_upsert_remote_im_contact(&state, &contact_a).expect("write contact a");
        state_service_upsert_remote_im_contact(&state, &contact_b).expect("write contact b");

        // 每个群两条：第一条当巡检锚点，第二条才是要搬运的片段。
        // 两个群交叉入站，专门检查流水与引导片段不会串仓。
        let anchor_a = "fairy 甲群第一条";
        let text_a = "fairy 甲群只该进甲群";
        let anchor_b = "muse 乙群第一条";
        let text_b = "muse 乙群只该进乙群";
        let first = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-cross-a",
                "交叉测试群甲",
                &format!("cross-a-1-{}", Uuid::new_v4()),
                anchor_a,
            ),
            &state,
        )
        .await
        .expect("enqueue group a anchor");
        let second = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-cross-b",
                "交叉测试群乙",
                &format!("cross-b-1-{}", Uuid::new_v4()),
                anchor_b,
            ),
            &state,
        )
        .await
        .expect("enqueue group b anchor");
        let third = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-cross-a",
                "交叉测试群甲",
                &format!("cross-a-2-{}", Uuid::new_v4()),
                text_a,
            ),
            &state,
        )
        .await
        .expect("enqueue group a slice");
        let fourth = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-cross-b",
                "交叉测试群乙",
                &format!("cross-b-2-{}", Uuid::new_v4()),
                text_b,
            ),
            &state,
        )
        .await
        .expect("enqueue group b slice");
        assert!(
            first.activate_assistant
                && second.activate_assistant
                && third.activate_assistant
                && fourth.activate_assistant,
            "四条点名都应入场"
        );
        assert_eq!(third.conversation_id, first.conversation_id);
        assert_eq!(fourth.conversation_id, second.conversation_id);
        assert_ne!(
            first.conversation_id, second.conversation_id,
            "两个群的专家会话不得复用"
        );
        let expert_a = first.conversation_id.clone();
        let expert_b = second.conversation_id.clone();
        let secretary_a = remote_im_find_secretary_conversation(&state, &expert_a)
            .expect("find secretary a")
            .expect("secretary a exists");
        let secretary_b = remote_im_find_secretary_conversation(&state, &expert_b)
            .expect("find secretary b")
            .expect("secretary b exists");
        assert_ne!(secretary_a, secretary_b, "两个群的秘书流水不得同仓");

        set_conversation_runtime_state(&state, &expert_a, MainSessionState::AssistantStreaming)
            .expect("mark expert a streaming");
        set_conversation_runtime_state(&state, &expert_b, MainSessionState::AssistantStreaming)
            .expect("mark expert b streaming");

        for contact in [&contact_a, &contact_b] {
            let key = remote_im_group_reply_state_key(&state, &contact.id);
            let scheduled = lock_remote_im_inspection_schedule_store()
                .next_inspection
                .get(&key)
                .cloned()
                .expect("group inspection scheduled");
            remote_im_group_reply_handle_timer(
                &state,
                RemoteImGroupReplyTimerAction {
                    state_key: key,
                    contact_id: contact.id.clone(),
                    kind: scheduled.kind,
                    due_at: scheduled.due_at,
                    delay: std::time::Duration::ZERO,
                },
            )
            .await;
        }

        let queue_a = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_a)
            .map(|slot| slot.pending_queue.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let queue_b = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_b)
            .map(|slot| slot.pending_queue.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        assert_eq!(queue_a.len(), 1, "甲群专家队列应恰好 1 条，实际={queue_a:?}");
        assert_eq!(queue_b.len(), 1, "乙群专家队列应恰好 1 条，实际={queue_b:?}");
        let event_a = &queue_a[0];
        let event_b = &queue_b[0];
        assert_eq!(event_a.queue_mode, ChatQueueMode::Guided);
        assert_eq!(event_b.queue_mode, ChatQueueMode::Guided);
        let sender_a = event_a.sender_info.as_ref().expect("event a sender");
        let sender_b = event_b.sender_info.as_ref().expect("event b sender");
        assert_eq!(sender_a.remote_contact_id, "group-cross-a");
        assert_eq!(sender_b.remote_contact_id, "group-cross-b");
        assert!(
            event_a
                .messages
                .iter()
                .any(|message| render_message_content_for_model(message).contains("甲群只该进甲群")),
            "甲群引导片段应来自甲群流水"
        );
        assert!(
            event_a
                .messages
                .iter()
                .all(|message| !render_message_content_for_model(message).contains("乙群只该进乙群")),
            "甲群引导片段不得混入乙群消息"
        );
        assert!(
            event_b
                .messages
                .iter()
                .any(|message| render_message_content_for_model(message).contains("乙群只该进乙群")),
            "乙群引导片段应来自乙群流水"
        );
        assert!(
            event_b
                .messages
                .iter()
                .all(|message| !render_message_content_for_model(message).contains("甲群只该进甲群")),
            "乙群引导片段不得混入甲群消息"
        );

        let secretary_a_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_a, 10)
            .expect("read secretary a messages");
        let secretary_b_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_b, 10)
            .expect("read secretary b messages");
        assert_eq!(secretary_a_messages.len(), 2, "甲群秘书流水应只有甲群这两条");
        assert_eq!(secretary_b_messages.len(), 2, "乙群秘书流水应只有乙群这两条");
        let secretary_a_text = secretary_a_messages
            .iter()
            .map(remote_im_test_message_text)
            .collect::<Vec<_>>()
            .join("\n");
        let secretary_b_text = secretary_b_messages
            .iter()
            .map(remote_im_test_message_text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(secretary_a_text.contains(anchor_a) && secretary_a_text.contains(text_a));
        assert!(!secretary_a_text.contains(anchor_b) && !secretary_a_text.contains(text_b));
        assert!(secretary_b_text.contains(anchor_b) && secretary_b_text.contains(text_b));
        assert!(!secretary_b_text.contains(anchor_a) && !secretary_b_text.contains(text_a));

        let cursor_a = remote_im_contact_processed_cursor(&state, &contact_a.id)
            .expect("read cursor a")
            .expect("cursor a set");
        let cursor_b = remote_im_contact_processed_cursor(&state, &contact_b.id)
            .expect("read cursor b")
            .expect("cursor b set");
        assert_eq!(cursor_a, secretary_a_messages[1].id, "甲群游标应停在甲群消息");
        assert_eq!(cursor_b, secretary_b_messages[1].id, "乙群游标应停在乙群消息");
        assert_ne!(cursor_a, cursor_b, "两个群的游标不得指向同一条消息");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.2：专家会话仍在应答时，耐心超时不得把联系人置为离场；专家收口后才离场。
    ///
    /// 钉住的退化：2a 之前超时无条件置 Away，专家还在流式就被判成离场。
    #[tokio::test]
    async fn remote_im_presence_timeout_should_not_depart_while_expert_is_replaying() {
        let state = remote_im_test_state();
        let contact = remote_im_test_contact(
            "contact-presence-timeout",
            "conversation-presence-timeout",
        );
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let expert_conversation_id = contact
            .bound_conversation_id
            .clone()
            .expect("bound conversation");
        set_conversation_runtime_state(
            &state,
            &expert_conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark expert streaming");
        state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .entry(expert_conversation_id.clone())
            .or_default()
            .pending_queue
            .push_back(test_pending_event(&expert_conversation_id));

        remote_im_mark_contact_present_and_schedule(&state, &contact.id, 0, "离场超时测试")
            .expect("mark present");

        let skip_log = format!(
            "[远程IM] 离场跳过 原因=专家会话仍在应答 会话={expert_conversation_id}"
        );
        let mut skip_seen = false;
        for _ in 0..100 {
            if runtime_log_messages_snapshot()
                .iter()
                .any(|message| message.contains(&skip_log))
            {
                skip_seen = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(skip_seen, "专家会话仍在应答时必须命中「离场跳过」分支，日志={skip_log}");

        let presence = lock_remote_im_contact_runtime_states(&state)
            .expect("lock runtime states")
            .get(&contact.id)
            .map(|runtime| runtime.presence_state.clone());
        assert_eq!(
            presence,
            Some(RemoteImPresenceState::Present),
            "专家仍在应答时超时不得把联系人置为离场"
        );
        assert_eq!(
            get_conversation_runtime_state(&state, &expert_conversation_id)
                .expect("expert runtime state"),
            MainSessionState::AssistantStreaming,
            "超时不得改动专家会话运行态"
        );
        let queue_len = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_conversation_id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(queue_len, 1, "超时不得清掉专家会话待办队列");

        set_conversation_runtime_state(&state, &expert_conversation_id, MainSessionState::Idle)
            .expect("mark expert idle");
        state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get_mut(&expert_conversation_id)
            .expect("expert slot")
            .pending_queue
            .clear();
        remote_im_mark_contact_present_and_schedule(&state, &contact.id, 0, "专家已收口")
            .expect("mark present again");

        let mut departed = false;
        for _ in 0..100 {
            let presence = lock_remote_im_contact_runtime_states(&state)
                .expect("lock runtime states")
                .get(&contact.id)
                .map(|runtime| runtime.presence_state.clone());
            if presence == Some(RemoteImPresenceState::Away) {
                departed = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(departed, "专家会话收口后耐心超时必须把联系人置为离场");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.2：专家会话整理上下文时，群聊 Guided 只能排队；收口后必须能正常出队。
    ///
    /// 钉住的退化：整理上下文期间引导消息被立即执行、或被「远程会话禁止压缩」一类旧门槛直接拒掉。
    #[tokio::test]
    async fn remote_im_guided_event_should_queue_while_expert_is_compacting() {
        let state = remote_im_test_state();
        let conversation_id = "conversation-guided-organizing";
        set_conversation_runtime_state(
            &state,
            conversation_id,
            MainSessionState::OrganizingContext,
        )
        .expect("mark organizing");

        let created_at = now_iso();
        let event = ChatPendingEvent {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            created_at: created_at.clone(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::RemoteIm,
            queue_mode: ChatQueueMode::Guided,
            held: false,
            messages: vec![test_text_message("user", "整理上下文期间的群聊引导", &created_at)],
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            runtime_context: None,
            sender_info: Some(RemoteImMessageSource {
                channel_id: "channel-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                im_name: "QQ".to_string(),
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-guided-organizing".to_string(),
                remote_contact_name: "整理上下文测试群".to_string(),
                sender_id: "member-a".to_string(),
                sender_name: "群友".to_string(),
                sender_avatar_url: None,
                platform_message_id: None,
            }),
        };
        let ingress = ingress_chat_event(&state, event.clone()).expect("ingress guided event");
        assert!(
            matches!(ingress, ChatEventIngress::Queued { .. }),
            "专家会话忙时引导消息必须入队"
        );

        // 直接调用生产触发器内部同一个函数：整理上下文时它必须原地返回，不拿队列。
        process_guided_queue_when_idle(&state, conversation_id)
            .await
            .expect("organizing 时引导出队应安全返回");
        assert_eq!(
            get_conversation_runtime_state(&state, conversation_id).expect("runtime state"),
            MainSessionState::OrganizingContext,
            "整理上下文时不得被引导消息改写成别的运行态"
        );
        let queue_len = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(conversation_id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(queue_len, 1, "整理上下文期间引导消息必须留在队列里");
        assert!(
            !state
                .conversation_processing_claims
                .lock()
                .expect("lock claims")
                .contains(conversation_id),
            "整理上下文期间不得领取会话处理权"
        );
        assert!(
            !runtime_log_messages_snapshot()
                .iter()
                .any(|message| message.contains("远程会话禁止压缩")),
            "群聊引导不得被「远程会话禁止压缩」这类旧门槛拒掉"
        );

        set_conversation_runtime_state(&state, conversation_id, MainSessionState::Idle)
            .expect("mark idle");
        let claimed = claim_guided_queue_events_for_conversation(&state, conversation_id)
            .expect("claim guided after idle");
        assert_eq!(claimed.len(), 1, "专家会话收口后引导消息应正常出队");
        assert_eq!(claimed[0].id, event.id);
        assert_eq!(claimed[0].queue_mode, ChatQueueMode::Guided);
        let queue_len = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(conversation_id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(queue_len, 0, "出队后队列应清空");
        assert!(
            state
                .conversation_processing_claims
                .lock()
                .expect("lock claims")
                .contains(conversation_id),
            "出队即领取会话处理权"
        );
        release_conversation_processing_claim(&state, conversation_id).expect("release claim");

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.1 第 4 步：工具中间正文外发成功后，秘书流水收到同文 assistant 记录，且不生成应答委托。
    ///
    /// 中间发言不记成功时间戳，它由最终答复路径记录。
    ///
    /// 钉住的退化：中间外发只发不回写、或回写顺带创建 `remote_im_reply` 委托。
    #[tokio::test]
    async fn remote_im_tool_intermediate_reply_should_send_and_writeback_secretary() {
        let channel_id = "channel-intermediate";
        let (state, contact, expert, secretary_id) =
            remote_im_group_secretary_outbound_test_state(
                channel_id,
                serde_json::json!({ "mockSend": true }),
                "contact-intermediate",
                "group-intermediate",
            );
        let sent_text = "工具中间先说一句";
        spawn_remote_im_auto_send_intermediate_text(
            state.clone(),
            RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: channel_id.to_string(),
                platform: RemoteImPlatform::OnebotV11,
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-intermediate".to_string(),
                remote_contact_name: contact.remote_contact_name.clone(),
            },
            sent_text.to_string(),
        );

        let mut secretary_messages = Vec::new();
        for _ in 0..150 {
            secretary_messages = conversation_service_v2()
                .get_conversation_recent_messages(&state, &secretary_id, 10)
                .expect("read secretary messages");
            if !secretary_messages.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(
            secretary_messages.len(),
            1,
            "工具中间外发成功必须回写一条秘书记录，实际={secretary_messages:?}"
        );
        let written = &secretary_messages[0];
        assert_eq!(written.role.trim(), "assistant");
        assert_eq!(
            remote_im_test_message_text(written).trim(),
            sent_text,
            "秘书流水必须原样记录实际发出的正文"
        );
        assert!(written.tool_call.is_none(), "回写不得携带 tool_call");
        assert!(written.mcp_call.is_none(), "回写不得携带 mcp_call");
        assert!(written.provider_meta.is_none(), "回写不得携带 provider_meta");
        assert_eq!(
            remote_im_test_count_delegate_records(&state, "remote_im_reply"),
            0,
            "中间外发不得生成 remote_im_reply 委托"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.2：最终回复回写只记正文，工具细节（tool_call / mcp_call / 工具标识）一律不得进秘书流水。
    ///
    /// 钉住的退化：回写直接序列化 assistant 消息，把工具事件与内部字段一起搬进只读流水仓。
    #[tokio::test]
    async fn remote_im_final_reply_writeback_should_exclude_tool_details() {
        let channel_id = "channel-final";
        let (state, contact, expert, secretary_id) =
            remote_im_group_secretary_outbound_test_state(
                channel_id,
                serde_json::json!({ "mockSend": true }),
                "contact-final",
                "group-final",
            );
        let body = "最终回复只写正文";
        let tool_marker = "call-final-tool-marker";
        let assistant_message = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "assistant".to_string(),
            created_at: now_iso(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: body.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "remoteImDecision": { "action": "reply_async" }
            })),
            tool_call: Some(vec![serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "tool_calls": [{
                    "id": tool_marker,
                    "type": "function",
                    "function": {
                        "name": "remote_im_auto_send",
                        "arguments": { "text": "内部工具参数" }
                    }
                }]
            })]),
            mcp_call: Some(vec![serde_json::json!({
                "server": "secret-server",
                "tool": "secret-tool"
            })]),
            meme_annotations: None,
        };

        let source = RemoteImActivationSource {
            qq_board_id: None,
            qq_message_id: None,
            qq_conversation_id: None,
            channel_id: channel_id.to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "group-final".to_string(),
            remote_contact_name: "外发验收群".to_string(),
        };
        remote_im_writeback_group_intermediate_to_secretary(&state, &source, body).await;
        let outcome = remote_im_auto_send_assistant_reply_to_source(
            &state,
            &source,
            body,
            Some(&assistant_message),
        )
        .await
        .expect("最终回复外发应成功")
        .expect("最终回复应有外发结果");
        assert_eq!(outcome.0, "reply_async");

        let secretary_messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_id, 10)
            .expect("read secretary messages");
        assert_eq!(secretary_messages.len(), 1, "最终回复应回写一条秘书记录");
        let written = &secretary_messages[0];
        assert_eq!(written.role.trim(), "assistant");
        assert_eq!(remote_im_test_message_text(written).trim(), body);
        assert!(written.tool_call.is_none(), "回写不得携带 tool_call");
        assert!(written.mcp_call.is_none(), "回写不得携带 mcp_call");
        assert!(written.provider_meta.is_none(), "回写不得携带 provider_meta");
        let serialized = serde_json::to_string(written).expect("serialize secretary message");
        assert!(
            !serialized.contains(tool_marker),
            "回写不得包含任何工具事件标识，实际={serialized}"
        );
        assert!(
            !serialized.contains("secret-server") && !serialized.contains("secret-tool"),
            "回写不得包含 MCP 工具标识，实际={serialized}"
        );
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint exists");
        assert!(
            checkpoint.last_success_reply_at.is_some(),
            "最终答复发送成功后必须写入成功时间戳"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.2：外发失败不落秘书流水、不写成功标记，也不会被自动重试。
    ///
    /// 钉住的退化：失败也回写（把没发出去的话记成已发），或失败后后台自动重发。
    #[tokio::test]
    async fn remote_im_failed_outbound_should_not_writeback_secretary() {
        let marker = format!(
            "mock-send-failure-{}",
            &Uuid::new_v4().simple().to_string()[..8]
        );
        let channel_id = "channel-fail-noretry";
        let (state, contact, expert, secretary_id) =
            remote_im_group_secretary_outbound_test_state(
                channel_id,
                serde_json::json!({ "mockSendError": marker.clone() }),
                "contact-fail",
                "group-fail",
            );
        let err = remote_im_auto_send_assistant_reply_to_source(
            &state,
            &RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: channel_id.to_string(),
                platform: RemoteImPlatform::OnebotV11,
                remote_contact_type: "group".to_string(),
                remote_contact_id: "group-fail".to_string(),
                remote_contact_name: "外发验收群".to_string(),
            },
            "这条发不出去",
            None,
        )
        .await
        .expect_err("外发失败必须如实返回错误");
        assert!(err.contains(&marker), "actual={err}");

        let messages = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_id, 10)
            .expect("read secretary messages");
        assert!(messages.is_empty(), "外发失败不得回写秘书，实际={messages:?}");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let messages_after = conversation_service_v2()
            .get_conversation_recent_messages(&state, &secretary_id, 10)
            .expect("read secretary messages after grace");
        assert!(
            messages_after.is_empty(),
            "外发失败后不得出现延迟回写（重试）记录，实际={messages_after:?}"
        );

        let no_retry_logged = runtime_log_messages_snapshot().iter().any(|message| {
            message.contains("自动发送 外发失败，只记日志不重试") && message.contains(&marker)
        });
        assert!(
            no_retry_logged,
            "失败必须走「只记日志不重试」分支，日志={marker}"
        );
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint exists");
        assert_eq!(
            checkpoint.last_success_reply_at, None,
            "外发失败不得写成功时间戳"
        );
        assert!(
            checkpoint.group_reply_delivery.is_none(),
            "外发失败不得写发送完成标记"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 设计 5.2：调度判据必须把「群聊 + Guided」放行到激活侧，「群聊 + Normal」留在观察侧。
    ///
    /// 钉住的退化：群聊引导又被当成观察事件二次巡检，或群聊 Normal 直接激活专家会话。
    #[test]
    fn remote_im_guided_group_event_should_activate_expert_not_observe() {
        let event_for = |contact_type: &str,
                         queue_mode: ChatQueueMode,
                         source: ChatEventSource| {
            let created_at = now_iso();
            let sender_info = matches!(source, ChatEventSource::RemoteIm).then(|| {
                RemoteImMessageSource {
                    channel_id: "channel-a".to_string(),
                    platform: RemoteImPlatform::OnebotV11,
                    im_name: "QQ".to_string(),
                    remote_contact_type: contact_type.to_string(),
                    remote_contact_id: "group-dispatch".to_string(),
                    remote_contact_name: "判据测试群".to_string(),
                    sender_id: "member-a".to_string(),
                    sender_name: "群友".to_string(),
                    sender_avatar_url: None,
                    platform_message_id: None,
                }
            });
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(),
                conversation_id: "conversation-dispatch-predicate".to_string(),
                created_at: created_at.clone(),
                created_at_ms: now_unix_ms(),
                source,
                queue_mode,
                held: false,
                messages: vec![test_text_message("user", "判据消息", &created_at)],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: None,
                sender_info,
            }
        };

        let group_guided = event_for("group", ChatQueueMode::Guided, ChatEventSource::RemoteIm);
        assert!(remote_im_event_requires_reply_delegate(&group_guided));
        assert!(remote_im_event_is_guided_direct_dispatch(&group_guided));
        assert!(
            remote_im_event_allows_assistant_activation(&group_guided, true),
            "群聊 Guided 必须落在激活侧"
        );
        assert!(
            !remote_im_event_should_observe_after_persistence(&group_guided, true),
            "群聊 Guided 不得再走观察侧"
        );
        assert!(!remote_im_event_allows_assistant_activation(&group_guided, false));

        let group_normal = event_for("group", ChatQueueMode::Normal, ChatEventSource::RemoteIm);
        assert!(remote_im_event_requires_reply_delegate(&group_normal));
        assert!(!remote_im_event_is_guided_direct_dispatch(&group_normal));
        assert!(
            !remote_im_event_allows_assistant_activation(&group_normal, true),
            "群聊 Normal 不得直接激活专家会话"
        );
        assert!(
            remote_im_event_should_observe_after_persistence(&group_normal, true),
            "群聊 Normal 必须留在观察侧"
        );

        let private_guided = event_for("private", ChatQueueMode::Guided, ChatEventSource::RemoteIm);
        assert!(!remote_im_event_requires_reply_delegate(&private_guided));
        assert!(!remote_im_event_is_guided_direct_dispatch(&private_guided));
        assert!(
            remote_im_event_allows_assistant_activation(&private_guided, true),
            "私聊沿用原行为，必须允许激活"
        );
        assert!(!remote_im_event_should_observe_after_persistence(&private_guided, true));

        let user_event = event_for("group", ChatQueueMode::Normal, ChatEventSource::User);
        assert!(!remote_im_event_requires_reply_delegate(&user_event));
        assert!(
            remote_im_event_allows_assistant_activation(&user_event, true),
            "非远程来源不受群聊判据影响"
        );
        assert!(!remote_im_event_should_observe_after_persistence(&user_event, true));
    }

    /// 秘书流水仓挂在远程联系人会话下时照常可读：快照能装配，子会话列表带 `read_only`，
    /// 对它的发送被明确拒绝。
    ///
    /// 钉住的退化：只读流水仓要么被藏起来读不到，要么被当成可对话会话接受写入。
    #[test]
    fn secretary_side_chat_should_be_visible_read_only_and_reject_send() {
        let state = remote_im_test_state();
        let expert_conversation_id = "conversation-secretary-snapshot";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact =
            remote_im_test_contact("contact-secretary-snapshot", expert_conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-secretary-snapshot".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let secretary_id = remote_im_resolve_or_create_secretary_conversation(
            &state,
            expert_conversation_id,
            &contact,
        )
        .expect("create secretary");

        let agents = vec![
            remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"),
            default_user_persona(),
        ];
        let selected_api = ApiConfig::default();
        let runtime_conversation =
            test_chat_conversation("conversation-runtime-placeholder", "active", &now_iso());

        // 读：秘书会话的快照照常装配，挂在它自己身上。
        let secretary_snapshot = read_prepare_snapshot_for_requested_conversation(
            &state,
            &secretary_id,
            &agents,
            &selected_api,
            DEFAULT_AGENT_ID,
            None,
            &runtime_conversation,
            Some(&secretary_id),
        )
        .expect("secretary snapshot request should not error")
        .expect("秘书会话必须能正常装配只读快照");
        assert_eq!(
            secretary_snapshot.storage_conversation_before.id.trim(),
            secretary_id,
            "快照必须挂在秘书会话自己身上"
        );

        let expert_snapshot = read_prepare_snapshot_for_requested_conversation(
            &state,
            expert_conversation_id,
            &agents,
            &selected_api,
            DEFAULT_AGENT_ID,
            None,
            &runtime_conversation,
            Some(expert_conversation_id),
        )
        .expect("expert snapshot request should not error")
        .expect("专家会话自身快照仍应构建成功");
        assert!(expert_snapshot.is_remote_im_contact_conversation);
        assert_eq!(
            expert_snapshot.storage_conversation_before.id.trim(),
            expert_conversation_id
        );

        // 列表：秘书会话作为子会话下发，并带只读标记。
        let expert_meta = conversation_service_v2()
            .get_conversation_meta(&state, expert_conversation_id)
            .expect("read expert meta");
        let expert_summary = build_unarchived_conversation_summary_from_meta_view(
            &state,
            expert_conversation_id,
            &[],
            &expert_meta,
            None,
        )
        .expect("assemble expert overview summary");
        assert!(
            expert_summary
                .child_conversation_ids
                .iter()
                .any(|id| id == &secretary_id),
            "秘书会话 id 必须留在专家的子会话 id 列表里"
        );
        let secretary_summary = expert_summary
            .child_conversations
            .iter()
            .find(|child| child.conversation_id == secretary_id)
            .expect("秘书会话必须出现在专家的子会话列表");
        assert!(secretary_summary.read_only, "秘书会话必须标记为只读");
        assert!(
            secretary_summary.team_name.is_none(),
            "秘书会话没有队伍身份"
        );

        // 写：对秘书会话发送被拒，错误文案可直接展示。
        let channel = tauri::ipc::Channel::new(|_| Ok(()));
        let request = SendChatRequest {
            trigger_only: false,
            session: Some(SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some(secretary_id.clone()),
            }),
            payload: ChatInputPayload {
                text: Some("你好".to_string()),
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
            speaker_agent_id: None,
            trace_id: Some("req-secretary-read-only".to_string()),
            assistant_message_id: None,
            oldest_queue_created_at: None,
            remote_im_activation_sources: Vec::new(),
            runtime_context: None,
        };
        let send_err = test_runtime()
            .block_on(send_chat_message_inner(request, &state, &channel, None))
            .expect_err("秘书会话只读，发送必须被拒绝");
        assert_eq!(send_err, REMOTE_IM_SECRETARY_READ_ONLY_MESSAGE);

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 群聊会话存在，秘书磁贴就必须存在：哪怕这个群从没收到过任何群消息。
    ///
    /// 钉住的退化：磁贴等「有消息才出现」——存量群、刚建的群打开时缺秘书磁贴。
    #[test]
    fn remote_im_group_overview_assembly_should_always_include_secretary_child() {
        let state = remote_im_test_state();
        let expert_conversation_id = "conversation-secretary-on-assembly";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact =
            remote_im_test_contact("contact-secretary-on-assembly", expert_conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-secretary-on-assembly".to_string();
        contact.remote_contact_name = "装配期秘书测试群".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        assert_eq!(
            remote_im_find_secretary_conversation(&state, expert_conversation_id)
                .expect("find secretary before assembly"),
            None,
            "前置条件：从没来过群消息的群不应已有秘书会话"
        );

        let expert_meta = conversation_service_v2()
            .get_conversation_meta(&state, expert_conversation_id)
            .expect("read expert meta");
        let expert_summary = build_unarchived_conversation_summary_from_meta_view(
            &state,
            expert_conversation_id,
            &[],
            &expert_meta,
            None,
        )
        .expect("assemble group overview summary");

        let secretary_id = remote_im_find_secretary_conversation(&state, expert_conversation_id)
            .expect("find secretary after assembly")
            .expect("装配群会话概览时必须把秘书子会话建出来");
        assert!(
            expert_summary
                .child_conversation_ids
                .iter()
                .any(|id| id == &secretary_id),
            "秘书子会话 id 必须出现在本次下发的子会话 id 列表里"
        );
        let secretary_summary = expert_summary
            .child_conversations
            .iter()
            .find(|child| child.conversation_id == secretary_id)
            .expect("秘书子会话必须出现在本次下发的子会话列表里");
        assert!(secretary_summary.read_only, "秘书磁贴必须是只读形态");

        // 幂等：再次装配不得多建一个秘书会话。
        let expert_meta = conversation_service_v2()
            .get_conversation_meta(&state, expert_conversation_id)
            .expect("read expert meta again");
        let second_summary = build_unarchived_conversation_summary_from_meta_view(
            &state,
            expert_conversation_id,
            &[],
            &expert_meta,
            None,
        )
        .expect("assemble group overview summary again");
        assert_eq!(
            second_summary
                .child_conversations
                .iter()
                .filter(|child| child.read_only)
                .count(),
            1,
            "重复装配不得多建秘书会话"
        );
        assert!(
            conversation_service_v2()
                .get_conversation_recent_messages(&state, &secretary_id, 10)
                .expect("read secretary messages")
                .is_empty(),
            "只凭装配建档，不得凭空写入流水消息"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 群联系人会话列表必须带子会话：前端靠 `childConversations` 渲染秘书磁贴。
    ///
    /// 钉住的退化：远程联系人会话不走前台概览，摘要里没有 `childConversations`，
    /// 群会话的磁贴一律渲染不出来。
    #[test]
    fn remote_im_contact_conversation_list_should_include_secretary_child() {
        let state = remote_im_test_state();
        let config = AppConfig {
            remote_im_channels: vec![remote_im_test_channel(
                "channel-a",
                RemoteImChannelBehaviorSettings::default(),
            )],
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        let expert_conversation_id = "conversation-secretary-in-contact-list";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact =
            remote_im_test_contact("contact-secretary-in-list", expert_conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-secretary-in-list".to_string();
        contact.remote_contact_name = "列表秘书测试群".to_string();
        contact.bound_agent_id = None;
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        assert_eq!(
            remote_im_find_secretary_conversation(&state, expert_conversation_id)
                .expect("find secretary before list"),
            None,
            "前置条件：还没来过群消息时库里不该有秘书会话"
        );

        let items = conversation_service_v2()
            .list_remote_im_contact_conversations(&state)
            .expect("list remote im contact conversations");
        let item = items
            .iter()
            .find(|item| item.conversation_id == expert_conversation_id)
            .expect("群联系人会话必须在列表里");
        let secretary_id = remote_im_find_secretary_conversation(&state, expert_conversation_id)
            .expect("find secretary after list")
            .expect("列表装配时必须把秘书子会话建出来");
        assert!(
            item.child_conversations
                .iter()
                .any(|child| child.conversation_id == secretary_id),
            "列表项必须带秘书子会话，实际={:?}",
            item.child_conversations
                .iter()
                .map(|child| child.conversation_id.as_str())
                .collect::<Vec<_>>()
        );
        let secretary_child = item
            .child_conversations
            .iter()
            .find(|child| child.conversation_id == secretary_id)
            .expect("秘书子会话必须在列表项里");
        assert!(secretary_child.read_only, "秘书子会话必须是只读形态");
        assert_eq!(
            secretary_child.parent_conversation_id.as_deref(),
            Some(expert_conversation_id),
            "秘书子会话必须挂在群联系人会话下"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    /// 钉住的退化：秘书子会话同时存群友消息与助手回写；搬运区间回专家会话时若不过滤
    /// `role == "assistant"`，会把助手自己的回复再次搬回专家会话造成重复气泡。
    #[tokio::test]
    async fn remote_im_debounce_secretary_messages_should_exclude_assistant_replies() {
        let state = remote_im_test_state();
        let expert_conversation_id = "conversation-debounce-exclude-assistant";
        persist_session_with_model(
            &state,
            expert_conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );
        let mut contact = remote_im_test_contact("contact-debounce-filter", expert_conversation_id);
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-debounce-filter".to_string();
        contact.remote_contact_name = "防抖过滤测试群".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        let secretary_id =
            remote_im_resolve_or_create_secretary_conversation(&state, expert_conversation_id, &contact)
                .expect("create secretary conversation");

        let make_msg = |id: &str, role: &str, text: &str| ChatMessage {
            id: id.to_string(),
            role: role.to_string(),
            created_at: now_iso(),
            speaker_agent_id: (role == "assistant").then(|| DEFAULT_AGENT_ID.to_string()),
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
        let u1 = make_msg("msg-u1", "user", "第一句群友消息");
        let a1 = make_msg("msg-a1", "assistant", "助手回复不应被搬回专家");
        let u2 = make_msg("msg-u2", "user", "第二句群友消息");
        for msg in [&u1, &a1, &u2] {
            conversation_service_v2()
                .append_message(&state, &secretary_id, msg)
                .await
                .expect("append secretary message");
        }

        let (_history, batch) = read_remote_im_debounce_secretary_messages(
            &state,
            &secretary_id,
            &u1.id,
            &u2.id,
        )
        .expect("read debounce range");
        let batch_ids = batch.iter().map(|m| m.id.as_str()).collect::<Vec<_>>();
        assert_eq!(batch_ids, vec!["msg-u1", "msg-u2"]);

        // 起点本身若恰好落到 assistant 消息上，也不得搬运该 assistant 消息
        let (_history2, batch_from_assistant) = read_remote_im_debounce_secretary_messages(
            &state,
            &secretary_id,
            &a1.id,
            &u2.id,
        )
        .expect("read debounce range starting at assistant");
        let batch_ids_2 = batch_from_assistant
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(batch_ids_2, vec!["msg-u2"]);

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn remote_im_inspection_batch_should_cap_at_50_messages_and_10kib() {
        let make_msg = |id: String, text: String| ChatMessage {
            id,
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text,
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };

        // 超过 50 条时保留最新 50 条
        let many = (0..65)
            .map(|i| make_msg(format!("m-{i}"), format!("msg-{i}")))
            .collect::<Vec<_>>();
        let capped_count = trim_remote_im_inspection_batch_to_limits(many);
        assert_eq!(capped_count.len(), 50);
        assert_eq!(capped_count.first().map(|m| m.id.as_str()), Some("m-15"));
        assert_eq!(capped_count.last().map(|m| m.id.as_str()), Some("m-64"));

        // 超过 10 KiB 时保留不超过 10 KiB 的最新消息
        let heavy = (0..10)
            .map(|i| make_msg(format!("h-{i}"), "a".repeat(2500)))
            .collect::<Vec<_>>();
        let capped_bytes = trim_remote_im_inspection_batch_to_limits(heavy);
        assert!(capped_bytes.len() < 10);
        let total_bytes: usize = capped_bytes
            .iter()
            .map(|m| serde_json::to_vec(m).expect("serialize").len())
            .sum();
        assert!(total_bytes <= 10 * 1024);
        assert_eq!(capped_bytes.last().map(|m| m.id.as_str()), Some("h-9"));
    }

    #[test]
    fn remote_im_reply_length_prompt_block_should_render_normal_and_focus_reminders() {
        assert_eq!(
            remote_im_reply_length_prompt_block(
                RemoteImReplyLengthConstraint {
                    mode: RemoteImReplyLengthMode::Normal,
                    max_chars: 20,
                },
                "zh-CN",
            )
            .as_deref(),
            Some("<system-reminder>\n尽量简短，通常一两句话、约 20 字说清；复杂或用户要求展开时可适当超出，以讲清为准。直接给最佳结论，不讲正反面，省去推理。\n</system-reminder>")
        );
        assert_eq!(
            remote_im_reply_length_prompt_block(
                RemoteImReplyLengthConstraint {
                    mode: RemoteImReplyLengthMode::Focus,
                    max_chars: 200,
                },
                "zh-CN",
            )
            .as_deref(),
            Some("<system-reminder>\n先给结论，再给必要依据，约 200 字为宜；确需展开可超出，讲清即可，不注水、不重复。分析类直接给最佳结论与关键推理，不讲正反面。\n</system-reminder>")
        );
        assert_eq!(
            remote_im_reply_length_prompt_block(
                RemoteImReplyLengthConstraint {
                    mode: RemoteImReplyLengthMode::Normal,
                    max_chars: 30,
                },
                "en-US",
            )
            .as_deref(),
            Some("<system-reminder>\nKeep it short — usually one or two sentences, about 30 characters; go longer when it's genuinely complex or the user asks for more, as long as it stays clear. Give the best conclusion you hold, don't argue both sides, skip the reasoning.\n</system-reminder>")
        );
        assert_eq!(
            remote_im_reply_length_prompt_block(
                RemoteImReplyLengthConstraint {
                    mode: RemoteImReplyLengthMode::Focus,
                    max_chars: 120,
                },
                "en-US",
            )
            .as_deref(),
            Some("<system-reminder>\nStart with the conclusion, then only the necessary evidence, about 120 characters; expand if it genuinely needs more, keep it clear, don't pad or repeat. For analysis, give the best conclusion and the key reasoning, don't argue both sides.\n</system-reminder>")
        );
        // max_chars = 0 不注入，保留原有 meta_text。
        let zero = RemoteImReplyLengthConstraint {
            mode: RemoteImReplyLengthMode::Normal,
            max_chars: 0,
        };
        assert_eq!(remote_im_reply_length_prompt_block(zero, "zh-CN"), None);
        assert_eq!(
            append_remote_im_reply_length_to_meta_text("existing-meta", Some(zero), "zh-CN"),
            "existing-meta"
        );
    }

    #[test]
    fn remote_im_group_reply_batch_focus_should_only_inspect_trimmed_batch() {
        let state = remote_im_test_state();
        let mut contact = remote_im_test_contact("contact-trimmed-focus", "");
        contact.remote_contact_type = "group".to_string();
        contact.remote_contact_id = "group-trimmed-focus".to_string();

        let make_group_msg = |id: &str, text: &str| ChatMessage {
            id: id.to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: vec![format!(
                "[远程IM] 渠道=test 联系人类型=group 联系人ID={}",
                contact.remote_contact_id
            )],
            // 巡检按 origin 的 kind / channel_id / contact_type / contact_id 四项判定「这条是不是本联系人发来的」，
            // 留空会让整批消息被过滤掉，焦点词永远匹配不到。
            provider_meta: Some(serde_json::json!({
                "origin": {
                    "kind": "remote_im",
                    "channel_id": contact.channel_id,
                    "contact_type": contact.remote_contact_type,
                    "contact_id": contact.remote_contact_id,
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };

        // 头部第 1 条含焦点词「分析」，但超过 50 条后会被裁剪掉，尾部 50 条无焦点词 → false。
        let mut head_only_range = vec![make_group_msg("msg-0", "请分析一下这个问题")];
        for i in 1..60 {
            head_only_range.push(make_group_msg(&format!("msg-{i}"), "普通闲聊"));
        }
        assert!(!remote_im_group_reply_batch_focus(
            &state,
            &contact,
            &head_only_range,
            Some("msg-59"),
        ));

        // 尾部 50 条内出现焦点词「分析」 → true。
        let mut tail_hit_range = head_only_range;
        tail_hit_range[55] = make_group_msg("msg-55", "请分析一下尾部的这个问题");
        assert!(remote_im_group_reply_batch_focus(
            &state,
            &contact,
            &tail_hit_range,
            Some("msg-59"),
        ));

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn remote_im_reply_length_chain_should_propagate_from_debounce_to_guided_event_and_meta_text() {
        let state = remote_im_test_state();
        let mut behavior = RemoteImChannelBehaviorSettings::default();
        behavior.group_reply_pacing.assistant_debounce_seconds = 300;
        behavior.group_reply_pacing.secretary_inspection_seconds = 300;
        write_config(
            &state.config_path,
            &AppConfig {
                remote_im_channels: vec![remote_im_test_channel("channel-a", behavior)],
                ..AppConfig::default()
            },
        )
        .expect("write config");
        state_write_agents_cached(
            &state,
            &[remote_im_test_agent(DEFAULT_AGENT_ID, "主助理"), default_user_persona()],
        )
        .expect("write agents");

        let contact_for = |contact_id: &str, group_id: &str, keyword: &str| {
            let mut contact = remote_im_test_contact(contact_id, "");
            contact.remote_contact_type = "group".to_string();
            contact.remote_contact_id = group_id.to_string();
            contact.remote_contact_name = group_id.to_string();
            contact.activation_mode = "keyword".to_string();
            contact.activation_keywords = vec![keyword.to_string()];
            contact.bound_conversation_id = None;
            contact.bound_agent_id = Some(DEFAULT_AGENT_ID.to_string());
            contact
        };
        let contact_normal = contact_for("contact-len-normal", "group-len-normal", "fairy");
        let contact_focus = contact_for("contact-len-focus", "group-len-focus", "muse");
        state_service_upsert_remote_im_contact(&state, &contact_normal)
            .expect("write normal contact");
        state_service_upsert_remote_im_contact(&state, &contact_focus)
            .expect("write focus contact");

        // 群 A：点名但无焦点词 -> 仍走常规档 20。
        let enq_a1 = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-len-normal",
                "常规测试群",
                &format!("len-a-1-{}", Uuid::new_v4()),
                "fairy 锚点",
            ),
            &state,
        )
        .await
        .expect("enqueue normal anchor");
        remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-len-normal",
                "常规测试群",
                &format!("len-a-2-{}", Uuid::new_v4()),
                "fairy 看看今天天气",
            ),
            &state,
        )
        .await
        .expect("enqueue normal msg");

        // 群 B：点名且含焦点词「分析」 -> 走焦点档 200。
        let enq_b1 = remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-len-focus",
                "焦点测试群",
                &format!("len-b-1-{}", Uuid::new_v4()),
                "muse 锚点",
            ),
            &state,
        )
        .await
        .expect("enqueue focus anchor");
        remote_im_enqueue_message_internal(
            remote_im_test_group_enqueue_input(
                "group-len-focus",
                "焦点测试群",
                &format!("len-b-2-{}", Uuid::new_v4()),
                "muse 分析一下这个方案",
            ),
            &state,
        )
        .await
        .expect("enqueue focus msg");

        let expert_normal = enq_a1.conversation_id;
        let expert_focus = enq_b1.conversation_id;
        set_conversation_runtime_state(&state, &expert_normal, MainSessionState::AssistantStreaming)
            .expect("mark normal expert streaming");
        set_conversation_runtime_state(&state, &expert_focus, MainSessionState::AssistantStreaming)
            .expect("mark focus expert streaming");

        for contact in [&contact_normal, &contact_focus] {
            let key = remote_im_group_reply_state_key(&state, &contact.id);
            let scheduled = lock_remote_im_inspection_schedule_store()
                .next_inspection
                .get(&key)
                .cloned()
                .expect("group inspection scheduled");
            remote_im_group_reply_handle_timer(
                &state,
                RemoteImGroupReplyTimerAction {
                    state_key: key,
                    contact_id: contact.id.clone(),
                    kind: scheduled.kind,
                    due_at: scheduled.due_at,
                    delay: std::time::Duration::ZERO,
                },
            )
            .await;
        }

        let normal_event = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_normal)
            .and_then(|slot| slot.pending_queue.front().cloned())
            .expect("normal guided event enqueued");
        let focus_event = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots")
            .get(&expert_focus)
            .and_then(|slot| slot.pending_queue.front().cloned())
            .expect("focus guided event enqueued");

        let normal_constraint = normal_event
            .runtime_context
            .as_ref()
            .and_then(|ctx| ctx.remote_im_reply_length_constraint);
        assert_eq!(
            normal_constraint,
            Some(RemoteImReplyLengthConstraint {
                mode: RemoteImReplyLengthMode::Normal,
                max_chars: 20,
            })
        );
        assert_eq!(
            append_remote_im_reply_length_to_meta_text("user-meta", normal_constraint, "zh-CN"),
            "<system-reminder>\n尽量简短，通常一两句话、约 20 字说清；复杂或用户要求展开时可适当超出，以讲清为准。直接给最佳结论，不讲正反面，省去推理。\n</system-reminder>\nuser-meta"
        );

        let focus_constraint = focus_event
            .runtime_context
            .as_ref()
            .and_then(|ctx| ctx.remote_im_reply_length_constraint);
        assert_eq!(
            focus_constraint,
            Some(RemoteImReplyLengthConstraint {
                mode: RemoteImReplyLengthMode::Focus,
                max_chars: 200,
            })
        );
        assert_eq!(
            append_remote_im_reply_length_to_meta_text("user-meta", focus_constraint, "zh-CN"),
            "<system-reminder>\n先给结论，再给必要依据，约 200 字为宜；确需展开可超出，讲清即可，不注水、不重复。分析类直接给最佳结论与关键推理，不讲正反面。\n</system-reminder>\nuser-meta"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }
