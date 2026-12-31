    #[test]
    fn build_prompt_should_include_structured_tool_history_messages() {
        let now = now_iso();
        let mut assistant_with_tool = test_text_message("assistant", "我去查一下", &now);
        assistant_with_tool.tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "bing_search",
                        "arguments": "{\"query\":\"rust\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "{\"results\":[{\"title\":\"Rust\"}]}"
            }),
        ]);
        let agent = default_agent();
        assistant_with_tool.speaker_agent_id = Some(agent.id.clone());

        let messages = vec![
            test_text_message("user", "帮我查 Rust", &now),
            assistant_with_tool,
            test_text_message("user", "继续", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert!(
            prepared
                .history_messages
                .iter()
                .any(|m| m.role == "assistant" && m.tool_calls.is_some())
        );
        assert!(
            prepared.history_messages.iter().any(|m| {
                m.role == "tool"
                    && m.tool_call_id.as_deref() == Some("call_1")
                    && m.text.contains("\"results\"")
            })
        );
    }

    #[test]
    fn build_prompt_should_replay_final_parts_reasoning_after_tool_history() {
        let now = now_iso();
        let agent = default_agent();
        let mut assistant = test_text_message("assistant", "最终回答", &now);
        assistant.speaker_agent_id = Some(agent.id.clone());
        assistant.tool_call = Some(vec![serde_json::json!({
            "role": "assistant",
            "content": null,
            "reasoning_content": "工具思考",
            "tool_calls": [{
                "id": "call_1",
                "type": "function",
                "function": {
                    "name": "read",
                    "arguments": "{}"
                }
            }]
        }), serde_json::json!({
            "role": "tool",
            "tool_call_id": "call_1",
            "content": "工具结果"
        })]);
        if let Some(MessagePart::Text {
            reasoning_content,
            ..
        }) = assistant.parts.first_mut()
        {
            *reasoning_content = Some("最终思考".to_string());
        }

        let messages = vec![
            test_text_message("user", "上一轮问题", &now),
            assistant,
            test_text_message("user", "继续", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        let final_assistant_messages = prepared
            .history_messages
            .iter()
            .filter(|message| message.role == "assistant" && message.text == "最终回答")
            .collect::<Vec<_>>();

        assert_eq!(final_assistant_messages.len(), 1);
        assert_eq!(
            final_assistant_messages[0].reasoning_content.as_deref(),
            Some("最终思考")
        );
        assert!(prepared.history_messages.iter().any(|message| {
            message.role == "assistant"
                && message.tool_calls.as_ref().is_some_and(|calls| !calls.is_empty())
                && message.reasoning_content.as_deref() == Some("工具思考")
        }));
    }

    #[test]
    fn conversation_prompt_service_snapshot_should_keep_cache_hits_stable() {
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            test_text_message("user", "帮我看一下会话缓存", &now),
            test_text_message("assistant", "我先整理一下", &now),
            test_text_message("user", "继续", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now.clone()));
        let fixed_system_prompt = build_core_system_prompt_text(
            &conv,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );

        let first = conversation_prompt_service().build_prompt_snapshot(
            None,
            "chat",
            &conv,
            &agent,
            &[agent.clone()],
            "zh-CN",
            None,
            &fixed_system_prompt,
            None,
            None,
            &[],
            None,
        );
        let second = conversation_prompt_service().build_prompt_snapshot(
            None,
            "chat",
            &conv,
            &agent,
            &[agent.clone()],
            "zh-CN",
            None,
            &fixed_system_prompt,
            None,
            None,
            &[],
            None,
        );

        assert_eq!(first.revisions, second.revisions);
        assert_eq!(first.core_prompt, second.core_prompt);
        assert_eq!(first.environment_prompt, second.environment_prompt);
        assert_eq!(first.abstract_messages, second.abstract_messages);
    }

    #[test]
    fn build_core_system_prompt_text_should_append_user_profile_snapshot_into_user_settings() {
        let now = now_iso();
        let agent = default_agent();
        let mut conv = test_active_conversation_with_messages(
            vec![test_text_message("user", "测试画像快照", &now)],
            Some(now),
        );
        conv.user_profile_snapshot =
            "[id:profile-1] 偏好早晨回复\n> 近期交流稳定提到晨间安排"
                .to_string();

        let fixed_system_prompt = build_core_system_prompt_text(
            &conv,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );

        assert!(fixed_system_prompt.contains("<admin user settings>"));
        assert!(fixed_system_prompt.contains("用户画像快照："));
        assert!(fixed_system_prompt.contains("[id:profile-1]"));
        assert!(fixed_system_prompt.contains("偏好早晨回复"));
    }

    #[test]
    fn conversation_prompt_service_prompt_revision_should_ignore_todos_and_memory_recall() {
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            test_text_message("user", "检查 prompt revision", &now),
            test_text_message("assistant", "收到", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now.clone()));
        let fixed_system_prompt = build_core_system_prompt_text(
            &conv,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );
        let baseline = conversation_prompt_service().build_prompt_snapshot(
            None,
            "chat",
            &conv,
            &agent,
            &[agent.clone()],
            "zh-CN",
            None,
            &fixed_system_prompt,
            None,
            None,
            &[],
            None,
        );

        let mut with_conversation_side_blocks = conv.clone();
        with_conversation_side_blocks.current_todos.push(ConversationTodoItem {
            content: "第一步".to_string(),
            status: "in_progress".to_string(),
        });
        with_conversation_side_blocks
            .memory_recall_table
            .push("memory-1".to_string());
        let fixed_after = build_core_system_prompt_text(
            &with_conversation_side_blocks,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );
        let mutated = conversation_prompt_service().build_prompt_snapshot(
            None,
            "chat",
            &with_conversation_side_blocks,
            &agent,
            &[agent.clone()],
            "zh-CN",
            None,
            &fixed_after,
            None,
            None,
            &[],
            None,
        );

        assert_eq!(baseline.revisions.prompt_revision, mutated.revisions.prompt_revision);
    }

    #[test]
    fn build_core_system_prompt_text_should_skip_system_rules_block_when_disabled() {
        let now = now_iso();
        let mut agent = default_agent();
        let conv = test_active_conversation_with_messages(
            vec![test_text_message("user", "测试关闭系统准则", &now)],
            Some(now),
        );

        let enabled = build_core_system_prompt_text(
            &conv,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );
        assert!(enabled.contains("<system rules>"));

        agent.include_system_rules = false;
        let disabled = build_core_system_prompt_text(
            &conv,
            &agent,
            Some(("用户", "我是测试用户")),
            "zh-CN",
            None,
        );
        assert!(!disabled.contains("<system rules>"));
        // 关闭准则只影响准则块，人格设定与语言设置等骨架块照旧注入。
        assert!(disabled.contains("<persona settings>"));
        assert!(disabled.contains("<language settings>"));
    }

    #[test]
    fn build_prompt_should_map_non_self_personas_to_user_with_speaker_block() {
        let now = now_iso();
        let agent = default_agent();
        let system_persona = default_system_persona();
        let messages = vec![
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(system_persona.id.clone()),
                parts: vec![MessagePart::Text {
                    text: "请检查今天的任务触发情况".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "assistant".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(agent.id.clone()),
                parts: vec![MessagePart::Text {
                    text: "我马上处理".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "assistant".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(system_persona.id.clone()),
                parts: vec![MessagePart::Text {
                    text: "现在补发第二次提醒".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona(), system_persona.clone()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 2);
        assert_eq!(prepared.history_messages[0].role, "user");
        assert_eq!(prepared.history_messages[1].role, "assistant");
        assert!(prepared.latest_user_text.contains("现在补发第二次提醒"));
    }

    #[test]
    fn build_prompt_user_meta_text_should_not_append_memory_injected_tag() {
        let now = now_iso();
        let mut message = test_text_message("user", "继续", &now);
        message.extra_text_blocks.push(
            "[id:m1] 用户询问 codex 是什么\n> 无"
                .to_string(),
        );

        let meta = build_prompt_user_meta_text(
            &message,
            &[default_agent(), default_user_persona()],
            "用户",
            "zh-CN",
            false,
        )
        .expect("meta text");

        assert!(!meta.contains("memory=已注入"));
        assert!(meta.contains("T"));
    }

    #[test]
    fn build_prompt_user_meta_text_should_include_local_user_id() {
        let now = now_iso();
        let mut message = test_text_message("user", "继续", &now);
        message.speaker_agent_id = Some(USER_PERSONA_ID.to_string());

        let meta = build_prompt_user_meta_text(
            &message,
            &[default_agent(), default_user_persona()],
            "用户",
            "zh-CN",
            false,
        )
        .expect("meta text");

        assert!(meta.contains("user_id=user-persona"));
    }

    #[test]
    fn build_prompt_user_meta_text_should_use_snake_case_remote_identity_tags() {
        let now = now_iso();
        let mut message = test_text_message("user", "你好", &now);
        message.provider_meta = Some(serde_json::json!({
            "origin": {
                "kind": "remote_im",
                "channel_id": "remote-im-1",
                "contact_type": "group",
                "contact_id": "group-42",
                "contact_name": "测试群",
                "sender_id": "member-7",
                "sender_name": "张三"
            }
        }));

        let meta = build_prompt_user_meta_text(
            &message,
            &[default_agent(), default_user_persona()],
            "用户",
            "zh-CN",
            true,
        )
        .expect("meta text");

        assert!(meta.contains("[张三/member-7]"));
        assert!(!meta.contains("测试群"));
        assert!(!meta.contains("channel_id=remote-im-1"));
        assert!(!meta.contains("contact_id=group-42"));
        assert!(!meta.contains("channelId="));
        assert!(!meta.contains("contactId="));
    }

    #[test]
    fn build_prompt_user_meta_text_should_ignore_legacy_remote_identity_keys() {
        let now = now_iso();
        let mut message = test_text_message("user", "你好", &now);
        message.provider_meta = Some(serde_json::json!({
            "origin": {
                "kind": "remote_im",
                "channelId": "legacy-channel",
                "remoteContactType": "private",
                "remoteContactId": "legacy-contact",
                "remoteContactName": "旧联系人",
                "senderName": "旧联系人"
            }
        }));

        let meta = build_prompt_user_meta_text(
            &message,
            &[default_agent(), default_user_persona()],
            "用户",
            "zh-CN",
            true,
        )
        .expect("meta text");

        assert!(!meta.contains("旧联系人"));
        assert!(!meta.contains("channel_id=legacy-channel"));
        assert!(!meta.contains("contact_id=legacy-contact"));
    }

    #[test]
    fn build_prompt_should_delay_inject_retrieved_memories_with_request_local_dedupe() {
        let state = test_chat_runtime_state();
        let drafts = vec![
            MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "用户很喜欢猫咪".to_string(),
                reasoning: "因为用户妈妈从小养猫".to_string(),
                tags: vec!["猫".to_string()],
                owner_agent_id: None,
            },
            MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "用户对花生过敏".to_string(),
                reasoning: "因为用户小时候吃花生酱休克过".to_string(),
                tags: vec!["花生".to_string(), "过敏".to_string()],
                owner_agent_id: None,
            },
        ];
        let (saved, _) = memory_store_upsert_drafts(&state.data_path, &drafts).expect("seed memories");
        let cat_memory_id = saved[0].id.clone().expect("cat memory id");
        let peanut_memory_id = saved[1].id.clone().expect("peanut memory id");
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "我家猫吐毛球怎么办？".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "retrieved_memory_ids": [cat_memory_id]
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "assistant".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(agent.id.clone()),
                parts: vec![MessagePart::Text {
                    text: "吐毛球可以先观察饮食和梳毛频率。".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "我想吃花生酱面包，可以吗？".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "retrieved_memory_ids": [saved[0].id.clone().expect("dup cat id"), peanut_memory_id.clone(), peanut_memory_id]
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            Some(&state.data_path),
            None,
            None,
        );

        let history_extra = prepared.history_messages[0].extra_text_blocks.join("\n");
        assert_eq!(history_extra.matches("用户很喜欢猫咪").count(), 1);
        assert!(!history_extra.contains("因为用户妈妈从小养猫"));
        assert!(!history_extra.contains("用户对花生过敏"));
        assert!(prepared.latest_user_extra_text.contains("用户对花生过敏"));
        assert_eq!(prepared.latest_user_extra_text.matches("用户很喜欢猫咪").count(), 0);
        assert_eq!(prepared.latest_user_extra_text.matches("用户对花生过敏").count(), 1);
    }

    #[test]
    fn manual_memory_recall_mode_should_skip_rag_but_keep_builtin_recall() {
        let state = test_chat_runtime_state();
        let mut agent = default_agent();
        agent.memory_recall_mode = MEMORY_RECALL_MODE_MANUAL.to_string();
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("seed agents");
        memory_store_upsert_drafts(
            &state.data_path,
            &[MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "用户喜欢猫咪".to_string(),
                reasoning: "回归测试".to_string(),
                tags: vec!["猫咪".to_string()],
                owner_agent_id: None,
            }],
        )
        .expect("seed memory");
        let user_message = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "猫咪".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        };

        let recall_payload = collect_recall_payload_for_user_message(
            &state.data_path,
            &[agent.clone()],
            &agent.id,
            &user_message,
        )
        .expect("collect recall payload");
        assert!(recall_payload.stored_ids.is_empty());
        assert!(recall_payload.raw_ids.is_empty());

        let memory_context = memory_agent_context_from_agent(&agent)
            .expect("manual memory context");
        let recall_result = builtin_recall(&state, &memory_context, "猫咪", None, None, None)
            .expect("manual recall");
        let memory_board = recall_result
            .get("memories")
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert_eq!(recall_result.get("count").and_then(Value::as_u64), Some(1));
        assert!(memory_board.contains("用户喜欢猫咪"));
    }

    #[test]
    fn off_memory_recall_mode_should_skip_rag_and_builtin_recall_results() {
        let state = test_chat_runtime_state();
        let mut agent = default_agent();
        agent.memory_recall_mode = MEMORY_RECALL_MODE_OFF.to_string();
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("seed agents");
        memory_store_upsert_drafts(
            &state.data_path,
            &[MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "用户喜欢猫咪".to_string(),
                reasoning: "回归测试".to_string(),
                tags: vec!["猫咪".to_string()],
                owner_agent_id: None,
            }],
        )
        .expect("seed memory");
        let user_message = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "猫咪".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        };

        let recall_payload = collect_recall_payload_for_user_message(
            &state.data_path,
            &[agent.clone()],
            &agent.id,
            &user_message,
        )
        .expect("collect recall payload");
        assert!(recall_payload.stored_ids.is_empty());
        assert!(recall_payload.raw_ids.is_empty());

        let memory_context = memory_agent_context_from_agent(&agent)
            .expect("off memory context");
        let recall_result = builtin_recall(&state, &memory_context, "猫咪", None, None, None)
            .expect("off recall");
        assert_eq!(recall_result.get("count").and_then(Value::as_u64), Some(0));
        assert_eq!(recall_result.get("total").and_then(Value::as_u64), Some(0));
        assert_eq!(
            recall_result.get("memories").and_then(Value::as_str),
            Some("")
        );
    }

    #[test]
    fn builtin_memory_save_should_use_current_tool_agent_as_owner() {
        let state = test_chat_runtime_state();
        let mut assistant = default_agent();
        assistant.private_memory_enabled = true;
        let mut worker = default_agent();
        worker.id = "worker-agent".to_string();
        worker.name = "执行者".to_string();
        worker.private_memory_enabled = true;
        let worker_memory_context =
            memory_agent_context_from_agent(&worker).expect("worker memory context");
        state_write_agents_cached(
            &state,
            &[assistant.clone(), worker.clone(), default_user_persona()],
        )
        .expect("seed agents");

        let result = builtin_memory_save(
            &state,
            &worker_memory_context,
            serde_json::json!({
                "action": "create",
                "memory": {
                    "memoryType": "knowledge",
                    "judgment": "当前任务由执行者人格负责",
                    "reasoning": "回归测试",
                    "tags": ["执行者", "回归"]
                }
            }),
        )
        .expect("save memory");

        assert_eq!(result.get("saved").and_then(Value::as_bool), Some(true));
        let memories = memory_store_list_memories(&state.data_path).expect("list memories");
        assert_eq!(memories.len(), 1);
        assert_eq!(memories[0].owner_agent_id.as_deref(), Some(worker.id.as_str()));
        assert_eq!(memories[0].judgment, "当前任务由执行者人格负责");
    }

    #[test]
    fn builtin_recall_should_read_memories_for_current_tool_agent_only() {
        let state = test_chat_runtime_state();
        let mut assistant = default_agent();
        assistant.private_memory_enabled = true;
        let mut worker = default_agent();
        worker.id = "worker-agent".to_string();
        worker.name = "执行者".to_string();
        worker.private_memory_enabled = true;
        let worker_memory_context =
            memory_agent_context_from_agent(&worker).expect("worker memory context");
        state_write_agents_cached(
            &state,
            &[assistant.clone(), worker.clone(), default_user_persona()],
        )
        .expect("seed agents");
        memory_store_upsert_drafts(
            &state.data_path,
            &[
                MemoryDraftInput {
                    memory_type: "knowledge".to_string(),
                    judgment: "这是主助理的私有记忆".to_string(),
                    reasoning: "回归测试".to_string(),
                    tags: vec!["共享线索".to_string()],
                    owner_agent_id: Some(assistant.id.clone()),
                },
                MemoryDraftInput {
                    memory_type: "knowledge".to_string(),
                    judgment: "这是执行者的私有记忆".to_string(),
                    reasoning: "回归测试".to_string(),
                    tags: vec!["共享线索".to_string()],
                    owner_agent_id: Some(worker.id.clone()),
                },
            ],
        )
        .expect("seed memories");

        let result = builtin_recall(&state, &worker_memory_context, "共享线索", None, None, None)
            .expect("recall current agent memories");
        let memory_board = result
            .get("memories")
            .and_then(Value::as_str)
            .unwrap_or_default();

        assert_eq!(result.get("count").and_then(Value::as_u64), Some(1));
        assert!(memory_board.contains("这是执行者的私有记忆"));
        assert!(!memory_board.contains("这是主助理的私有记忆"));
    }

    #[test]
    fn builtin_memory_tools_should_accept_deputy_agent_as_current_persona() {
        let state = test_chat_runtime_state();
        let assistant = default_agent();
        let deputy = default_deputy_agent();
        let deputy_memory_context =
            memory_agent_context_from_agent(&deputy).expect("deputy memory context");
        state_write_agents_cached(
            &state,
            &[assistant, deputy.clone(), default_user_persona(), default_system_persona()],
        )
        .expect("seed agents");

        let save_result = builtin_memory_save(
            &state,
            &deputy_memory_context,
            serde_json::json!({
                "action": "create",
                "memory": {
                    "memoryType": "knowledge",
                    "judgment": "这是副手人格记录的共享记忆",
                    "reasoning": "回归测试",
                    "tags": ["副手回归", "共享"]
                }
            }),
        )
        .expect("save deputy memory");

        assert_eq!(save_result.get("saved").and_then(Value::as_bool), Some(true));

        let recall_result = builtin_recall(&state, &deputy_memory_context, "副手回归", None, None, None)
            .expect("recall deputy memory");
        let memory_board = recall_result
            .get("memories")
            .and_then(Value::as_str)
            .unwrap_or_default();

        assert_eq!(recall_result.get("count").and_then(Value::as_u64), Some(1));
        assert!(memory_board.contains("这是副手人格记录的共享记忆"));
    }

    #[test]
    fn build_prompt_user_meta_text_should_skip_compaction_message_metadata() {
        let now = now_iso();
        let mut message = test_text_message(
            "user",
            "[上下文整理]\n触发原因：manual\n整理摘要：\n用户刚刚确认继续推进。",
            &now,
        );
        message.provider_meta = Some(serde_json::json!({
            "message_meta": {
                "kind": "context_compaction"
            },
            "origin": {
                "kind": "remote_im",
                "channel_id": "remote-im-1",
                "contact_type": "private",
                "contact_id": "contact-42",
                "contact_name": "测试联系人",
                "sender_name": "张三"
            }
        }));

        let meta = build_prompt_user_meta_text(
            &message,
            &[default_agent(), default_user_persona()],
            "用户",
            "zh-CN",
            true,
        );

        assert!(meta.is_none());
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_keep_structured_tool_history_messages() {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![
                PreparedHistoryMessage {
                    role: "user".to_string(),
                    text: "你好".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: Some("[测试用户] 2026-03-18T12:18".to_string()),
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: None,
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: String::new(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "bing_search", "arguments": "{\"query\":\"rust\"}" }
                    })]),
                    tool_call_id: None,
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"results\":[{\"title\":\"Rust\"}]}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_1".to_string()),
                    reasoning_content: None,
                },
            ],
            latest_user_text: "继续".to_string(),
            latest_user_meta_text: "2026-02-11 17:30:45".to_string(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let messages = prepared_prompt_to_messages_json(&prepared);
        assert!(messages.iter().any(|m| {
            m.get("role").and_then(Value::as_str) == Some("assistant")
                && m.get("tool_calls").and_then(Value::as_array).is_some()
        }));
        assert!(messages.iter().any(|m| {
            m.get("role").and_then(Value::as_str) == Some("tool")
                && m.get("tool_call_id").and_then(Value::as_str) == Some("call_1")
        }));
        assert!(messages.iter().any(|m| {
            m.get("role").and_then(Value::as_str) == Some("user")
                && m.get("content")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.len() == 2
                            && arr[0].get("type").and_then(Value::as_str) == Some("text")
                            && arr[0].get("text").and_then(Value::as_str)
                                == Some("[测试用户] 2026-03-18T12:18")
                            && arr[1].get("type").and_then(Value::as_str) == Some("text")
                            && arr[1].get("text").and_then(Value::as_str) == Some("你好")
                    })
                    .unwrap_or(false)
        }));
    }

    #[test]
    fn build_prompt_should_not_extract_latest_user_when_tail_is_assistant() {
        let now = now_iso();
        let agent = default_agent();
        let mut user_message = test_text_message("user", "现在时间是多少？", &now);
        user_message.speaker_agent_id = None;
        let mut assistant_message = test_text_message("assistant", "2026-03-30 00:26（+08:00）", &now);
        assistant_message.speaker_agent_id = Some(agent.id.clone());
        let messages = vec![user_message, assistant_message];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert!(prepared.latest_user_text.trim().is_empty());
        assert_eq!(prepared.history_messages.len(), 2);
        assert_eq!(prepared.history_messages[0].role, "user");
        assert_eq!(prepared.history_messages[1].role, "assistant");
    }

    #[test]
    fn build_prompt_should_merge_adjacent_plain_assistant_history_messages() {
        let now = now_iso();
        let agent = default_agent();
        let mut user_message = test_text_message("user", "先听我说", &now);
        user_message.speaker_agent_id = None;
        let mut assistant_message_1 = test_text_message("assistant", "第一段回复", &now);
        assistant_message_1.speaker_agent_id = Some(agent.id.clone());
        let mut assistant_message_2 = test_text_message("assistant", "第二段补充", &now);
        assistant_message_2.speaker_agent_id = Some(agent.id.clone());
        let messages = vec![user_message, assistant_message_1, assistant_message_2];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 2);
        assert_eq!(prepared.history_messages[0].role, "user");
        assert_eq!(prepared.history_messages[1].role, "assistant");
        assert_eq!(prepared.history_messages[1].text, "第一段回复\n\n第二段补充");
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_keep_tool_call_reasoning_per_assistant_message(
    ) {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![
                PreparedHistoryMessage {
                    role: "user".to_string(),
                    text: "查一下结果".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: None,
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: "我先调用工具".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_1",
                        "type": "function",
                        "function": {
                            "name": "search_docs",
                            "arguments": "{\"q\":\"结果\"}"
                        }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("先查资料".to_string()),
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: "工具结果我看完了".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_2",
                        "type": "function",
                        "function": {
                            "name": "resolve_link",
                            "arguments": "{\"query\":\"结果详情\"}"
                        }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("再补一轮定位".to_string()),
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"ok\":true}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_2".to_string()),
                    reasoning_content: None,
                },
            ],
            latest_user_text: String::new(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let messages = prepared_prompt_to_messages_json(&prepared);

        assert_eq!(messages.len(), 5);
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(
            messages[2]["content"].as_str(),
            Some("我先调用工具")
        );
        assert_eq!(
            messages[2]["reasoning_content"].as_str(),
            Some("先查资料")
        );
        assert_eq!(
            messages[2]["tool_calls"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(messages[3]["role"], "assistant");
        assert_eq!(
            messages[3]["content"].as_str(),
            Some("工具结果我看完了")
        );
        assert_eq!(
            messages[3]["reasoning_content"].as_str(),
            Some("再补一轮定位")
        );
        assert_eq!(
            messages[3]["tool_calls"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(messages[4]["role"], "tool");
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_keep_reasoning_for_four_tool_rounds_in_order() {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![
                PreparedHistoryMessage {
                    role: "user".to_string(),
                    text: "继续完成任务".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: None,
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: String::new(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "read_file", "arguments": "{\"path\":\"a.md\"}" }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("第1轮思考".to_string()),
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"ok\":true,\"step\":1}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_1".to_string()),
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: String::new(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_2",
                        "type": "function",
                        "function": { "name": "grep", "arguments": "{\"pattern\":\"quest\"}" }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("第2轮思考".to_string()),
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"ok\":true,\"step\":2}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_2".to_string()),
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: String::new(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_3",
                        "type": "function",
                        "function": { "name": "http", "arguments": "{\"url\":\"/quests\"}" }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("第3轮思考".to_string()),
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"ok\":true,\"step\":3}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_3".to_string()),
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: String::new(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: Some(vec![serde_json::json!({
                        "id": "call_4",
                        "type": "function",
                        "function": { "name": "write_file", "arguments": "{\"path\":\"out.md\"}" }
                    })]),
                    tool_call_id: None,
                    reasoning_content: Some("第4轮思考".to_string()),
                },
                PreparedHistoryMessage {
                    role: "tool".to_string(),
                    text: "{\"ok\":true,\"step\":4}".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: Some("call_4".to_string()),
                    reasoning_content: None,
                },
            ],
            latest_user_text: "继续下一步".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let messages = prepared_prompt_to_messages_json(&prepared);
        let assistant_tool_reasonings = messages
            .iter()
            .filter(|message| {
                message.get("role").and_then(Value::as_str) == Some("assistant")
                    && message.get("tool_calls").and_then(Value::as_array).is_some()
            })
            .map(|message| {
                message
                    .get("reasoning_content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            })
            .collect::<Vec<_>>();

        assert_eq!(
            assistant_tool_reasonings,
            vec![
                "第1轮思考".to_string(),
                "第2轮思考".to_string(),
                "第3轮思考".to_string(),
                "第4轮思考".to_string(),
            ]
        );
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_keep_reasoning_for_plain_assistant_messages() {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![PreparedHistoryMessage {
                role: "assistant".to_string(),
                text: "这是结论".to_string(),
                extra_text_blocks: Vec::new(),
                user_time_text: None,
                images: Vec::new(),
                audios: Vec::new(),
                tool_calls: None,
                tool_call_id: None,
                reasoning_content: Some("这是思考过程".to_string()),
            }],
            latest_user_text: String::new(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let messages = prepared_prompt_to_messages_json(&prepared);

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["content"].as_str(), Some("这是结论"));
        assert_eq!(
            messages[1]["reasoning_content"].as_str(),
            Some("这是思考过程")
        );
    }

    #[test]
    fn build_prompt_should_replay_clean_tool_reasoning_chain_on_new_dispatch() {
        let now = now_iso();
        let agent = default_agent();
        let mut assistant = test_text_message("assistant", "我已经完成了工具阶段", &now);
        assistant.speaker_agent_id = Some(agent.id.clone());
        assistant.tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第1次请求返回的思考",
                "tool_calls": [{
                    "id": "fc_1",
                    "type": "function",
                    "function": { "name": "read_file", "arguments": "{\"path\":\"a.md\"}" }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "fc_1",
                "content": "{\"ok\":true,\"step\":1}"
            }),
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第2次请求返回的思考",
                "tool_calls": [{
                    "id": "fc_2",
                    "type": "function",
                    "function": { "name": "grep", "arguments": "{\"pattern\":\"quest\"}" }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "fc_2",
                "content": "{\"ok\":true,\"step\":2}"
            }),
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第3次请求返回的思考",
                "tool_calls": [{
                    "id": "fc_3",
                    "type": "function",
                    "function": { "name": "http", "arguments": "{\"url\":\"/quests\"}" }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "fc_3",
                "content": "{\"ok\":true,\"step\":3}"
            }),
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "第4次请求返回的思考",
                "tool_calls": [{
                    "id": "fc_4",
                    "type": "function",
                    "function": { "name": "write_file", "arguments": "{\"path\":\"out.md\"}" }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "fc_4",
                "content": "{\"ok\":true,\"step\":4}"
            }),
        ]);
        let messages = vec![
            test_text_message("user", "先帮我查 quest API", &now),
            assistant,
            test_text_message("user", "现在继续下一次调度", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        let tool_reasonings = prepared
            .history_messages
            .iter()
            .filter(|message| {
                message.role == "assistant"
                    && message
                        .tool_calls
                        .as_ref()
                        .map(|calls| !calls.is_empty())
                        .unwrap_or(false)
            })
            .map(|message| message.reasoning_content.clone().unwrap_or_default())
            .collect::<Vec<_>>();

        assert_eq!(
            tool_reasonings,
            vec![
                "第1次请求返回的思考".to_string(),
                "第2次请求返回的思考".to_string(),
                "第3次请求返回的思考".to_string(),
                "第4次请求返回的思考".to_string(),
            ]
        );
        assert!(tool_reasonings.iter().all(|value| value != "整轮累计思考A。整轮累计思考A。整轮累计思考A。"));
        assert!(
            prepared.history_messages.iter().any(|message| {
                message.role == "assistant"
                    && message.text == "我已经完成了工具阶段"
                    && message.reasoning_content.is_none()
            })
        );
    }

    #[test]
    fn build_prompt_should_replay_persisted_real_tool_message_into_request_preview_shape() {
        let agent = default_agent();
        let raw: Value = serde_json::from_str(
            r#"{
                "kind":"message",
                "message":{
                    "id":"926b767d-c730-4e20-bfba-e57a84ee40b9",
                    "role":"assistant",
                    "createdAt":"2026-05-08T11:44:08Z",
                    "speakerAgentId":"persona-1776445616370",
                    "parts":[
                        {
                            "type":"text",
                            "text":"这是一张你发来的截图，显示的是我们的聊天界面和刚才查询终端版本的对话内容。看起来你想让我看什么？\n\n让我再仔细看看截图内容——它展示的就是我们刚刚这段对话：你问我终端版本，我执行了 `pwsh --version`，返回了 PowerShell 7.5.4 的信息。\n\n你想确认什么？还是截错了？"
                        }
                    ],
                    "extraTextBlocks":[],
                    "toolCall":[
                        {
                            "content":null,
                            "reasoning_content":"用户想让我调用一次终端命令，查看版本信息。这应该是指操作系统的终端信息，比如 PowerShell 版本之类的。",
                            "role":"assistant",
                            "tool_calls":[
                                {
                                    "call_id":"call_915742b663134f368df81c7d",
                                    "function":{
                                        "arguments":"{\"command\":\"pwsh --version; Write-Host \\\"---\\\"; $PSVersionTable; Write-Host \\\"---\\\"; [System.Environment]::OSVersion.VersionString\"}",
                                        "name":"exec"
                                    },
                                    "id":"call_915742b663134f368df81c7d",
                                    "type":"function"
                                }
                            ]
                        },
                        {
                            "content":"{\"durationMs\":764,\"exitCode\":0,\"ok\":true,\"stderr\":\"\",\"stderrTruncated\":false,\"stdout\":\"PowerShell 7.5.4\\r\\n---\\r\\nPSVersion 7.5.4\\r\\n---\\r\\nMicrosoft Windows NT 10.0.26200.0\\r\\n\",\"stdoutTruncated\":false,\"timedOut\":false,\"truncated\":false}",
                            "role":"tool",
                            "tool_call_id":"call_915742b663134f368df81c7d"
                        }
                    ],
                    "mcpCall":null
                }
            }"#,
        )
        .expect("real stored message json should parse");
        let mut assistant: ChatMessage = serde_json::from_value(raw["message"].clone())
            .expect("chat message should deserialize from stored json");
        assistant.speaker_agent_id = Some(agent.id.clone());

        let messages = vec![
            test_text_message("user", "你先调用一次工具，看看终端版本，然后告诉我是什么", "2026-05-08T11:43:52Z"),
            assistant,
            test_text_message("user", "继续", "2026-05-08T11:45:00Z"),
        ];
        let conv = test_active_conversation_with_messages(messages, Some("2026-05-08T11:45:00Z".to_string()));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert!(prepared.history_messages.iter().any(|message| {
            message.role == "assistant"
                && message
                    .tool_calls
                    .as_ref()
                    .map(|calls| calls.len() == 1)
                    .unwrap_or(false)
                && message.reasoning_content.as_deref() == Some("用户想让我调用一次终端命令，查看版本信息。这应该是指操作系统的终端信息，比如 PowerShell 版本之类的。")
        }));
        assert!(prepared.history_messages.iter().any(|message| {
            message.role == "tool"
                && message.tool_call_id.as_deref() == Some("call_915742b663134f368df81c7d")
                && message.text.contains("PowerShell 7.5.4")
        }));
        assert!(prepared.history_messages.iter().any(|message| {
            message.role == "assistant"
                && message.text.contains("这是一张你发来的截图")
                && message.reasoning_content.is_none()
        }));

        let request_messages = prepared_prompt_to_messages_json(&prepared);
        assert!(request_messages.iter().any(|message| {
            message.get("role").and_then(Value::as_str) == Some("assistant")
                && message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .map(|calls| calls.len() == 1)
                    .unwrap_or(false)
                && message
                    .get("reasoning_content")
                    .and_then(Value::as_str)
                    == Some("用户想让我调用一次终端命令，查看版本信息。这应该是指操作系统的终端信息，比如 PowerShell 版本之类的。")
        }));
        assert!(request_messages.iter().any(|message| {
            message.get("role").and_then(Value::as_str) == Some("tool")
                && message.get("tool_call_id").and_then(Value::as_str)
                    == Some("call_915742b663134f368df81c7d")
        }));
        assert!(request_messages.iter().any(|message| {
            message.get("role").and_then(Value::as_str) == Some("assistant")
                && message.get("content").and_then(Value::as_str).is_some_and(|text| text.contains("这是一张你发来的截图"))
        }));
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_skip_empty_latest_user_turn_when_no_media() {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![
                PreparedHistoryMessage {
                    role: "user".to_string(),
                    text: "现在时间是多少？".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: None,
                    reasoning_content: None,
                },
                PreparedHistoryMessage {
                    role: "assistant".to_string(),
                    text: "2026-03-30 00:26（+08:00）".to_string(),
                    extra_text_blocks: Vec::new(),
                    user_time_text: None,
                    images: Vec::new(),
                    audios: Vec::new(),
                    tool_calls: None,
                    tool_call_id: None,
                    reasoning_content: None,
                },
            ],
            latest_user_text: String::new(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let messages = prepared_prompt_to_messages_json(&prepared);
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1].get("role").and_then(Value::as_str), Some("user"));
        assert_eq!(messages[2].get("role").and_then(Value::as_str), Some("assistant"));
        assert!(!messages.iter().any(|message| {
            message.get("role").and_then(Value::as_str) == Some("user")
                && message.get("content").and_then(Value::as_str) == Some(" ")
        }));
    }

    #[test]
    fn build_prompt_should_prefer_conversation_bound_agent_over_passed_agent() {
        let now = now_iso();
        let agent = default_agent();
        let mut wrong_agent = default_agent();
        wrong_agent.id = "another-agent".to_string();
        wrong_agent.name = "另一个人格".to_string();
        let mut assistant = test_text_message("assistant", "我本来是一条助手消息", &now);
        assistant.speaker_agent_id = Some(agent.id.clone());
        assistant.tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "reasoning_content": "先调用工具",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "exec",
                        "arguments": "{\"command\":\"pwsh --version\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "PowerShell 7.5.4"
            }),
        ]);
        let messages = vec![
            test_text_message("user", "上一轮", &now),
            assistant,
            test_text_message("user", "继续", &now),
        ];
        let mut conv = test_active_conversation_with_messages(messages, Some(now));
        conv.agent_id = agent.id.clone();

        let prepared = build_prompt(
            &conv,
            &wrong_agent,
            &[agent.clone(), wrong_agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert!(prepared.history_messages.iter().any(|message| {
            message.role == "assistant"
                && message
                    .tool_calls
                    .as_ref()
                    .map(|calls| !calls.is_empty())
                    .unwrap_or(false)
                && message.reasoning_content.as_deref() == Some("先调用工具")
        }));
        assert!(prepared.history_messages.iter().all(|message| {
            !(message.role == "user" && message.text == "我本来是一条助手消息")
        }));
    }

    #[test]
    fn resolve_conversation_bound_agent_should_error_when_agent_missing() {
        let now = now_iso();
        let agent = default_agent();
        let mut conv = test_active_conversation_with_messages(Vec::new(), Some(now));
        conv.agent_id = "missing-agent".to_string();
        let agents = vec![agent.clone(), default_user_persona()];

        let err = resolve_conversation_bound_agent(&conv, &agents)
            .expect_err("missing bound agent should fail");

        assert!(err.contains("会话绑定智能体不存在或不可用"));
    }

    #[test]
    fn resolve_conversation_bound_agent_should_error_when_agent_missing_without_department() {
        let now = now_iso();
        let agent = default_agent();
        let mut conv = test_active_conversation_with_messages(Vec::new(), Some(now));
        conv.agent_id = "missing-agent".to_string();

        let err = resolve_conversation_bound_agent(
            &conv,
            &[agent, default_user_persona()],
        )
        .expect_err("missing agent and department should fail");

        assert!(err.contains("会话绑定智能体不存在或不可用"));
    }

    #[test]
    fn build_stop_chat_partial_assistant_message_should_keep_final_reasoning_separate_from_tool_round_reasoning(
    ) {
        let message = build_stop_chat_partial_assistant_message(
            "agent-a",
            "终端版本是 PowerShell 7.5.4。",
            "先调用终端工具查看 PowerShell 版本。我已经拿到工具结果，现在直接回答用户终端版本。",
            "",
            &[
                serde_json::json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "reasoning_content": "先调用终端工具查看 PowerShell 版本。",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {
                            "name": "exec",
                            "arguments": "{\"command\":\"pwsh --version\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call_1",
                    "content": "PowerShell 7.5.4"
                }),
            ],
        );

        assert!(message.provider_meta.is_none());
        assert_eq!(
            message
                .tool_call
                .as_ref()
                .and_then(|events| events.first())
                .and_then(|event| event.get("reasoning_content"))
                .and_then(Value::as_str),
            Some("先调用终端工具查看 PowerShell 版本。")
        );
    }

    #[test]
    fn build_stop_chat_partial_assistant_message_should_not_promote_tool_reasoning_when_final_text_missing(
    ) {
        let message = build_stop_chat_partial_assistant_message(
            "agent-a",
            "",
            "第1轮先调用工具",
            "",
            &[
                serde_json::json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "reasoning_content": "第1轮先调用工具",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {
                            "name": "read_file",
                            "arguments": "{\"path\":\"README.md\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call_1",
                    "content": "{\"ok\":true}"
                }),
            ],
        );

        assert!(message.provider_meta.is_none());
        assert_eq!(
            message
                .tool_call
                .as_ref()
                .and_then(|events| events.first())
                .and_then(|event| event.get("reasoning_content"))
                .and_then(Value::as_str),
            Some("第1轮先调用工具")
        );
    }

    #[test]
    fn build_stop_chat_partial_assistant_message_should_keep_reasoning_only_final_turn_when_text_not_arrived_yet(
    ) {
        let message = build_stop_chat_partial_assistant_message(
            "agent-a",
            "",
            "第1轮先调用工具\n\n我已经拿到结果，准备组织最终答复。",
            "",
            &[
                serde_json::json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "reasoning_content": "第1轮先调用工具",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {
                            "name": "read_file",
                            "arguments": "{\"path\":\"README.md\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call_1",
                    "content": "{\"ok\":true}"
                }),
            ],
        );

        assert!(message.provider_meta.is_none());
        match message.parts.first() {
            Some(MessagePart::Text { text, .. }) => assert!(text.is_empty()),
            other => panic!("unexpected message part: {:?}", other),
        }
        assert_eq!(
            message
                .tool_call
                .as_ref()
                .and_then(|events| events.first())
                .and_then(|event| event.get("reasoning_content"))
                .and_then(Value::as_str),
            Some("第1轮先调用工具")
        );
    }

    #[test]
    fn build_prompt_should_prefix_latest_user_text_with_mentions() {
        let now = now_iso();
        let agent = default_agent();
        let mut user_message = test_text_message("user", "请你看看这个方案", &now);
        user_message.provider_meta = Some(serde_json::json!({
            "message_meta": {
                "kind": "user_message",
                "mentions": [
                    {
                        "agentId": "agent-fairy",
                        "agentName": "fairy"
                    },
                    {
                        "agentId": "agent-zhongli",
                        "agentName": "钟离"
                    }
                ]
            }
        }));
        let conv = test_active_conversation_with_messages(vec![user_message], Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.latest_user_text, "@fairy,@钟离\n请你看看这个方案");
    }

    #[test]
    fn prepared_prompt_to_messages_json_should_keep_mention_prefix_for_latest_user() {
        let prepared = PreparedPrompt {
            preamble: "sys".to_string(),
            history_messages: vec![PreparedHistoryMessage {
                role: "assistant".to_string(),
                text: "收到".to_string(),
                extra_text_blocks: Vec::new(),
                user_time_text: None,
                images: Vec::new(),
                audios: Vec::new(),
                tool_calls: None,
                tool_call_id: None,
                reasoning_content: None,
            }],
            latest_user_text: "@fairy,@钟离\n请你看看这个方案".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let messages = prepared_prompt_to_messages_json(&prepared);
        let latest_user = messages
            .last()
            .and_then(Value::as_object)
            .cloned()
            .expect("latest user message should exist");
        assert_eq!(latest_user.get("role").and_then(Value::as_str), Some("user"));
        let content = latest_user
            .get("content")
            .and_then(Value::as_str)
            .or_else(|| {
                latest_user
                    .get("content")
                    .and_then(Value::as_array)
                    .and_then(|items| items.first())
                    .and_then(|item| item.get("text"))
                    .and_then(Value::as_str)
            });
        assert_eq!(content, Some("@fairy,@钟离\n请你看看这个方案"));
    }

    #[test]
    fn build_prompt_should_not_duplicate_compaction_message_into_latest_user_text() {
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            test_text_message("user", "第一轮用户原始消息", &now),
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "[上下文整理]\n触发原因：force_context_usage_90_after_reply\n整理摘要：\n保留关键上下文。".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "message_meta": {
                        "kind": "context_compaction",
                        "scene": "compaction",
                        "reason": "force_context_usage_90_after_reply"
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 1);
        assert!(prepared.history_messages[0].text.contains("[上下文整理]"));
        assert!(prepared.latest_user_text.trim().is_empty());
        assert!(prepared.latest_user_meta_text.trim().is_empty());
        assert_eq!(prepared.history_messages[0].role, "user");
    }

    #[test]
    fn build_prompt_should_only_keep_last_compaction_message_as_boundary() {
        let now = now_iso();
        let agent = default_agent();
        let mut trailing_assistant = test_text_message("assistant", "摘要后的助手消息", &now);
        trailing_assistant.speaker_agent_id = Some(agent.id.clone());
        let messages = vec![
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "[上下文整理]\n旧摘要".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "message_meta": {
                        "kind": "summary_context_seed",
                        "scene": "seed",
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            test_text_message("user", "中间用户消息", &now),
            test_text_message("assistant", "中间助手消息", &now),
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "[上下文整理]\n新摘要".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "message_meta": {
                        "kind": "context_compaction",
                        "scene": "compaction",
                        "reason": "manual"
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            trailing_assistant,
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 2);
        assert!(prepared.history_messages[0].text.contains("新摘要"));
        assert!(!prepared.history_messages[0].text.contains("旧摘要"));
        assert_eq!(prepared.history_messages[1].text, "摘要后的助手消息");
    }

    #[test]
    fn build_prompt_after_compaction_should_not_replay_pre_compaction_checkpoint_tool_history() {
        let now = now_iso();
        let agent = default_agent();
        let checkpoint = build_stop_chat_partial_assistant_message(
            &agent.id,
            "我已经读取完文件，准备继续处理。",
            "先读取文件，再继续总结。",
            "",
            &[
                serde_json::json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "reasoning_content": "先读取文件",
                    "tool_calls": [{
                        "id": "call_read",
                        "type": "function",
                        "function": {
                            "name": "read_file",
                            "arguments": "{\"path\":\"README.md\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call_read",
                    "content": "README 内容"
                }),
            ],
        );
        let compaction = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "user".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "[上下文整理]\n整理摘要：已读取 README，接下来继续处理。".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "message_meta": {
                    "kind": "context_compaction",
                    "scene": "compaction",
                    "reason": "organize_context"
                }
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        };
        let messages = vec![
            test_text_message("user", "请读取 README 并继续处理", &now),
            checkpoint,
            compaction,
            test_text_message("user", "继续", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.latest_user_text, "继续");
        assert_eq!(prepared.history_messages.len(), 1);
        assert!(prepared.history_messages[0].text.contains("已读取 README"));
        assert!(
            prepared
                .history_messages
                .iter()
                .all(|message| message.tool_calls.is_none())
        );
        assert!(
            prepared
                .history_messages
                .iter()
                .all(|message| !message.text.contains("README 内容"))
        );
    }

    #[test]
    fn build_prompt_should_resolve_latest_user_from_trimmed_context_window() {
        let now = now_iso();
        let agent = default_agent();
        let mut trailing_assistant = test_text_message("assistant", "收到，我继续处理", &now);
        trailing_assistant.speaker_agent_id = Some(agent.id.clone());
        let messages = vec![
            test_text_message("user", "这是很久之前的超长历史消息，不应再参与本轮提示词", &now),
            test_text_message("assistant", "这是旧助手回复", &now),
            ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
                parts: vec![MessagePart::Text {
                    text: "[上下文整理]\n只保留最近有效上下文".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: Some(serde_json::json!({
                    "message_meta": {
                        "kind": "context_compaction",
                        "scene": "compaction",
                        "reason": "manual"
                    }
                })),
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            },
            trailing_assistant,
            test_text_message("user", "这是压缩后的最新用户消息", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.latest_user_text, "这是压缩后的最新用户消息");
        assert_eq!(prepared.history_messages.len(), 2);
        assert!(
            prepared.history_messages[0]
                .text
                .contains("只保留最近有效上下文")
        );
        assert_eq!(prepared.history_messages[1].text, "收到，我继续处理");
        assert!(
            prepared
                .history_messages
                .iter()
                .all(|message| !message.text.contains("很久之前的超长历史消息"))
        );
    }

    #[test]
    fn build_prompt_should_not_treat_normal_message_with_compaction_phrase_as_compaction_boundary() {
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            test_text_message("user", "第一轮用户原始消息", &now),
            test_text_message("assistant", "第一轮助手回复", &now),
            test_text_message(
                "user",
                "plan 写入 markdown，是为了防止上下文压缩之后，计划被压缩掉了的设计。",
                &now,
            ),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 2);
        assert_eq!(prepared.history_messages[0].text, "第一轮用户原始消息");
        assert_eq!(prepared.history_messages[1].text, "第一轮助手回复");
        assert!(prepared
            .latest_user_text
            .contains("防止上下文压缩之后"));
    }

    #[test]
    fn build_prompt_should_not_treat_prefix_only_message_without_meta_as_compaction_boundary() {
        let now = now_iso();
        let agent = default_agent();
        let messages = vec![
            test_text_message("user", "第一轮用户原始消息", &now),
            test_text_message("assistant", "第一轮助手回复", &now),
            test_text_message("user", "[上下文整理]\n这只是普通文本，不是系统压缩消息。", &now),
        ];
        let conv = test_active_conversation_with_messages(messages, Some(now));

        let prepared = build_prompt(
            &conv,
            &agent,
            &[agent.clone(), default_user_persona()],
            "用户",
            "我是...",
            "zh-CN",
            None,
            None,
            None,
        );

        assert_eq!(prepared.history_messages.len(), 2);
        assert!(prepared.latest_user_text.contains("这只是普通文本"));
    }

    #[test]
    fn build_remote_im_activation_runtime_block_should_warn_multiple_sources_no_auto_send() {
        let sources = vec![
            RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: "remote-im-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                remote_contact_type: "private".to_string(),
                remote_contact_id: "contact-a".to_string(),
                remote_contact_name: "张三".to_string(),
            },
            RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: "remote-im-b".to_string(),
                platform: RemoteImPlatform::Dingtalk,
                remote_contact_type: "private".to_string(),
                remote_contact_id: "contact-b".to_string(),
                remote_contact_name: "李四".to_string(),
            },
        ];

        let block =
            build_remote_im_activation_runtime_block(&sources, "zh-CN").expect("runtime block");

        assert!(block.contains("多个远程 IM 来源共同激活"));
        assert!(block.contains("系统不会自动外发本轮最终回复"));
        assert!(block.contains("channel_id=remote-im-a"));
        assert!(block.contains("channel_id=remote-im-b"));
    }

    #[test]
    fn resolve_remote_im_auto_send_target_should_only_auto_send_single_source() {
        let single_source = RemoteImActivationSource {
            qq_board_id: None,
            qq_message_id: None,
            qq_conversation_id: None,
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
        };
        let single_target = resolve_remote_im_auto_send_target(
            "你好，这里是最终回复。",
            &[single_source.clone()],
            true,
        )
        .expect("single target");
        assert_eq!(single_target, Some(single_source.clone()));
        assert_eq!(
            resolve_remote_im_auto_send_target(
                "你好，这里是最终回复。",
                &[single_source.clone()],
                false,
            )
            .expect("non delegate target"),
            None,
        );

        let multiple_sources = resolve_remote_im_auto_send_target(
            "你好，这里是最终回复。",
            &[
                single_source,
                RemoteImActivationSource {
                    qq_board_id: None,
                    qq_message_id: None,
                    qq_conversation_id: None,
                    channel_id: "remote-im-b".to_string(),
                    platform: RemoteImPlatform::Dingtalk,
                    remote_contact_type: "private".to_string(),
                    remote_contact_id: "contact-b".to_string(),
                    remote_contact_name: "李四".to_string(),
                },
            ],
            true,
        )
        .expect("multiple sources should skip auto send");
        assert!(multiple_sources.is_none());
    }

    #[test]
    fn resolve_bound_remote_im_activation_source_should_only_bind_single_source() {
        let single_source = RemoteImActivationSource {
            qq_board_id: None,
            qq_message_id: None,
            qq_conversation_id: None,
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
        };

        assert_eq!(
            resolve_bound_remote_im_activation_source(std::slice::from_ref(&single_source)),
            Some(single_source.clone())
        );
        assert!(resolve_bound_remote_im_activation_source(&[]).is_none());
        assert!(resolve_bound_remote_im_activation_source(&[
            single_source,
            RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: "remote-im-b".to_string(),
                platform: RemoteImPlatform::Dingtalk,
                remote_contact_type: "private".to_string(),
                remote_contact_id: "contact-b".to_string(),
                remote_contact_name: "李四".to_string(),
            }
        ])
        .is_none());
    }

    #[test]
    fn qq_official_guild_routes_only_unambiguous_board_and_uses_own_interface() {
        let event = |board: &str| {
            let time = now_iso();
            let mut msg = test_text_message("user", "测试", &time);
            msg.provider_meta = Some(serde_json::json!({"guildId":"123", "channelId":board}));
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(), conversation_id: "guild-test".into(),
                created_at: time, created_at_ms: now_unix_ms(), source: ChatEventSource::RemoteIm,
                queue_mode: ChatQueueMode::Normal, held: false, messages: vec![msg],
                activate_assistant: true, assistant_message_id: None,
                session_info: ChatSessionInfo { agent_id: DEFAULT_AGENT_ID.into() }, runtime_context: None,
                sender_info: Some(RemoteImMessageSource {
                    channel_id: "bot-a".into(), platform: RemoteImPlatform::QqOfficial,
                    im_name: "QQ".into(), remote_contact_type: "guild".into(),
                    remote_contact_id: "123".into(), remote_contact_name: "测试频道".into(),
                    sender_id: "789".into(), sender_name: "测试成员".into(),
                    sender_avatar_url: None, platform_message_id: None,
                }),
            }
        };
        let sources = |a, b| collect_remote_im_sources_matching(&[event(a), event(b)], &[true,true], |_| true);
        let single = resolve_bound_remote_im_activation_source(&sources("11", "11")).unwrap();
        assert_eq!(single.qq_board_id.as_deref(), Some("11"));
        assert_eq!(single.remote_contact_id, "123");
        assert!(resolve_bound_remote_im_activation_source(&sources("11", "22")).is_none());
        let prompt = build_human_interface_environment_block(Some("guild"), false);
        assert!(prompt.contains("<interface>") && prompt.contains("qq_channel"));
        for other in [Some("private"), Some("group"), None] {
            assert!(!build_human_interface_environment_block(other, false).contains("qq_channel"));
        }
    }

    #[test]
    fn collect_remote_im_sources_matching_should_dedup_same_contact_and_ignore_inactive_events() {
        let created_at = now_iso();
        let remote_sender_a = RemoteImMessageSource {
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
            sender_id: "contact-a".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
        };
        let remote_sender_b = RemoteImMessageSource {
            channel_id: "remote-im-b".to_string(),
            platform: RemoteImPlatform::Dingtalk,
            im_name: "钉钉".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-b".to_string(),
            remote_contact_name: "李四".to_string(),
            sender_id: "contact-b".to_string(),
            sender_name: "李四".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
        };
        let events = vec![
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(),
                conversation_id: "conversation-a".to_string(),
                created_at: created_at.clone(),
                created_at_ms: now_unix_ms(),
                source: ChatEventSource::RemoteIm,
                queue_mode: ChatQueueMode::Normal,
                held: false,
                messages: vec![test_text_message("user", "来自张三的第一条消息", &created_at)],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: None,
                sender_info: Some(remote_sender_a.clone()),
            },
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(),
                conversation_id: "conversation-a".to_string(),
                created_at: created_at.clone(),
                created_at_ms: now_unix_ms(),
                source: ChatEventSource::RemoteIm,
                queue_mode: ChatQueueMode::Normal,
                held: false,
                messages: vec![test_text_message("user", "来自张三的第二条消息", &created_at)],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: None,
                sender_info: Some(remote_sender_a),
            },
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(),
                conversation_id: "conversation-a".to_string(),
                created_at: created_at.clone(),
                created_at_ms: now_unix_ms(),
                source: ChatEventSource::RemoteIm,
                queue_mode: ChatQueueMode::Normal,
                held: false,
                messages: vec![test_text_message("user", "来自李四的消息", &created_at)],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: None,
                sender_info: Some(remote_sender_b),
            },
            ChatPendingEvent {
                id: Uuid::new_v4().to_string(),
                conversation_id: "conversation-a".to_string(),
                created_at,
                created_at_ms: now_unix_ms(),
                source: ChatEventSource::User,
                queue_mode: ChatQueueMode::Normal,
                held: false,
                messages: vec![test_text_message("user", "普通用户消息", &now_iso())],
                activate_assistant: true,
                assistant_message_id: None,
                session_info: ChatSessionInfo {
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                },
                runtime_context: None,
                sender_info: None,
            },
        ];

        let sources =
            collect_remote_im_sources_matching(&events, &[true, true, false, true], |_| true);

        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].channel_id, "remote-im-a");
        assert_eq!(sources[0].remote_contact_id, "contact-a");

        let all_sources =
            collect_remote_im_sources_matching(&events, &[true, true, true, true], |_| true);
        assert_eq!(all_sources.len(), 2);
        assert_eq!(all_sources[0].channel_id, "remote-im-a");
        assert_eq!(all_sources[1].channel_id, "remote-im-b");
    }

    #[test]
    fn remote_im_event_requires_reply_delegate_should_only_match_group_messages() {
        let created_at = now_iso();
        let mut private_event = test_pending_event("conversation-a");
        private_event.source = ChatEventSource::RemoteIm;
        private_event.created_at = created_at.clone();
        private_event.sender_info = Some(RemoteImMessageSource {
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
            sender_id: "contact-a".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
        });
        let mut group_event = private_event.clone();
        group_event.sender_info.as_mut().expect("测试消息来源存在").remote_contact_type = "group".to_string();

        assert!(!remote_im_event_requires_reply_delegate(&private_event));
        assert!(remote_im_event_requires_reply_delegate(&group_event));
        assert!(!remote_im_event_should_observe_after_persistence(&group_event, false));
        assert!(remote_im_event_should_observe_after_persistence(&group_event, true));
    }

    #[test]
    fn filter_remote_im_follow_up_sources_should_wait_for_pending_queue_message() {
        let state = test_chat_runtime_state();
        let created_at = now_iso();
        let remote_sender = RemoteImMessageSource {
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            im_name: "QQ".to_string(),
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
            sender_id: "contact-a".to_string(),
            sender_name: "张三".to_string(),
            sender_avatar_url: None,
            platform_message_id: None,
        };
        let source = remote_im_activation_source_from_sender(&remote_sender);
        let event = ChatPendingEvent {
            id: Uuid::new_v4().to_string(),
            conversation_id: "conversation-a".to_string(),
            created_at: created_at.clone(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::RemoteIm,
            queue_mode: ChatQueueMode::Normal,
            held: false,
            messages: vec![test_text_message("user", "忙碌期间来的新消息", &created_at)],
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            runtime_context: None,
            sender_info: Some(remote_sender),
        };
        {
            let mut slots = state
                .conversation_runtime_slots
                .lock()
                .expect("lock runtime slots");
            let slot = conversation_slot_mut(&mut slots, "conversation-a");
            slot.pending_queue.push_back(event);
        }

        assert!(remote_im_source_has_pending_queue_event(
            &state,
            "conversation-a",
            &source,
        ));
        let filtered = filter_remote_im_follow_up_sources_for_pending_queue(
            &state,
            "conversation-a",
            vec![source],
        );
        assert!(filtered.is_empty());
    }

    fn seed_remote_im_auto_send_test_state(
        channel_credentials: Value,
    ) -> (AppState, RemoteImActivationSource, String, String, String) {
        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "remote-im-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: channel_credentials,
            receive_files: true,
            ..Default::default()
        });
        write_config(&state.config_path, &config).expect("write config");

        let conversation_id = "conversation-a".to_string();
        let assistant_message_id = Uuid::new_v4().to_string();
        let assistant_text = "这里是自动发送回复".to_string();
        let created_at = now_iso();

        let mut conversation = test_chat_conversation(&conversation_id, "active", &created_at);
        conversation.messages.push(ChatMessage {
            id: assistant_message_id.clone(),
            role: "assistant".to_string(),
            created_at: created_at.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: assistant_text.clone(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "remoteImDecision": {
                    "action": "send_async",
                    "processingMode": "continuous",
                    "conversationKind": "standard_conversation",
                    "activationSourceCount": 1,
                    "error": ""
                }
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });

        let mut data = AppData::default();
        data.conversations.push(conversation);
        let contact = RemoteImContact {
            id: "contact-record-a".to_string(),
            channel_id: "remote-im-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-a".to_string(),
            remote_contact_name: "张三".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: Some(conversation_id.clone()),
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
        state_write_app_data_cached(&state, &data).expect("write app data");

        (
            state,
            RemoteImActivationSource {
                qq_board_id: None,
                qq_message_id: None,
                qq_conversation_id: None,
                channel_id: "remote-im-a".to_string(),
                platform: RemoteImPlatform::OnebotV11,
                remote_contact_type: "private".to_string(),
                remote_contact_id: "contact-a".to_string(),
                remote_contact_name: "张三".to_string(),
            },
            conversation_id,
            assistant_message_id,
            assistant_text,
        )
    }

    #[test]
    fn contact_send_files_should_fall_back_to_persisted_contact_binding() {
        let (state, _source, conversation_id, _assistant_message_id, _assistant_text) =
            seed_remote_im_auto_send_test_state(serde_json::json!({ "mockSend": true }));
        let activation_sources =
            get_conversation_remote_im_activation_sources(&state, &conversation_id)
                .expect("read activation sources");
        assert!(activation_sources.is_empty());

        let session_id = format!("agent-a::{conversation_id}::remote_reply_delegate:delegate-a");
        let RemoteImToolTarget { contact, .. } = remote_im_bound_contact_context_from_runtime(&state, &session_id)
            .expect("persisted contact binding should resolve contact file target");

        assert_eq!(contact.id, "contact-record-a");
        assert_eq!(contact.remote_contact_id, "contact-a");
    }

    // 逐轮外发不带 assistant 消息（正文产出点直接发出），`:表情名:` 能否解析完全依赖这个人格兜底：
    // 取到空串时表情库是「空库」，整串 `:得意::坏笑:` 会原样发给对方。
    #[test]
    fn remote_im_outbound_speaker_agent_id_should_fall_back_to_bound_conversation_agent() {
        let (state, activation_source, _conversation_id, _assistant_message_id, _assistant_text) =
            seed_remote_im_auto_send_test_state(serde_json::json!({ "mockSend": true }));
        let contact = state_service_find_remote_im_contact_by_identity(
            &state,
            &activation_source.channel_id,
            &activation_source.remote_contact_type,
            &activation_source.remote_contact_id,
        )
        .expect("find contact")
        .expect("contact exists");

        assert_eq!(
            remote_im_outbound_speaker_agent_id(&state, &contact, None).as_deref(),
            Some(DEFAULT_AGENT_ID),
            "取不到说话人时必须退回联系人会话的人格，否则表情库为空、表情原样外发"
        );
    }

    #[test]
    fn remote_im_group_auto_send_should_charge_energy_even_when_send_fails() {
        let (state, mut activation_source, conversation_id, assistant_message_id, assistant_text) =
            seed_remote_im_auto_send_test_state(serde_json::json!({
                "mockSendError": "mock delivery timeout"
            }));
        activation_source.remote_contact_type = "group".to_string();
        let mut contact = state_service_get_remote_im_contact(&state, "contact-record-a")
            .expect("read contact")
            .expect("contact");
        contact.remote_contact_type = "group".to_string();
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");
        state_service_set_remote_im_contact_checkpoint(
            &state,
            &RemoteImContactCheckpoint {
                contact_id: contact.id.clone(),
                energy: Some(10.0),
                energy_updated_at: Some(now_iso()),
                ..RemoteImContactCheckpoint::default()
            },
        )
        .expect("write contact energy");
        let assistant_message = state_read_conversation_cached(&state, &conversation_id)
            .expect("read conversation")
            .messages
            .iter()
            .find(|message| message.id == assistant_message_id)
            .cloned()
            .expect("assistant message");

        let err = test_runtime()
            .block_on(remote_im_auto_send_assistant_reply_to_source(
                &state,
                &activation_source,
                &assistant_text,
                Some(&assistant_message),
            ))
            .expect_err("外发失败必须如实返回错误");
        assert!(err.contains("mock delivery timeout"), "actual={err}");

        // 外发即扣能量：发送失败也照扣；外发不再写任何发送标记。
        let checkpoint = state_service_get_remote_im_contact_checkpoint(&state, &contact.id)
            .expect("read checkpoint")
            .expect("checkpoint");
        let energy = checkpoint.energy.expect("energy recorded");
        assert!(energy < 10.0, "外发失败也必须扣能量，actual={energy}");
        assert!(checkpoint.group_reply_delivery.is_none());
        assert_eq!(checkpoint.last_success_reply_at, None);
    }

    /// 决策初次写入：远程联系人会话跑完一轮落盘后，assistant 消息必须带上应答决策。
    ///
    /// 这条位置（`core_send_inner.rs` 组装 provider_meta 处）是活代码，也有活读者
    /// `remote_im_message_has_reply_decision`（`remote_im_auto_send.rs`），却一度零覆盖：
    /// 唯一断言它的用例跟着旧决策链一起被删掉了。这里只钉消费方看得懂的东西——
    /// `action` 必须落在消费方认的取值域内，不断言字段集合，免得把实现细节焊死。
    #[test]
    fn remote_im_contact_round_should_write_reply_decision_on_assistant_message() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(remote_im_contact_round_should_write_reply_decision_inner)
            .expect("spawn reply decision test thread")
            .join()
            .expect("reply decision test thread panicked");
    }

    fn remote_im_contact_round_should_write_reply_decision_inner() {
        use httpmock::prelude::*;

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-reply-decision";
        let server = MockServer::start();
        let mut api = test_model_api_config("mock::gpt-4o-mini");
        api.base_url = format!("{}/v1", server.base_url());
        let mut config = test_model_config(vec![api], "mock::gpt-4o-mini");
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "remote-im-decision".to_string(),
            name: "决策测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({ "mockSend": true }),
            receive_files: false,
            ..Default::default()
        });
        state_write_config_cached(&state, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        persist_session_with_model(
            &state,
            conversation_id,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "mock::gpt-4o-mini",
        );

        let contact = RemoteImContact {
            id: "contact-reply-decision".to_string(),
            channel_id: "remote-im-decision".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "contact-reply-decision".to_string(),
            remote_contact_name: "张三".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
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
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{
                    "index": 0,
                    "delta": {"role": "assistant", "content": "已收到，这就处理。"},
                    "finish_reason": null
                }]
            }),
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 4, "total_tokens": 9}
            }),
        );
        let round_mock = server.mock(|when, then| {
            when.method(POST).path("/v1/chat/completions");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(body);
        });

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("remote_im_message", "remote_im_inspection");
        runtime_context.request_id = Some("req-reply-decision".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));
        assert_eq!(
            outcome.as_ref().ok(),
            Some(&true),
            "远程联系人会话必须真的跑完一轮，结果={outcome:?}"
        );
        assert_eq!(round_mock.calls(), 1, "模型请求必须真的发出过一次");

        let messages = state_read_conversation_cached(&state, conversation_id)
            .expect("read conversation")
            .messages;
        let assistant = messages
            .iter()
            .rev()
            .find(|message| message.role.trim() == "assistant")
            .expect("本轮必须落盘一条 assistant 消息");
        let action = assistant
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("remoteImDecision"))
            .and_then(|decision| decision.get("action"))
            .and_then(Value::as_str);
        assert!(
            matches!(action, Some("send_async") | Some("reply_async")),
            "远程联系人会话落盘后必须带应答决策，实际 action={action:?}，消息={assistant:?}"
        );
        assert!(
            remote_im_message_has_reply_decision(assistant),
            "消费方必须能从这条消息上读出应答决策，消息={assistant:?}"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[test]
    fn compaction_decision_should_force_when_usage_reaches_90pct() {
        let d = decide_compaction_before_model_request(900, 1000, true);
        assert!(d.should_compact);
        assert!(d.forced);
        assert!(d.usage_ratio >= 0.90);
        assert_eq!(d.reason, "force_context_usage_90");
    }

    #[test]
    fn compaction_decision_should_not_compact_at_30pct() {
        let d = decide_compaction_before_model_request(300, 1000, true);
        assert!(!d.should_compact);
        assert!(!d.forced);
        assert!(d.usage_ratio >= 0.30);
        assert_eq!(d.reason, "context_usage_below_force_threshold");
    }

    #[test]
    fn compaction_decision_should_not_compact_when_usage_below_force_threshold() {
        let d = decide_compaction_before_model_request(299, 1000, true);
        assert!(!d.should_compact);
        assert!(!d.forced);
        assert!(d.usage_ratio < 0.30);
        assert_eq!(d.reason, "context_usage_below_force_threshold");
    }

    #[test]
    fn compaction_decision_should_use_prepared_prompt_usage_before_model_request() {
        let d = decide_compaction_before_model_request(185_000, 200_000, true);
        assert!(d.should_compact);
        assert!(d.forced);
        assert!(d.usage_ratio >= 0.90);
    }

    #[test]
    fn compaction_decision_should_prefer_cached_effective_prompt_tokens() {
        let (decision, source) =
            decide_compaction_before_send_with_fallback(900, 0.10, Some(100), 1000, true);
        assert_eq!(source, "cached_effective_prompt_tokens");
        assert!(decision.should_compact);
        assert!(decision.forced);
        assert!(decision.usage_ratio >= 0.90);
    }

    #[test]
    fn compaction_decision_should_fallback_to_estimate_only_when_cache_missing() {
        let (decision, source) =
            decide_compaction_before_send_with_fallback(0, 0.0, Some(800), 1000, true);
        assert_eq!(source, "estimated_prompt_tokens");
        assert!(!decision.should_compact);
        assert!(!decision.forced);
        assert!(decision.usage_ratio >= 0.80);
    }

    #[test]
    fn compaction_decision_should_force_at_90pct_when_estimate_is_used() {
        let (decision, source) =
            decide_compaction_before_send_with_fallback(0, 0.0, Some(900), 1000, true);
        assert_eq!(source, "estimated_prompt_tokens");
        assert!(decision.should_compact);
        assert!(decision.forced);
        assert_eq!(decision.reason, "force_context_usage_90");
    }

    #[test]
    fn latest_real_prompt_usage_should_prefer_latest_assistant_message_provider_meta() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-1".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "这是最近一条助手消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "effectivePromptTokens": 640,
                "contextUsageRatio": 0.64,
                "contextUsagePercent": 64
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        let usage = conversation_prompt_service()
            .latest_real_prompt_usage(&conversation, &ApiConfig::default())
            .expect("latest real prompt usage");

        assert_eq!(usage.source, "assistant_message_effective_prompt_tokens");
        assert_eq!(usage.effective_prompt_tokens, 640);
        assert!((usage.usage_ratio - 0.64).abs() < f64::EPSILON);
        assert!(usage.estimated_prompt_tokens.is_none());

        let prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: String::new(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let resolved = conversation_prompt_service().resolve_prompt_usage(
            &prepared,
            &ApiConfig::default(),
            &[],
            &conversation,
        );
        assert_eq!(resolved, usage);
    }

    #[test]
    fn latest_real_prompt_usage_should_read_compatible_prompt_usage_fields() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-1".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "兼容字段".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "providerPromptTokens": 250,
                "contextUsagePercent": 30
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        let mut api = ApiConfig::default();
        api.context_window_tokens = 1000;

        let usage = conversation_prompt_service()
            .latest_real_prompt_usage(&conversation, &api)
            .expect("latest real prompt usage");

        assert_eq!(usage.source, "assistant_message_provider_prompt_tokens");
        assert_eq!(usage.effective_prompt_tokens, 250);
        assert!((usage.usage_ratio - 0.3).abs() < f64::EPSILON);
        assert!(usage.estimated_prompt_tokens.is_none());
    }

    #[test]
    fn latest_real_prompt_usage_should_not_cross_context_compaction_boundary() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-before-compaction".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "压缩前的一条助手消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "effectivePromptTokens": 640,
                "contextUsageRatio": 0.64,
                "contextUsagePercent": 64
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        conversation.messages.push(ChatMessage {
            id: "compaction-boundary".to_string(),
            role: "user".to_string(),
            created_at: now.clone(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "上下文整理".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "message_meta": {
                    "kind": "context_compaction"
                }
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        conversation.messages.push(ChatMessage {
            id: "user-after-compaction".to_string(),
            role: "user".to_string(),
            created_at: now.clone(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "压缩后的用户消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });

        let usage =
            conversation_prompt_service().latest_real_prompt_usage(&conversation, &ApiConfig::default());
        assert!(usage.is_none());
    }

    #[test]
    fn resolve_prompt_usage_should_ignore_conversation_last_fields_without_assistant_meta() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-1".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "这是最近一条没有 provider meta 的助手消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        let prepared = PreparedPrompt {
            preamble: "系统提示词".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "用户消息".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let usage = conversation_prompt_service().resolve_prompt_usage(
            &prepared,
            &ApiConfig::default(),
            &[],
            &conversation,
        );

        assert_eq!(usage.source, "estimated_prompt_tokens");
        assert!(usage.estimated_prompt_tokens.is_some());
        assert!(usage.effective_prompt_tokens > 0);
        assert!(usage.usage_ratio > 0.0);
    }

    /// 工具开销按整份工具定义统计：挂上工具估算必须变大，多一条异名工具必须再变大。
    /// 去重不在估算这层做——装配的 `resolve_legal_runtime_tools` 已按 name 收口。
    #[test]
    fn resolve_prompt_usage_should_count_whole_tool_definition_block() {
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-main", "active", &now);
        let prepared = PreparedPrompt {
            preamble: "系统提示词".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "用户消息".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let api = ApiConfig::default();
        let read_file = ProviderToolDefinition {
            name: "read_file".to_string(),
            description: "读取本地文件的完整内容".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"path": {"type": "string", "description": "文件的绝对路径"}},
                "required": ["path"],
            }),
        };
        let write_file = ProviderToolDefinition {
            name: "write_file".to_string(),
            description: "把内容写入本地文件".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文件的绝对路径"},
                    "content": {"type": "string", "description": "要写入的完整内容"},
                },
                "required": ["path", "content"],
            }),
        };

        let estimate = |tools: &[ProviderToolDefinition]| {
            let usage =
                conversation_prompt_service().resolve_prompt_usage(&prepared, &api, tools, &conversation);
            assert_eq!(usage.source, "estimated_prompt_tokens");
            usage.effective_prompt_tokens
        };

        let without_tools = estimate(&[]);
        let with_one_tool = estimate(&[read_file.clone()]);
        let with_two_tools = estimate(&[read_file.clone(), write_file.clone()]);

        assert!(
            with_one_tool > without_tools + 20,
            "挂上一条工具定义后估算必须明显变大：空工具={without_tools} 一条工具={with_one_tool}"
        );
        assert!(
            with_two_tools > with_one_tool,
            "异名工具应各记一份：一条工具={with_one_tool} 两条工具={with_two_tools}"
        );
    }

    #[test]
    fn latest_real_prompt_usage_should_read_last_valid_usage_from_tool_events() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-1".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "最新一组消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: Some(vec![
                serde_json::json!({
                    "role": "assistant",
                    "tool_calls": [],
                    "u": [1200, 40, 0, 0],
                }),
                serde_json::json!({"role": "tool", "tool_call_id": "a"}),
                serde_json::json!({
                    "role": "assistant",
                    "tool_calls": [],
                    "u": [3200, 55, 0, 0],
                }),
            ]),
            mcp_call: None,
        meme_annotations: None,
        });
        let mut api = ApiConfig::default();
        api.context_window_tokens = 10000;

        let usage = conversation_prompt_service()
            .latest_real_prompt_usage(&conversation, &api)
            .expect("tool event usage");

        assert_eq!(usage.source, "assistant_tool_event_prompt_tokens");
        assert_eq!(usage.effective_prompt_tokens, 3200, "倒序取最后一个带真实用量的事件");
        assert!((usage.usage_ratio - 0.32).abs() < f64::EPSILON);
        assert!(usage.estimated_prompt_tokens.is_none());
    }

    #[test]
    fn latest_real_prompt_usage_should_not_fall_back_to_older_messages_when_latest_group_has_no_usage() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-older-with-usage".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "更早的一条带真实用量消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "providerPromptTokens": 999,
                "contextUsagePercent": 50
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        conversation.messages.push(ChatMessage {
            id: "assistant-latest-no-usage".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "最新一组整组没有真实用量".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });

        let usage =
            conversation_prompt_service().latest_real_prompt_usage(&conversation, &ApiConfig::default());
        assert!(usage.is_none(), "最新一组没有用量时不往前翻更早的消息");
    }

    /// 分项都在、总量空缺的那一种落盘形态：判定必须还能拿到真实总量。
    ///
    /// 少了这级回填，判定只能退回本地估算（同一时刻约 12.5 万），占用比掉到一半以下，
    /// 上下文已经越过窗口也不会触发压缩。
    #[test]
    fn latest_real_prompt_usage_should_rebuild_total_from_context_breakdown() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-breakdown-only".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "只有上下文拆分、没有总用量的收口消息".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "contextBreakdown": {
                    "systemTokens": 19_700,
                    "toolsTokens": 18_100,
                    "messageTokens": 230_400
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        });
        let mut api = ApiConfig::default();
        api.context_window_tokens = 256_000;

        let usage = conversation_prompt_service()
            .latest_real_prompt_usage(&conversation, &api)
            .expect("拆分在，就必须还原得出真实总量");
        assert_eq!(usage.source, "assistant_message_context_breakdown");
        assert_eq!(usage.effective_prompt_tokens, 268_200);
        assert!(usage.estimated_prompt_tokens.is_none());

        let (decision, _) = decide_compaction_before_send_from_usage(&usage, true, false);
        assert!(decision.should_compact, "268.2K / 256K 必须触发压缩");
        assert!(decision.forced);
        assert_eq!(decision.reason, "force_context_usage_90");
    }

    #[test]
    fn runtime_trusted_prompt_usage_should_be_reused_during_dispatch() {
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-main", "active", &now);
        conversation.messages.push(ChatMessage {
            id: "assistant-1".to_string(),
            role: "assistant".to_string(),
            created_at: now.clone(),
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "最近一次真实返回".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "effectivePromptTokens": 640,
                "contextUsageRatio": 0.64,
                "contextUsagePercent": 64
            })),
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        });
        let prepared = PreparedPrompt {
            preamble: "系统提示词".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "用户消息".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let mut runtime_context = RuntimeContext::default();
        let primed = conversation_prompt_service().prime_runtime_trusted_prompt_usage(
            &mut runtime_context,
            &conversation,
            &prepared,
            &ApiConfig::default(),
            &[],
        );
        assert_eq!(primed.source, "assistant_message_effective_prompt_tokens");

        assert!(runtime_context.trusted_prompt_usage.is_some());

        let reused = conversation_prompt_service().prime_runtime_trusted_prompt_usage(
            &mut runtime_context,
            &conversation,
            &prepared,
            &ApiConfig::default(),
            &[],
        );
        assert_eq!(reused.source, "trusted_prompt_usage");
        assert_eq!(reused.effective_prompt_tokens, 640);
        assert!(reused.estimated_prompt_tokens.is_none());
    }

    #[test]
    fn shared_trusted_prompt_usage_should_refresh_after_provider_response() {
        let prepared = PreparedPrompt {
            preamble: "系统提示词".to_string(),
            history_messages: Vec::new(),
            latest_user_text: "用户消息".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let trusted = std::sync::Mutex::new(None::<TrustedPromptUsage>);

        conversation_prompt_service().refresh_shared_trusted_prompt_usage(
            &trusted,
            Some(640),
            &ApiConfig::default(),
        );
        let first = conversation_prompt_service().resolve_shared_trusted_prompt_usage_or_estimate(
            &trusted,
            &prepared,
            &ApiConfig::default(),
            &[],
        );
        assert_eq!(first.source, "trusted_prompt_usage");
        assert_eq!(first.effective_prompt_tokens, 640);
        assert!(first.estimated_prompt_tokens.is_none());

        let second = conversation_prompt_service().resolve_shared_trusted_prompt_usage_or_estimate(
            &trusted,
            &prepared,
            &ApiConfig::default(),
            &[],
        );
        assert_eq!(second.source, "trusted_prompt_usage");
        assert_eq!(second.effective_prompt_tokens, 640);
        assert!(second.estimated_prompt_tokens.is_none());

        conversation_prompt_service().refresh_shared_trusted_prompt_usage(
            &trusted,
            None,
            &ApiConfig::default(),
        );
        let after_missing_provider_usage = conversation_prompt_service()
            .resolve_shared_trusted_prompt_usage_or_estimate(
                &trusted,
                &prepared,
                &ApiConfig::default(),
                &[],
            );
        assert_eq!(after_missing_provider_usage.source, "trusted_prompt_usage");
        assert_eq!(after_missing_provider_usage.effective_prompt_tokens, 640);
    }

    #[test]
    fn decide_compaction_before_send_from_usage_should_force_at_90pct() {
        let usage = PromptUsageResolution {
            effective_prompt_tokens: 243_000,
            usage_ratio: 0.9,
            estimated_prompt_tokens: None,
            source: "trusted_prompt_usage",
        };

        let (decision, source) =
            decide_compaction_before_send_from_usage(&usage, true, false);

        assert_eq!(source, "trusted_prompt_usage");
        assert!(decision.should_compact);
        assert!(decision.forced);
        assert_eq!(decision.reason, "force_context_usage_90");
    }

    // ==================== 状态 5 续调前的用量口径：base + 工具结果增量 ====================

    fn tool_continue_prepared(preamble: &str, latest_user: &str) -> PreparedPrompt {
        PreparedPrompt {
            preamble: preamble.to_string(),
            history_messages: Vec::new(),
            latest_user_text: latest_user.to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        }
    }

    /// 一组「assistant 发起工具调用 + 若干工具结果」的转写事件。
    fn tool_continue_history(contents: &[&str]) -> Vec<Value> {
        let tool_calls = contents
            .iter()
            .enumerate()
            .map(|(index, _)| serde_json::json!({ "id": format!("call-{index}") }))
            .collect::<Vec<_>>();
        let mut events = vec![serde_json::json!({
            "role": "assistant",
            "tool_calls": tool_calls
        })];
        for (index, content) in contents.iter().enumerate() {
            events.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": format!("call-{index}"),
                "content": content
            }));
        }
        events
    }

    fn trusted_usage(tokens: u64, ratio: f64) -> TrustedPromptUsage {
        TrustedPromptUsage {
            effective_prompt_tokens: tokens,
            context_usage_ratio: ratio,
            estimated: false,
        }
    }

    /// 槽有值 + 本轮有工具结果 → 合计 = base + 增量（数字逐个断言）。
    #[test]
    fn tool_continue_usage_should_add_delta_when_base_from_shared_slot() {
        let prepared = tool_continue_prepared("系统提示词", "用户消息");
        let mut api = ApiConfig::default();
        api.context_window_tokens = 200_000;
        let trusted = std::sync::Mutex::new(Some(trusted_usage(40_000, 0.2)));
        let content = "工具返回的一大段内容".repeat(100);
        let history = tool_continue_history(&[content.as_str()]);

        let (base, usage, delta, from_shared_slot) =
            resolve_tool_continue_prompt_usage(&trusted, &prepared, &api, &[], &history);

        let expected_delta = estimated_tokens_for_text(&content).ceil() as u64;
        assert!(from_shared_slot, "槽有值时 base 必须来自共享槽");
        assert_eq!(base.effective_prompt_tokens, 40_000);
        assert!(expected_delta > 0);
        assert_eq!(delta, expected_delta, "增量就是本轮工具结果的估算");
        assert_eq!(
            usage.effective_prompt_tokens,
            40_000 + expected_delta,
            "合计 = base + 增量"
        );
        assert_eq!(usage.source, "prompt_usage_plus_estimated_tool_results");
        assert_eq!(
            usage.estimated_prompt_tokens,
            Some(40_000 + expected_delta),
            "加了估算增量之后，这个值就是估算值"
        );
        assert!(
            (usage.usage_ratio - (40_000 + expected_delta) as f64 / 200_000.0).abs() < 1e-9,
            "合计变了使用率必须按新值重算"
        );
    }

    /// 槽没值 + 本轮有工具结果 → 合计就是整包估算，绝不能把工具结果再加一遍。
    /// （7-01 那次删除删多的一半，就是这条要守的东西。）
    #[test]
    fn tool_continue_usage_should_not_double_count_when_base_is_whole_estimate() {
        let prepared = tool_continue_prepared("系统提示词", "用户消息");
        let api = ApiConfig::default();
        let trusted = std::sync::Mutex::new(None::<TrustedPromptUsage>);
        let content = "工具结果".repeat(200);
        let history = tool_continue_history(&[content.as_str()]);

        // 整包估算的结果：同一条真实链路（槽没值）算出来的对账基准。
        let whole = conversation_prompt_service().resolve_shared_trusted_prompt_usage_or_estimate(
            &std::sync::Mutex::new(None::<TrustedPromptUsage>),
            &prepared,
            &api,
            &[],
        );

        let (base, usage, delta, from_shared_slot) =
            resolve_tool_continue_prompt_usage(&trusted, &prepared, &api, &[], &history);

        assert!(!from_shared_slot, "槽没值时 base 是整包估算");
        assert_eq!(delta, 0, "整包估算已经含工具结果，再加就是重复计算");
        assert_eq!(usage.effective_prompt_tokens, base.effective_prompt_tokens);
        assert_eq!(
            usage.effective_prompt_tokens,
            whole.effective_prompt_tokens,
            "合计必须等于整包估算本身"
        );
        assert!(
            (usage.effective_prompt_tokens as f64)
                < whole.effective_prompt_tokens as f64 + estimated_tokens_for_text(&content),
            "不许把这段工具结果再算第二遍"
        );
    }

    /// 本轮没有工具结果 → 合计就是 base，`source` 也不该被标成估算。
    #[test]
    fn tool_continue_usage_should_keep_base_when_no_tool_results() {
        let prepared = tool_continue_prepared("系统提示词", "用户消息");
        let mut api = ApiConfig::default();
        api.context_window_tokens = 200_000;
        let trusted = std::sync::Mutex::new(Some(trusted_usage(40_000, 0.2)));
        // 只有一段普通文本事件：没有任何 role=tool 的内容。
        let history = vec![serde_json::json!({ "role": "assistant", "content": "只是一段文本" })];

        let (base, usage, delta, _) =
            resolve_tool_continue_prompt_usage(&trusted, &prepared, &api, &[], &history);

        assert_eq!(delta, 0);
        assert_eq!(usage.effective_prompt_tokens, base.effective_prompt_tokens);
        assert_eq!(usage.source, base.source, "没有增量就不该把真实用量标成估算值");
        assert!(usage.estimated_prompt_tokens.is_none());
    }

    /// 工具结果把 85% 顶过 90%：状态 5 闸门必须因此闭口重开，而不是照旧放行。
    #[test]
    fn tool_continue_usage_should_cross_force_threshold_with_tool_delta() {
        let prepared = tool_continue_prepared("系统提示词", "用户消息");
        let mut api = ApiConfig::default();
        api.context_window_tokens = 100_000;
        let trusted = std::sync::Mutex::new(Some(trusted_usage(85_000, 0.85)));
        let content = "工具结果".repeat(20_000);
        let history = tool_continue_history(&[content.as_str()]);

        let (base, usage, delta, _) =
            resolve_tool_continue_prompt_usage(&trusted, &prepared, &api, &[], &history);

        let (base_decision, _) = decide_compaction_before_send_from_usage(&base, true, false);
        assert!(
            !base_decision.should_compact,
            "只有 base（85%）时不该触发压缩"
        );
        assert!(delta >= 5_000, "这段内容至少值 5000 token：{delta}");
        assert!(
            usage.usage_ratio >= FORCE_CONTEXT_USAGE_RATIO,
            "加上工具结果后必须越过 90%：ratio={}",
            usage.usage_ratio
        );
        let (decision, _) = decide_compaction_before_send_from_usage(&usage, true, false);
        assert!(decision.should_compact, "越线必须触发压缩");
        assert!(decision.forced);
        assert_eq!(decision.reason, "force_context_usage_90");
    }

    /// 增量必须由 `estimated_tokens_for_text`（真 BPE tokenizer）算出来，不许换成字符密度粗估。
    #[test]
    fn tool_result_delta_should_use_bpe_estimator_not_char_density() {
        let content = "工具返回的中文内容，混着 some ASCII words。".repeat(50);
        let history = tool_continue_history(&[content.as_str()]);

        let delta = estimate_latest_tool_result_content_tokens(&history);
        let expected = estimated_tokens_for_text(&content).ceil() as u64;

        assert!(delta > 0);
        assert_eq!(
            delta, expected,
            "增量口径必须与 estimated_tokens_for_text 完全一致"
        );
        assert_ne!(
            delta,
            (content.chars().count() / 4) as u64,
            "字符数/4 与真 tokenizer 差得远，这条防的就是有人把它简化成粗估"
        );
    }

    /// 跨轮累积：状态 5 放行时写回共享槽的值必须已经含本轮工具结果。
    /// 写回一个不含增量的 base，下一轮就接着在缺一块的基数上算，多轮下来越算越小。
    #[test]
    fn tool_continue_usage_should_persist_delta_into_shared_slot() {
        let prepared = tool_continue_prepared("系统提示词", "用户消息");
        let mut api = ApiConfig::default();
        api.context_window_tokens = 200_000;
        let trusted = std::sync::Mutex::new(Some(trusted_usage(40_000, 0.2)));
        let content = "工具结果".repeat(300);
        let history = tool_continue_history(&[content.as_str()]);

        let (_, usage, delta, _) =
            resolve_tool_continue_prompt_usage(&trusted, &prepared, &api, &[], &history);
        assert!(delta > 0, "前提：本轮有工具结果增量");

        // 状态 5 放行分支原先就是这一步，只是当时传进去的 usage 没有增量。
        conversation_prompt_service().store_shared_prompt_usage_resolution(&trusted, &usage, &api);

        let next_round = conversation_prompt_service()
            .resolve_shared_trusted_prompt_usage_or_estimate(&trusted, &prepared, &api, &[]);
        assert_eq!(
            next_round.effective_prompt_tokens,
            40_000 + delta,
            "写回共享槽的值必须含本轮工具结果"
        );
        assert_eq!(
            next_round.effective_prompt_tokens, usage.effective_prompt_tokens,
            "下一轮的 base 必须等于上一轮的合计"
        );
    }

    /// 回归：人格文件读不通不得阻断配置保存，也不得让内置人格消失。
    ///
    /// 之前 save_config_inner 里有一次 agents 死读取，人格文件坏一个逗号就导致整个配置保存
    /// 失败；读取侧更是文件整体取代内置，一个自定义人格坏了会把 Pai / 副手 / reviewer /
    /// support 一起带走。这条同时钉住「配置保存与人格文件无关」和「内置人格永远可用」。
    #[test]
    fn config_save_should_not_depend_on_agents_parse() {
        let state = test_chat_runtime_state();
        let agents_dir = app_layout_agents_dir(&state.data_path);
        std::fs::create_dir_all(&agents_dir).expect("create agents dir");
        // 括号没闭合：这个文件读不通，但只该丢它自己，不该影响内置人格与配置保存。
        std::fs::write(agents_dir.join("agent-a.json"), "{\n  \"id\": \"agent-a\"\n")
            .expect("write broken agent file");

        // 人格读取不再整体失败：内置人格打底，坏文件跳过并留下可见诊断。
        let agents = state_read_agents_cached(&state).expect("坏文件不应让人格读取整体失败");
        for id in [DEFAULT_AGENT_ID, DEPUTY_AGENT_ID, USER_PERSONA_ID, SYSTEM_PERSONA_ID] {
            assert!(
                agents.iter().any(|agent| agent.id == id),
                "内置人格 {id} 必须永远可用"
            );
        }
        assert!(!agents.iter().any(|agent| agent.id == "agent-a"));
        // 跳过的坏文件必须留下可见诊断；诊断按数据根分开存，并行跑也不会被别的用例刷掉。
        assert!(
            agents_load_diagnostics(&state.data_path)
                .iter()
                .any(|item| item.contains("agent-a.json")),
            "坏人格文件必须留下可见诊断：{:?}",
            agents_load_diagnostics(&state.data_path)
        );

        // 与人格无关的配置保存链路必须照常
        let mut config = state_read_config_cached(&state).expect("读取配置不应受人格文件影响");
        config.hotkey = "Ctrl+Alt+P".to_string();
        state_write_config_cached(&state, &config).expect("保存配置不应受人格文件影响");
        let reloaded = state_read_config_cached(&state).expect("回读配置");
        assert_eq!(reloaded.hotkey, "Ctrl+Alt+P");
    }

    pub(crate) fn test_chat_runtime_state() -> AppState {
        let root = std::env::temp_dir().join(format!("eca-chat-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp test root");
        std::fs::create_dir_all(root.join("llm-workspace")).expect("create temp llm workspace");
        AppState {
            config_path: root.join("app_config.json"),
            data_path: root.join("config_mark"),
            llm_workspace_path: root.join("llm-workspace"),
            ..Default::default()
        }
    }

    fn test_pending_event(conversation_id: &str) -> ChatPendingEvent {
        let created_at = now_iso();
        ChatPendingEvent {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            created_at: created_at.clone(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::User,
            queue_mode: ChatQueueMode::Normal,
            held: false,
            messages: vec![test_text_message("user", "hello", &created_at)],
            activate_assistant: true,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            runtime_context: None,
            sender_info: None,
        }
    }

    fn test_reminder_event(conversation_id: &str) -> ChatPendingEvent {
        let created_at = now_iso();
        ChatPendingEvent {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            created_at: created_at.clone(),
            created_at_ms: now_unix_ms(),
            source: ChatEventSource::System,
            queue_mode: ChatQueueMode::Reminder,
            held: false,
            messages: vec![test_text_message("assistant", "系统提醒测试", &created_at)],
            activate_assistant: false,
            assistant_message_id: None,
            session_info: ChatSessionInfo {
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            runtime_context: Some(runtime_context_new("reminder_message", "team_notice")),
            sender_info: None,
        }
    }

    #[test]
    fn goal_continue_suppression_should_clear_on_next_non_goal_event() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-goal-interrupted";
        mark_goal_continue_suppressed_by_user_interrupt(
            &state,
            conversation_id,
            "test_user_interrupt",
        )
        .expect("mark suppressed");
        assert!(goal_continue_is_suppressed(&state, conversation_id).expect("check suppressed"));

        let _ = ingress_chat_event(&state, test_pending_event(conversation_id))
            .expect("ingress event");
        assert!(!goal_continue_is_suppressed(&state, conversation_id).expect("check cleared"));
    }

    #[test]
    fn remote_group_active_goal_should_not_enqueue_goal_continuation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-group-goal", "active", &now);
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        conversation.root_conversation_id = Some(
            "remote_im_contact:channel-group:group:group-1".to_string(),
        );
        conversation.active_goal = Some(ConversationGoalState {
            goal_id: "legacy-group-goal".to_string(),
            status: "active".to_string(),
            objective: "旧群聊目标不应续跑".to_string(),
            started_at: now.clone(),
            ended_at: None,
            usage_start: ConversationCumulativeUsage::default(),
            usage_end: None,
        });
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist remote group conversation");
        flush_pending_persists_blocking(&state).expect("flush remote group conversation");

        assert!(!maybe_enqueue_goal_continue_after_idle(&state, &conversation.id)
            .expect("group goal continuation should fail soft"));
        assert!(!conversation_has_pending_queue_events(&state, &conversation.id)
            .expect("read group queue"));
    }

    /// 回归：启动 goal 后必须立刻跑第一轮，而不是等用户再发一条消息才被收尾续上。
    ///
    /// 空闲会话的首轮续跑是直投（Direct）——它当场占用处理声明开跑，不进待处理队列，
    /// 所以证据看受理凭据而不是队列。
    #[test]
    fn idle_goal_creation_should_start_first_goal_round_immediately() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-goal-kickoff", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush conversation");

        let output = goal_create_goal_inner(&state, &conversation.id, "整理季度报告")
            .expect("create goal");
        assert_eq!(output.goal.objective, "整理季度报告");

        let claims = lock_conversation_processing_claims(&state).expect("claims");
        assert!(
            conversation_running_slot_count(&claims, &conversation.id) > 0,
            "空闲会话创建 goal 后应立刻开跑首轮，而不是等下一次用户消息"
        );
        drop(claims);
        assert!(!conversation_has_pending_queue_events(&state, &conversation.id)
            .expect("read queue"));
    }

    pub(crate) fn test_chat_conversation(conversation_id: &str, status: &str, updated_at: &str) -> Conversation {
        Conversation {
            short_id: None,
            loaded_mcp_tools: Vec::new(),
            id: conversation_id.to_string(),
            title: conversation_id.to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: updated_at.to_string(),
            updated_at: updated_at.to_string(),
            last_user_at: None,
            last_assistant_at: None,
            status: status.to_string(),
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
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        }
    }

    #[test]
    fn list_archives_should_release_conversation_lock_before_slow_io() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut archive = test_chat_conversation("archive-lock-performance", "archived", &now);
        archive.title.clear();
        archive.archived_at = Some(now);
        write_conversation_shard(&state.data_path, &archive).expect("write archived conversation");
        state_read_chat_index_cached(&state).expect("warm chat index");

        let worker_state = state.clone();
        let metadata_state = worker_state.clone();
        let (stage_tx, stage_rx) = std::sync::mpsc::channel::<&'static str>();
        let metadata_stage_tx = stage_tx.clone();
        let title_stage_tx = stage_tx;
        let worker = std::thread::spawn(move || {
            conversation_service_v2().list_archives_with_resolvers(
                &worker_state,
                move |archive_id| {
                    metadata_stage_tx.send("metadata").expect("send metadata stage");
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    conversation_service_v2().get_conversation_meta(&metadata_state, archive_id)
                },
                move |_| {
                    title_stage_tx.send("title").expect("send title stage");
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    Some("归档标题".to_string())
                },
            )
        });

        for expected_stage in ["metadata", "title"] {
            let stage = stage_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("wait slow io stage");
            assert_eq!(stage, expected_stage);
            let lock_started_at = std::time::Instant::now();
            let guard = state
                .conversation_lock
                .lock_named("list_archives_performance_probe")
                .expect("acquire conversation lock during archive io");
            let waited = lock_started_at.elapsed();
            drop(guard);
            assert!(
                waited < std::time::Duration::from_millis(120),
                "stage={stage}, lock_wait_ms={}",
                waited.as_millis()
            );
        }

        let summaries = worker.join().expect("join archive list worker").expect("list archives");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].title, "归档标题");
    }

    fn test_user_switched_to_sub_conversation_data() -> AppData {
        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut data = AppData::default();
        data.conversations = vec![
            test_chat_conversation("conversation-main", "inactive", &now),
            test_chat_conversation("conversation-sub", "active", &later),
        ];
        data
    }

    fn total_queue_len(state: &AppState) -> Result<usize, String> {
        let slots = state
            .conversation_runtime_slots
            .lock()
            .map_err(|err| format!("lock conversation_runtime_slots failed: {err}"))?;
        Ok(slots.values().map(|slot| slot.pending_queue.len()).sum())
    }

    #[test]
    fn image_resize_notice_should_only_cover_resized_images() {
        let prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: "看图".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: vec![
                PreparedBinaryPayload {
                    mime: "image/webp".to_string(),
                    content: "unused".to_string(),
                    saved_path: None,
                    label: "图片#1".to_string(),
                    source_dimensions: Some((800, 600)),
                    prepared_dimensions: Some((800, 600)),
                },
                PreparedBinaryPayload {
                    mime: "image/webp".to_string(),
                    content: "unused".to_string(),
                    saved_path: None,
                    label: "图片#2".to_string(),
                    source_dimensions: Some((3000, 1500)),
                    prepared_dimensions: Some((1448, 724)),
                },
            ],
            latest_audios: Vec::new(),
        };

        let blocks = prepared_prompt_latest_user_text_blocks(&prepared);
        let notice = blocks
            .iter()
            .find(|block| block.contains("<image_resize_notice>"))
            .expect("应生成缩放提示");
        // 未被缩放的图不出现，被缩放的图带上原尺寸与实际尺寸
        assert!(!notice.contains("800x600"));
        assert!(notice.contains("3000x1500"));
        assert!(notice.contains("1448x724"));
        assert!(notice.contains("第 2 张（共 2 张）"));
    }

    #[test]
    fn image_resize_notice_should_be_absent_without_resize() {
        let prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: "看图".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: vec![PreparedBinaryPayload {
                mime: "image/webp".to_string(),
                content: "unused".to_string(),
                saved_path: None,
                label: "图片#1".to_string(),
                source_dimensions: Some((800, 600)),
                prepared_dimensions: Some((800, 600)),
            }],
            latest_audios: Vec::new(),
        };

        let blocks = prepared_prompt_latest_user_text_blocks(&prepared);
        assert!(!blocks.iter().any(|block| block.contains("<image_resize_notice>")));
    }

    #[test]
    fn remote_im_system_reminder_should_precede_meta_and_trigger_text() {
        let prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: "触发消息".to_string(),
            latest_user_meta_text: "meta".to_string(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: vec![
                "[系统提醒]\n长度提醒样例".to_string(),
                "[系统提醒]\n固定快照".to_string(),
                "普通附加块".to_string(),
            ],
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let expected = vec![
            format!(
                "<system-reminder>\n{}\n{}\n{}\n</system-reminder>",
                "[系统提醒]\n长度提醒样例",
                "[系统提醒]\n固定快照",
                "普通附加块"
            ),
            "meta".to_string(),
            "触发消息".to_string(),
        ];
        assert_eq!(prepared_prompt_latest_user_text_blocks(&prepared), expected);

        let first_messages = prepared_prompt_to_messages_json(&prepared);
        let second_messages = prepared_prompt_to_messages_json(&prepared);
        assert_eq!(first_messages, second_messages, "同一冻结上文重复组装必须完全一致");
        let content = first_messages
            .last()
            .and_then(|message| message.get("content"))
            .and_then(Value::as_array)
            .expect("latest user content array");
        let text_blocks = content
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>();
        assert_eq!(text_blocks, expected);
        assert!(!text_blocks.iter().any(|text| text.contains("user profile snapshot")));
    }

    #[test]
    fn state_read_app_data_cached_should_strip_runtime_conversations() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(test_chat_conversation("conversation-cached-app-data", "active", &now));
        state_write_app_data_cached(&state, &data).expect("write app data");

        let cached = state_read_app_data_cached(&state).expect("read app data");

        assert!(cached.conversations.is_empty());
    }

    #[test]
    fn state_read_chat_index_cached_should_rebuild_from_storage_without_disk_index() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-heal", "active", &now);

        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        let item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == conversation.id)
            .expect("healed chat index item");
        assert_eq!(item.updated_at, conversation.updated_at);
        assert_eq!(item.status, conversation.status);
        assert_eq!(item.archived_at, conversation.archived_at);
        assert!(!app_layout_chat_dir(&state.data_path).join("index.json").exists());
    }

    #[test]
    fn state_read_chat_index_cached_should_rebuild_archived_fields_from_storage() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-hidden-heal", "active", &now);
        conversation.archived_at = Some(now.clone());
        conversation.status = "archived".to_string();

        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        let item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == conversation.id)
            .expect("archived chat index item");
        assert_eq!(item.archived_at, conversation.archived_at);
        assert_eq!(item.status, conversation.status);
    }

    #[test]
    fn state_read_chat_index_cached_should_recover_archived_items_from_storage_snapshot() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-archived-recover", "active", &now);
        conversation.archived_at = Some(now.clone());
        conversation.status = "archived".to_string();

        write_conversation_shard(&state.data_path, &conversation).expect("write archived conversation");

        let chat_index = state_read_chat_index_cached(&state).expect("read rebuilt chat index");
        let item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == conversation.id)
            .expect("recovered archived item");
        assert_eq!(item.archived_at, conversation.archived_at);
        assert_eq!(item.status, conversation.status);
    }

    #[test]
    fn unarchive_archive_should_restore_archived_chat_and_reject_active_chat() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut archived = test_chat_conversation("conversation-unarchive", "archived", &now);
        archived.archived_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &archived).expect("persist archived conversation");
        flush_pending_persists_blocking(&state).expect("flush archived conversation");

        conversation_service_v2()
            .unarchive_archive(&state, &archived.id)
            .expect("unarchive conversation");

        let restored = state_read_conversation_metadata_cached(&state, &archived.id)
            .expect("read restored conversation metadata");
        assert_eq!(restored.status(), "active");
        assert!(restored.archived_at().is_none());
        let chat_index = state_read_chat_index_cached(&state).expect("read chat index");
        let item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == archived.id)
            .expect("restored chat index item");
        assert!(!chat_index_item_is_archived(item));

        let active = test_chat_conversation("conversation-unarchive-active", "active", &now);
        state_schedule_conversation_persist(&state, &active).expect("persist active conversation");
        flush_pending_persists_blocking(&state).expect("flush active conversation");
        let error = conversation_service_v2()
            .unarchive_archive(&state, &active.id)
            .expect_err("active conversation must not be unarchived");
        assert!(error.contains("无法恢复"));
    }

    #[test]
    fn read_app_bootstrap_snapshot_should_build_memory_chat_index_from_storage_snapshot() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-bootstrap-recover", "active", &now);
        conversation.archived_at = Some(now.clone());
        conversation.status = "archived".to_string();

        write_conversation_shard(&state.data_path, &conversation).expect("write archived conversation");
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");

        let _snapshot = read_app_bootstrap_snapshot(&state).expect("read bootstrap snapshot");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        let archived_item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == conversation.id)
            .expect("archived conversation should remain indexed");
        assert_eq!(archived_item.status, conversation.status);
        assert!(chat_index
            .conversations
            .iter()
            .any(|item| item.id == SYSTEM_NOTIFICATION_CONVERSATION_ID));
        assert!(!app_layout_chat_dir(&state.data_path).join("index.json").exists());
    }

    #[test]
    fn state_schedule_conversation_persist_should_update_memory_chat_index_only() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-memory-upsert", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("schedule persist");
        conversation.status = "archived".to_string();
        conversation.archived_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("schedule updated persist");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        let item = chat_index
            .conversations
            .iter()
            .find(|item| item.id == conversation.id)
            .expect("chat index item");
        assert_eq!(item.status, conversation.status);
        assert_eq!(item.archived_at, conversation.archived_at);
        assert!(!app_layout_chat_dir(&state.data_path).join("index.json").exists());
    }

    #[test]
    fn set_conversation_preferred_model_should_schedule_meta_only_persist() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-meta-only-model", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");

        let updated = conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-model-b".to_string()),
            )
            .expect("set preferred model");

        assert_eq!(
            updated.preferred_api_config_id.as_deref(),
            Some("api-model-b")
        );
        let pending = state
            .conversation_persist_pending
            .lock()
            .expect("lock pending");
        let pending = pending.as_ref().expect("pending meta persist");
        assert!(pending.conversations.is_empty());
        assert!(pending.metadata_conversation_ids.contains(&conversation.id));
        assert!(!pending.deleted_conversation_ids.contains(&conversation.id));
    }

    #[test]
    fn append_fast_request_turn_should_schedule_meta_only_persist() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-fast-request", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "hello", &now));
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");

        let turn = FastRequestTurn {
            id: "fast-request-a".to_string(),
            kind: "title_generation".to_string(),
            request_text: "request".to_string(),
            response_text: "response".to_string(),
            success: true,
            error: None,
            model_name: Some("quick-model".to_string()),
            duration_ms: Some(12),
            created_at: now.clone(),
        };
        let appended = conversation_service_v2()
            .append_fast_request_turn_if_unarchived_exists(&state, &conversation.id, turn.clone())
            .expect("append fast request turn");

        assert!(appended);
        assert_eq!(
            conversation_service_v2()
                .get_conversation_fast_request_turns(&state, &conversation.id)
                .expect("read fast request turns"),
            vec![turn]
        );
        {
            let pending = state
                .conversation_persist_pending
                .lock()
                .expect("lock pending");
            let pending = pending.as_ref().expect("pending meta persist");
            assert!(pending.conversations.is_empty());
            assert!(pending.metadata_conversation_ids.contains(&conversation.id));
            assert!(!pending.deleted_conversation_ids.contains(&conversation.id));
        }

        let wrote = flush_pending_persists_blocking(&state).expect("flush pending");
        let restored = read_conversation_shard(&state.data_path, &conversation.id)
            .expect("read restored conversation");

        assert!(wrote);
        assert_eq!(restored.messages.len(), 1);
        assert!(
            restored.fast_request_turns.is_empty(),
            "快速请求不进落盘结构，重新读盘不应带出记录"
        );
        assert_eq!(
            conversation_service_v2()
                .get_conversation_fast_request_turns(&state, &conversation.id)
                .expect("read cached fast request turns")
                .len(),
            1,
            "同一进程的内存缓存里应仍保留这条记录"
        );
    }

    #[test]
    fn set_conversation_preferred_model_should_update_existing_full_pending_snapshot() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-pending-model", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("schedule full persist");

        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-model-c".to_string()),
            )
            .expect("set preferred model");

        let pending = state
            .conversation_persist_pending
            .lock()
            .expect("lock pending");
        let pending = pending.as_ref().expect("pending full persist");
        assert!(pending.metadata_conversation_ids.is_empty());
        assert_eq!(
            pending
                .conversations
                .get(&conversation.id)
                .and_then(|item| item.preferred_api_config_id.as_deref()),
            Some("api-model-c")
        );
    }

    #[test]
    fn set_conversation_auto_push_remote_contact_should_schedule_meta_only_persist() {
        let (state, source_id, _target_local_id, _remote_target_id) = seed_session_forward_test_state();
        flush_pending_persists_blocking(&state).expect("flush seeded full persists");

        let updated = conversation_service_v2()
            .set_conversation_auto_push_remote_contact_id(
                &state,
                &source_id,
                Some("contact-session-a".to_string()),
            )
            .expect("set auto push remote contact");

        assert_eq!(
            updated.auto_push_remote_contact_id.as_deref(),
            Some("contact-session-a")
        );
        let pending = state
            .conversation_persist_pending
            .lock()
            .expect("lock pending");
        let pending = pending.as_ref().expect("pending meta persist");
        assert!(pending.conversations.is_empty());
        assert!(pending.metadata_conversation_ids.contains(&source_id));
        assert!(!pending.deleted_conversation_ids.contains(&source_id));
    }

    #[test]
    fn set_conversation_auto_push_remote_contact_should_appear_in_overview_and_flush() {
        let (state, source_id, _target_local_id, _remote_target_id) = seed_session_forward_test_state();

        conversation_service_v2()
            .set_conversation_auto_push_remote_contact_id(
                &state,
                &source_id,
                Some("contact-session-a".to_string()),
            )
            .expect("set auto push remote contact");

        let summaries = conversation_service_v2()
            .list_unarchived_conversation_summaries(&state)
            .expect("list summaries")
            .summaries;
        let source_summary = summaries
            .iter()
            .find(|item| item.conversation_id == source_id)
            .expect("source summary");
        assert_eq!(
            source_summary.auto_push_remote_contact_id.as_deref(),
            Some("contact-session-a")
        );

        let wrote = flush_pending_persists_blocking(&state).expect("flush pending");
        let restored = read_conversation_shard(&state.data_path, &source_id)
            .expect("read restored conversation");
        assert!(wrote);
        assert_eq!(
            restored.auto_push_remote_contact_id.as_deref(),
            Some("contact-session-a")
        );
    }

    #[test]
    fn flush_pending_persists_should_write_meta_only_preferred_model() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-flush-meta-model", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");
        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-model-flush".to_string()),
            )
            .expect("set preferred model");

        let wrote = flush_pending_persists_blocking(&state).expect("flush pending");
        let restored = read_conversation_shard(&state.data_path, &conversation.id)
            .expect("read restored conversation");

        assert!(wrote);
        assert_eq!(
            restored.preferred_api_config_id.as_deref(),
            Some("api-model-flush")
        );
        assert!(restored.messages.is_empty());
    }

    #[test]
    fn foreground_snapshot_should_include_cached_preferred_model() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-snapshot-model", "active", &now);
        conversation.messages.push(test_text_message("assistant", "最后一条消息", &now));
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");

        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-model-snapshot".to_string()),
            )
            .expect("set preferred model");

        let snapshot = conversation_service_v2()
            .read_foreground_snapshot(&state, Some(&conversation.id), None, 4)
            .expect("read foreground snapshot");
        let summaries = conversation_service_v2()
            .list_unarchived_conversation_summaries(&state)
            .expect("list summaries")
            .summaries;
        let summaries_json = serde_json::to_string(&summaries).expect("serialize summaries");

        assert_eq!(
            snapshot.preferred_api_config_id.as_deref(),
            Some("api-model-snapshot")
        );
        assert_eq!(snapshot.last_message_id.as_deref(), Some(conversation.messages[0].id.as_str()));
        assert!(
            !summaries_json.contains("preferredApiConfigId"),
            "conversation overview must not carry model metadata"
        );
    }

    #[test]
    fn changed_since_should_read_changed_ids_directly_and_report_missing_as_deleted() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-changed-since-a", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation).expect("mark persisted");

        // 首调：无 since → 全量基线，包含已落盘的会话。
        let first = list_unarchived_conversations_changed_since_blocking(
            &state,
            &ListUnarchivedConversationsChangedSinceInput { since: None },
        )
        .expect("first sync");
        assert!(
            first
                .changed
                .iter()
                .any(|item| item.conversation_id == conversation.id),
            "首次差量应返回全量基线并包含已落盘会话"
        );
        assert!(first.deleted_ids.is_empty());
        assert!(!first.server_time.is_empty());

        // 基线之后注册单项 watermark → 差量按 id 直读返回该会话。
        let changed_at = overview_register_item_watermark(&conversation.id);
        assert!(!changed_at.is_empty());
        let second = list_unarchived_conversations_changed_since_blocking(
            &state,
            &ListUnarchivedConversationsChangedSinceInput {
                since: Some(first.server_time.clone()),
            },
        )
        .expect("second sync");
        assert!(
            second
                .changed
                .iter()
                .any(|item| item.conversation_id == conversation.id),
            "差量应包含 watermark 注册过的会话且不再全量枚举"
        );
        assert!(
            second
                .deleted_ids
                .iter()
                .all(|id| id != &conversation.id)
        );

        // watermark 声称变了但直读不到（未落盘的幽灵 id）→ 追加 deleted_ids 兜底。
        let ghost_id = "conversation-changed-since-ghost";
        let _ = overview_register_item_watermark(ghost_id);
        let third = list_unarchived_conversations_changed_since_blocking(
            &state,
            &ListUnarchivedConversationsChangedSinceInput {
                since: Some(second.server_time.clone()),
            },
        )
        .expect("third sync");
        assert!(
            third.deleted_ids.iter().any(|id| id == ghost_id),
            "直读不到的变更 id 应进入 deleted_ids 兜底"
        );
        assert!(
            !third
                .changed
                .iter()
                .any(|item| item.conversation_id == ghost_id)
        );

        // 注册删除语义后 → deleted_ids 收敛包含该会话。
        overview_register_missing_item(&conversation.id);
        let fourth = list_unarchived_conversations_changed_since_blocking(
            &state,
            &ListUnarchivedConversationsChangedSinceInput {
                since: Some(third.server_time.clone()),
            },
        )
        .expect("fourth sync");
        assert!(
            fourth.deleted_ids.iter().any(|id| id == &conversation.id),
            "注册 missing 后差量应返回 deleted_ids"
        );
    }

    #[test]
    fn foreground_snapshot_should_read_new_conversation_before_persist_worker_lands() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-foreground-before-persist", "active", &now);
        conversation
            .messages
            .push(test_text_message("assistant", "新建会话首条消息", &now));
        conversation.updated_at = now.clone();
        conversation.last_assistant_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("schedule persist");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("read meta from memory cache");
        let snapshot = build_foreground_conversation_snapshot_from_meta_view(&state, &meta, 4)
            .expect("新建会话尚未落盘时快照应可读，而不是报仓库不存在");
        assert_eq!(snapshot.conversation_id, conversation.id);
        assert_eq!(snapshot.messages.len(), 1);
        assert_eq!(snapshot.messages[0].id, conversation.messages[0].id);
    }

    #[test]
    fn list_unarchived_conversation_summaries_should_fallback_to_recent_message_when_preview_missing() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-summary-preview-fallback", "active", &now);
        conversation.messages.push(test_text_message("assistant", "这是最新一条压缩后仍应显示的预览", &now));
        conversation.updated_at = now.clone();
        conversation.last_assistant_at = Some(now.clone());
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        let store_paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let ready_meta = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready meta")
            .expect("ready meta exists");
        let mut ready_meta_json = serde_json::to_value(&ready_meta).expect("serialize ready meta");
        ready_meta_json["previewMessages"] = serde_json::Value::Array(Vec::new());
        let cleared_payload: message_store::ConversationShardMeta =
            serde_json::from_value(ready_meta_json).expect("deserialize cleared payload");
        let cleared_meta = message_store::ConversationStoredMeta::new_with_questions(
            ready_meta.backbone().clone(),
            cleared_payload,
            ready_meta.questions().clone(),
        );
        message_store::chat_store_write_meta(&store_paths, &cleared_meta)
            .expect("write cleared meta");

        let summaries = conversation_service_v2()
            .list_unarchived_conversation_summaries(&state)
            .expect("list summaries")
            .summaries;
        let summary = summaries
            .iter()
            .find(|item| item.conversation_id == conversation.id)
            .expect("summary exists");

        assert_eq!(summary.preview_messages.len(), 1);
        assert_eq!(
            summary.preview_messages[0].text_preview,
            "这是最新一条压缩后仍应显示的预览"
        );
    }

    #[test]
    fn state_schedule_conversation_persist_should_preserve_field_level_metadata() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-preserve-model", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");
        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-model-d".to_string()),
            )
            .expect("set preferred model");
        conversation_service_v2()
            .set_conversation_title_metadata(&state, &conversation.id, "字段级标题")
            .expect("set title");
        conversation_service_v2()
            .set_conversation_shell_workspace_metadata(
                &state,
                &conversation.id,
                Some(Some(state.llm_workspace_path.to_string_lossy().to_string())),
                None,
                Some(true),
                None,
            )
            .expect("set workspace metadata");
        conversation_service_v2()
            .set_conversation_lifecycle_metadata(
                &state,
                &conversation.id,
                Some("archived"),
                Some(Some(now.clone())),
                Some(now.clone()),
            )
            .expect("set lifecycle metadata");
        conversation_service_v2()
            .set_conversation_current_todos_metadata(
                &state,
                &conversation.id,
                vec![ConversationTodoItem {
                    content: "字段级 todo".to_string(),
                    status: "in_progress".to_string(),
                }],
            )
            .expect("set todos metadata");
        state_update_conversation_metadata_cached(
            &state,
            &conversation.id,
            |conversation| {
                conversation.agent_id = "字段级agent".to_string();
                conversation.root_conversation_id = Some("字段级root".to_string());
                conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
                conversation.user_profile_snapshot = "字段级画像".to_string();
                conversation.memory_recall_table = vec!["memory-a".to_string()];
                Ok(())
            },
        )
        .expect("set runtime metadata");

        let mut stale_full_snapshot = conversation.clone();
        stale_full_snapshot.title = "过期标题".to_string();
        stale_full_snapshot.shell_workspace_path = None;
        stale_full_snapshot.shell_autonomous_mode = false;
        stale_full_snapshot.status = "active".to_string();
        stale_full_snapshot.archived_at = None;
        stale_full_snapshot.agent_id = DEFAULT_AGENT_ID.to_string();
        stale_full_snapshot.root_conversation_id = None;
        stale_full_snapshot.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        stale_full_snapshot.current_todos = Vec::new();
        stale_full_snapshot.user_profile_snapshot.clear();
        stale_full_snapshot.memory_recall_table.clear();
        stale_full_snapshot.messages.push(test_text_message("user", "hello", &now));
        stale_full_snapshot.updated_at = "2020-01-01T00:00:00Z".to_string();
        stale_full_snapshot.last_user_at = Some("2020-01-01T00:00:00Z".to_string());
        state_schedule_conversation_persist(&state, &stale_full_snapshot)
            .expect("schedule stale full persist");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("read cached conversation");
        assert_eq!(
            cached.preferred_api_config_id.as_deref(),
            Some("api-model-d")
        );
        assert_eq!(cached.title, "字段级标题");
        assert_eq!(
            cached.shell_workspace_path.as_deref(),
            Some(state.llm_workspace_path.to_string_lossy().as_ref())
        );
        assert!(cached.shell_autonomous_mode);
        assert_eq!(cached.status, "archived");
        assert_eq!(cached.archived_at.as_deref(), Some(now.as_str()));
        assert_eq!(cached.current_todos.len(), 1);
        assert_eq!(cached.current_todos[0].content, "字段级 todo");
        assert_eq!(cached.user_profile_snapshot, "字段级画像");
        assert_eq!(cached.memory_recall_table, vec!["memory-a".to_string()]);
        assert_eq!(cached.agent_id, "字段级agent");
        assert_eq!(cached.root_conversation_id.as_deref(), Some("字段级root"));
        assert_eq!(
            cached.conversation_kind,
            CONVERSATION_KIND_REMOTE_IM_CONTACT
        );
        assert_eq!(cached.updated_at, now);
        assert_ne!(
            cached.last_user_at.as_deref(),
            Some("2020-01-01T00:00:00Z")
        );
        assert_eq!(cached.messages.len(), 1);
    }

    #[test]
    fn question_should_survive_metadata_cache_rebuild() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-question-no-revive", "active", &now);
        state_schedule_conversation_persist(&state, &conversation)
            .expect("schedule initial persist");
        let store_paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");

        // 提问工具落下两道待答题：走真实工具入口，列与缓存副本一起更新。
        for title in ["第一题", "第二题"] {
            question_apply_tool_mutations(
                &state,
                &conversation.id,
                &[QuestionUpdateItem {
                    number: None,
                    title: Some(title.to_string()),
                    background: None,
                    options: Some(vec!["A".to_string(), "B".to_string()]),
                }],
            )
            .expect("create question through tool path");
        }

        // 用户答掉第一题：真实答题入口把题从快照里去掉，游标不动。
        question_answer_inner(
            &state,
            &conversation.id,
            vec![QuestionAnswerInput {
                number: 1,
                option_index: Some(0),
                custom_text: None,
            }],
        )
        .expect("answer question");
        let answered_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta right after answer");
        assert_eq!(answered_meta.questions.len(), 1, "答完应当只剩 #2");
        assert_eq!(answered_meta.questions[0].number, 2);

        // 清未读会按会话快照整项重建元数据缓存：问题字段不属于这条重建，必须原样保留。
        state_update_conversation_metadata_cached(&state, &conversation.id, |cached| {
            cached.unread_count = 0;
            Ok(())
        })
        .expect("rebuild metadata cache by clearing unread");

        let rebuilt_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta after cache rebuild");
        assert_eq!(
            rebuilt_meta.questions.len(),
            1,
            "缓存重建后仍要看到未答的 #2，不能被会话快照冲成空"
        );
        assert_eq!(rebuilt_meta.questions[0].number, 2);
        assert_eq!(
            rebuilt_meta.question_next_number, 3,
            "问题编号游标不应被旧快照回退"
        );
    }

    #[test]
    fn state_schedule_conversation_persist_should_preserve_metadata_newer_than_pending_full() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-pending-full-metadata", "active", &now);
        state_schedule_conversation_persist(&state, &conversation)
            .expect("schedule initial full persist");
        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-after-full".to_string()),
            )
            .expect("set preferred model after pending full");
        let in_flight_batch = state
            .conversation_persist_pending
            .lock()
            .expect("lock pending persist")
            .take()
            .expect("take pending batch to simulate worker in-flight");
        assert!(in_flight_batch.conversations.contains_key(&conversation.id));

        let mut stale_full_snapshot = conversation.clone();
        stale_full_snapshot
            .messages
            .push(test_text_message("user", "new message", &now));
        state_schedule_conversation_persist(&state, &stale_full_snapshot)
            .expect("schedule stale full persist");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("read cached conversation");
        assert_eq!(
            cached.preferred_api_config_id.as_deref(),
            Some("api-after-full")
        );
        assert_eq!(cached.messages.len(), 1);
    }

    #[test]
    fn state_schedule_conversation_persist_should_recover_poisoned_metadata_authority_lock() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-poisoned-metadata-authority", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");
        conversation_service_v2()
            .set_conversation_preferred_api_config_id(
                &state,
                &conversation.id,
                Some("api-before-poison".to_string()),
            )
            .expect("set preferred model");
        let authority_ids = state.cached_conversation_field_metadata_ids.clone();
        let _ = std::panic::catch_unwind(move || {
            let _guard = authority_ids.lock().expect("lock authority ids");
            panic!("poison metadata authority lock");
        });

        let mut stale_full_snapshot = conversation.clone();
        stale_full_snapshot
            .messages
            .push(test_text_message("user", "new message", &now));
        state_schedule_conversation_persist(&state, &stale_full_snapshot)
            .expect("poisoned authority lock should recover");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("read cached conversation");
        assert_eq!(
            cached.preferred_api_config_id.as_deref(),
            Some("api-before-poison")
        );
        assert_eq!(cached.messages.len(), 1);
    }

    #[test]
    fn state_schedule_conversation_persist_should_not_decrease_cumulative_usage() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-usage-add-only", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("schedule persist");
        conversation_service()
            .add_conversation_cumulative_usage_delta(
                &state,
                &conversation.id,
                None,
                None,
                &serde_json::json!({
                    "completionTokens": 20,
                    "cachedTokens": 100,
                    "cacheCreationTokens": 5
                }),
            )
            .expect("add cumulative usage");

        let mut stale_full_snapshot = conversation.clone();
        stale_full_snapshot
            .messages
            .push(test_text_message("user", "hello", &now));
        state_schedule_conversation_persist(&state, &stale_full_snapshot)
            .expect("schedule stale full persist");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("read cached conversation");
        assert_eq!(cached.cumulative_usage.output_tokens, 20);
        assert_eq!(cached.cumulative_usage.cache_read_tokens, 100);
        assert_eq!(cached.cumulative_usage.cache_write_tokens, 5);
        assert_eq!(
            conversation_cumulative_usage_weighted_tokens(&cached.cumulative_usage),
            47
        );
        assert_eq!(cached.messages.len(), 1);
    }

    #[test]
    fn state_mark_conversation_direct_persisted_should_update_memory_chat_index_only() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-direct-upsert", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        conversation.status = "archived".to_string();
        conversation.archived_at = Some(now.clone());
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        assert_eq!(chat_index.conversations.len(), 1);
        assert_eq!(chat_index.conversations[0].id, conversation.id);
        assert!(!app_layout_chat_dir(&state.data_path).join("index.json").exists());
    }

    #[test]
    fn switch_active_conversation_snapshot_should_not_schedule_metadata_only_full_persist() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-switch-snapshot", "active", &now);
        conversation.messages.push(test_text_message("user", "第一条", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "最新回复", &now));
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

        let result = conversation_service_v2()
            .switch_active_conversation_snapshot(
                &state,
                &SwitchActiveConversationSnapshotInput {
                    conversation_id: Some(conversation.id.clone()),
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                },
            )
            .expect("switch active snapshot");
        assert_eq!(result.snapshot.messages.len(), 2);

        let persisted = state_read_conversation_cached(&state, &conversation.id)
            .expect("read persisted conversation");
        assert_eq!(persisted.messages.len(), 2);
        match &persisted.messages[1].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "最新回复"),
            _ => panic!("expected assistant text message"),
        }
    }

    #[tokio::test]
    async fn append_message_to_unarchived_conversation_should_preserve_existing_shard_meta() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-append-meta", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "第一条", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "第二条", &now));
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

        let appended = test_text_message("assistant", "第三条", &now);
        conversation_service_v2()
            .append_message_to_unarchived_conversation(&state, &conversation.id, &appended)
            .await
            .expect("append message");

        let meta = message_store::chat_store_read_meta(&store_paths)
            .expect("read store meta")
            .expect("store meta exists");
        assert_eq!(meta.message_count(), 3);
        assert_eq!(meta.body_message_count(), 3);
        assert_eq!(meta.last_message_id(), Some(appended.id.as_str()));
        assert!(meta.has_assistant_reply());

        let stored_messages = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read stored messages")
            .expect("stored messages exist");
        assert_eq!(stored_messages.len(), 3);
        match &stored_messages[2].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "第三条"),
            _ => panic!("expected assistant text message"),
        }
    }

    #[tokio::test]
    async fn append_message_should_not_overwrite_history_when_cached_meta_message_count_is_zero() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-append-no-full-rewrite", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "第一条历史", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "第二条历史", &now));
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

        state_update_conversation_metadata_cached(&state, &conversation.id, |cached| {
            cached.updated_at = now.clone();
            Ok(())
        })
        .expect("prime metadata pending");
        {
            let mut cached = state
                .cached_conversation_metadata
                .lock()
                .expect("lock cached conversation metadata");
            let current = cached
                .get(&conversation.id)
                .cloned()
                .expect("cached meta exists");
            let broken_conversation = conversation_service_v2()
                .build_conversation_snapshot_from_meta(&current, Vec::new());
            let broken = message_store::ConversationStoredMeta::from_conversation(
                &broken_conversation,
            );
            cached.insert(conversation.id.clone(), broken);
        }

        let appended = test_text_message("assistant", "第三条新消息", &now);
        conversation_service_v2()
            .append_message_to_unarchived_conversation(&state, &conversation.id, &appended)
            .await
            .expect("append message after broken cached meta");

        let stored_messages = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read stored messages")
            .expect("stored messages exist");
        assert_eq!(stored_messages.len(), 3);
        match &stored_messages[0].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "第一条历史"),
            _ => panic!("expected first historical text message"),
        }
        match &stored_messages[1].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "第二条历史"),
            _ => panic!("expected second historical text message"),
        }
        match &stored_messages[2].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "第三条新消息"),
            _ => panic!("expected appended text message"),
        }

        let ready_meta = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready meta")
            .expect("ready meta exists");
        assert_eq!(ready_meta.message_count(), 3);
        assert_eq!(ready_meta.preview_messages().len(), 2);
        assert_eq!(
            ready_meta.preview_messages()[1].text_preview,
            "第三条新消息"
        );
    }

    #[test]
    fn conversation_service_v2_metadata_update_should_preserve_ready_store_message_stats() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-v2-meta-preserve", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "第一条", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "第二条", &now));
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

        let updated = conversation_service_v2()
            .set_title(&state, &conversation.id, "V2字段级标题")
            .expect("set title through v2");
        assert_eq!(updated.title, "V2字段级标题");

        {
            let pending = state
                .conversation_persist_pending
                .lock()
                .expect("lock pending before flush");
            let pending = pending.as_ref().expect("pending metadata persist before flush");
            assert!(pending.conversations.is_empty());
            assert!(pending.metadata_conversation_ids.contains(&conversation.id));
        }

        flush_pending_persists_blocking(&state).expect("flush metadata persist");

        let meta = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready store meta")
            .expect("ready store meta exists");
        assert_eq!(meta.message_count(), 2);
        assert_eq!(meta.body_message_count(), 2);
        assert_eq!(meta.title(), "V2字段级标题");
    }

    #[test]
    fn state_update_conversation_metadata_cached_should_preserve_cached_preview_messages() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-meta-preview-preserve", "active", &now);
        conversation
            .messages
            .push(test_text_message("user", "第一条用户消息", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "第二条助手预览", &now));
        conversation.updated_at = now.clone();
        conversation.last_user_at = Some(now.clone());
        conversation.last_assistant_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush full persist");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        state_update_conversation_metadata_cached(&state, &conversation.id, |cached| {
            cached.title = "只改标题".to_string();
            Ok(())
        })
        .expect("metadata update");

        let meta = state_read_conversation_metadata_cached(&state, &conversation.id)
            .expect("read cached meta");
        assert_eq!(meta.message_count(), 2);
        assert_eq!(meta.body_message_count(), 2);
        assert_eq!(meta.preview_messages().len(), 2);
        assert_eq!(
            meta.preview_messages()[1].text_preview,
            "第二条助手预览"
        );
    }

    #[test]
    fn state_read_conversation_metadata_cached_should_repair_empty_cached_preview_from_ready_store() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-meta-preview-repair", "active", &now);
        conversation
            .messages
            .push(test_text_message("assistant", "缓存坏了也要修回来", &now));
        conversation.updated_at = now.clone();
        conversation.last_assistant_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush full persist");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        {
            let mut cached = state
                .cached_conversation_metadata
                .lock()
                .expect("lock cached conversation metadata");
            let current = cached
                .get(&conversation.id)
                .cloned()
                .expect("cached meta exists");
            let broken_conversation = conversation_service_v2()
                .build_conversation_snapshot_from_meta(&current, Vec::new());
            let broken = message_store::ConversationStoredMeta::from_conversation(
                &broken_conversation,
            );
            cached.insert(conversation.id.clone(), broken);
        }

        let repaired = state_read_conversation_metadata_cached(&state, &conversation.id)
            .expect("read repaired meta");
        assert_eq!(repaired.message_count(), 1);
        assert_eq!(repaired.preview_messages().len(), 1);
        assert_eq!(
            repaired.preview_messages()[0].text_preview,
            "缓存坏了也要修回来"
        );
    }

    #[test]
    fn conversation_service_v2_should_read_conversation_meta_view() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-v2-meta-read", "active", &now);
        conversation.title = "Meta读取标题".to_string();
        conversation.agent_id = DEFAULT_AGENT_ID.to_string();
        conversation.current_todos = vec![ConversationTodoItem {
            content: "检查 meta view".to_string(),
            status: "pending".to_string(),
        }];
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("read v2 meta");

        assert_eq!(meta.id, conversation.id);
        assert_eq!(meta.title, "Meta读取标题");
        assert_eq!(meta.agent_id, DEFAULT_AGENT_ID);
        assert_eq!(meta.current_todos.len(), 1);
    }

    #[test]
    fn assistant_delta_broadcast_conversation_title_should_return_title_for_local_chat() {
        // 钉死：本地普通会话广播 assistantDelta 时附带会话标题（供远程前端通知对齐）。
        // 标题遵循用户配置的 ui_language：这里设为 en-US，构造无标题且时间解析失败的
        // 会话，标题应走 "Untitled conversation" 英文兜底，验证标题生成使用用户配置语言。
        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        config.ui_language = "en-US".to_string();
        state_write_config_cached(&state, &config).expect("write config");

        let mut conversation = test_chat_conversation(
            "title-local-chat",
            "active",
            "not-a-valid-rfc3339-time",
        );
        conversation.title = String::new();
        conversation.agent_id = DEFAULT_AGENT_ID.to_string();
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        let title = assistant_delta_broadcast_conversation_title(&state, &conversation.id);
        assert!(title.is_some(), "本地普通会话应返回会话标题");
        assert!(
            title.unwrap().contains("Untitled conversation"),
            "en-US 配置下无标题会话的标题应走英文兜底文案"
        );
    }

    #[test]
    fn assistant_delta_broadcast_conversation_title_should_return_none_for_non_local_chat() {
        // 钉死：delegate / remote-IM / system-notification 会话不参与本地通知标题，
        // 广播不应附带标题。逐一覆盖判定函数列出的全部过滤分支。
        let state = test_chat_runtime_state();
        let now = now_iso();
        for (conversation_id, kind) in [
            ("title-delegate", CONVERSATION_KIND_DELEGATE),
            ("title-remote-im", CONVERSATION_KIND_REMOTE_IM_CONTACT),
            ("title-system-notification", CONVERSATION_KIND_SYSTEM_NOTIFICATION),
        ] {
            let mut conversation = test_chat_conversation(conversation_id, "active", &now);
            conversation.title = format!("{conversation_id}-标题");
            conversation.conversation_kind = kind.to_string();
            state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

            let title = assistant_delta_broadcast_conversation_title(&state, &conversation.id);
            assert!(
                title.is_none(),
                "{kind} 会话不应返回本地通知标题，conversation_id={conversation_id}"
            );
        }
    }

    #[test]
    fn assistant_delta_broadcast_conversation_title_should_return_none_for_missing_conversation() {
        // 钉死：会话元数据读取失败时广播不附带标题，不能 panic。
        let state = test_chat_runtime_state();
        let title = assistant_delta_broadcast_conversation_title(
            &state,
            "nonexistent-conversation-id",
        );
        assert!(title.is_none(), "读取失败的会话不应返回标题");
    }

    #[test]
    fn conversation_service_v2_should_read_messages_before_and_after_anchor() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conversation-v2-page-read", "active", &now);
        let mut m1 = test_text_message("user", "第一条", &now);
        m1.id = "msg-1".to_string();
        let mut m2 = test_text_message("assistant", "第二条", &now);
        m2.id = "msg-2".to_string();
        let mut m3 = test_text_message("user", "第三条", &now);
        m3.id = "msg-3".to_string();
        let mut m4 = test_text_message("assistant", "第四条", &now);
        m4.id = "msg-4".to_string();
        conversation.messages = vec![m1, m2, m3, m4];
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let before = conversation_service_v2()
            .get_messages_before(&state, &conversation.id, "msg-4", 2)
            .expect("read messages before");
        assert_eq!(before.messages.len(), 2);
        assert_eq!(before.messages[0].id, "msg-2");
        assert_eq!(before.messages[1].id, "msg-3");
        assert!(before.has_more);
        assert!(before.has_more_before);
        assert!(!before.has_more_after);
        assert_eq!(before.first_message_id.as_deref(), Some("msg-2"));
        assert_eq!(before.last_message_id.as_deref(), Some("msg-3"));

        let after = conversation_service_v2()
            .get_messages_after(&state, &conversation.id, "msg-1", 2)
            .expect("read messages after");
        assert_eq!(after.messages.len(), 2);
        assert_eq!(after.messages[0].id, "msg-2");
        assert_eq!(after.messages[1].id, "msg-3");
        assert!(after.has_more);
        assert!(!after.has_more_before);
        assert!(after.has_more_after);
        assert_eq!(after.first_message_id.as_deref(), Some("msg-2"));
        assert_eq!(after.last_message_id.as_deref(), Some("msg-3"));
    }

    /// 新建入口只接受 acp 一个会话类型；其他取值一律忽略，落回普通会话。
    #[tokio::test]
    async fn create_conversation_should_whitelist_acp_conversation_kind() {
        let state = test_chat_runtime_state();
        let create_with_kind = |kind: Option<&str>, title: &str| -> String {
            let created = conversation_service_v2()
                .create_conversation(
                    &state,
                    &CreateUnarchivedConversationInput {
                        api_config_id: None,
                        agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                        title: Some(title.to_string()),
                        copy_source_conversation_id: None,
                        shell_workspaces: None,
                        shell_work_mode: None,
                        shell_work_branch: None,
                        shell_autonomous_mode: None,
                        conversation_kind: kind.map(str::to_string),
                        is_draft: Some(false),
                    },
                )
                .expect("create conversation");
            state_read_conversation_cached(&state, &created.conversation_id)
                .expect("created conversation should exist")
                .conversation_kind
        };

        assert_eq!(
            create_with_kind(Some(CONVERSATION_KIND_ACP), "ACP 会话").as_str(),
            CONVERSATION_KIND_ACP
        );
        // 传 chat、其他真实类型或伪造串，都不能改写会话类型。
        for forged in [
            CONVERSATION_KIND_CHAT,
            CONVERSATION_KIND_DELEGATE,
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            "random-kind",
            "  ACP  ",
        ] {
            assert_eq!(
                create_with_kind(Some(forged), "伪造类型").as_str(),
                CONVERSATION_KIND_CHAT,
                "传入 {forged:?} 应被忽略"
            );
        }
        assert_eq!(
            create_with_kind(None, "未指定").as_str(),
            CONVERSATION_KIND_CHAT
        );
    }

    #[tokio::test]
    async fn conversation_service_v2_should_create_and_delete_conversation() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");
        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    title: Some("V2创建会话".to_string()),
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: Some("isolated_worktree".to_string()),
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(false), conversation_kind: None,
                },
            )
            .expect("create conversation through v2");

        let created_conversation = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("created conversation should exist");
        assert_eq!(created_conversation.title, "V2创建会话");
        assert_eq!(created_conversation.agent_id, DEFAULT_AGENT_ID);
        assert_eq!(created_conversation.shell_work_mode, "worktree");
        assert_eq!(created_conversation.shell_workspace_path, None);
        assert_eq!(created_conversation.shell_workspaces.len(), 1);
        assert_eq!(
            created_conversation.shell_workspaces[0].level,
            SHELL_WORKSPACE_LEVEL_MAIN
        );
        assert_eq!(
            created_conversation.shell_workspaces[0].path,
            terminal_path_for_user(&state.llm_workspace_path)
        );
        assert_eq!(
            created_conversation.shell_workspaces[0].access,
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        );
        let store_paths = message_store::message_store_paths(
            &state.data_path,
            &created.conversation_id,
        )
        .expect("created conversation store paths");
        let immediate_message = test_text_message("user", "创建后立即发送", &now_iso());
        conversation_service_v2()
            .append_message_to_unarchived_conversation(
                &state,
                &created.conversation_id,
                &immediate_message,
            )
            .await
            .expect("new conversation should accept an immediate first message");
        assert!(message_store::chat_store_read_message_by_id(
            &store_paths,
            &immediate_message.id,
        )
        .expect("read immediate first message")
        .is_some());
        assert!(!state
            .cached_conversation_dirty_ids
            .lock()
            .expect("read dirty ids after immediate append")
            .contains(&created.conversation_id));
        if let Some(pending) = state
            .conversation_persist_pending
            .lock()
            .expect("read pending persists after immediate append")
            .as_ref()
        {
            assert!(!pending.conversations.contains_key(&created.conversation_id));
            assert!(!pending
                .metadata_conversation_ids
                .contains(&created.conversation_id));
        }

        let legacy_collision_id = "conversation-v2-create-with-legacy-artifact";
        let mut legacy_collision = test_chat_conversation(legacy_collision_id, "active", &now_iso());        legacy_collision.title = "生产新建忽略旧 artifact".to_string();
        let legacy_path =
            app_layout_chat_conversation_path(&state.data_path, legacy_collision_id);
        let collision_paths = message_store::message_store_paths(
            &state.data_path,
            legacy_collision_id,
        )
        .expect("collision store paths");
        let collision_shard_dir =
            app_layout_chat_conversations_dir(&state.data_path).join(legacy_collision_id);
        let collision_manifest = collision_shard_dir
            .join(message_store::MESSAGE_STORE_MANIFEST_FILE_NAME);
        let collision_legacy_block = collision_shard_dir
            .join(message_store::MESSAGE_STORE_BLOCKS_DIR_NAME)
            .join("000000.jsonl");
        fs::create_dir_all(&collision_shard_dir).expect("create V2 artifact directory");
        fs::create_dir_all(
            collision_legacy_block
                .parent()
                .expect("legacy block parent"),
        )
        .expect("create V2 block directory");
        fs::write(&legacy_path, "{broken legacy source")
            .expect("write V1 artifact");
        fs::write(&collision_manifest, "{broken V2 manifest")
            .expect("write V2 artifact");
        fs::write(&collision_legacy_block, "legacy V2 block")
            .expect("write V2 block artifact");
        let legacy_before = fs::read(&legacy_path).expect("read V1 artifact before create");
        let manifest_before = fs::read(&collision_manifest).expect("read V2 artifact before create");
        let block_before =
            fs::read(&collision_legacy_block).expect("read V2 block before create");

        state_schedule_conversation_persist(&state, &legacy_collision)
            .expect("schedule new V3 conversation over ignored old artifacts");
        flush_pending_persists_blocking(&state)
            .expect("publish scheduled V3 conversation");

        assert!(message_store::chat_store_read_status(&collision_paths)
            .expect("read collision V3 status")
            .is_some());
        assert_eq!(
            fs::read(&legacy_path).expect("V1 artifact remains after create"),
            legacy_before
        );
        assert_eq!(
            fs::read(&collision_manifest).expect("V2 artifact remains after create"),
            manifest_before
        );
        assert_eq!(
            fs::read(&collision_legacy_block).expect("V2 block remains after create"),
            block_before
        );

        let deleted = conversation_service_v2()
            .delete_conversation(&state, &created.conversation_id)
            .expect("delete conversation through v2");
        assert_eq!(deleted.deleted_conversation_id, created.conversation_id);
    }

    #[test]
    fn conversation_service_v2_should_create_draft_with_fallback_defaults_and_find_it() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: None,
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(true), conversation_kind: None,
                },
            )
            .expect("create draft with fallback defaults");

        let draft = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("draft conversation should exist");
        assert!(draft.is_draft, "draft flag should be set on creation");
        assert!(draft.title.is_empty(), "draft title should stay empty");
        assert!(!draft.agent_id.is_empty(), "draft agent should fall back to default");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &created.conversation_id)
            .expect("read draft meta view");
        assert!(meta.is_draft, "is_draft must survive the shard meta roundtrip");

        let found =
            find_existing_draft_conversation_id(&state).expect("find existing draft");
        assert_eq!(
            found.as_deref(),
            Some(created.conversation_id.as_str()),
            "singleton query should locate the only unarchived draft"
        );
    }

    #[test]
    fn conversation_service_v2_should_ignore_dangling_assistant_agent_id_for_draft() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        // 模拟历史遗留：kv 里残留一个已被删除的人格 id（悬空值）。
        // 助理人格恒为内置 default-agent，该悬空值既不能阻断草稿创建，也不能被采用。
        state_service_set_assistant_agent_id(&state, "persona-deleted")
            .expect("write dangling assistant agent id");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: None,
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(true), conversation_kind: None,
                },
            )
            .expect("draft creation must not fail on a dangling assistant agent id");

        let draft = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("draft conversation should exist");
        assert_eq!(
            draft.agent_id, DEFAULT_AGENT_ID,
            "draft must always use the built-in default assistant, ignoring the dangling kv value"
        );
    }

    #[test]
    fn conversation_service_v2_should_create_draft_with_explicit_agent() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        let mut custom_agent = default_agent();
        custom_agent.id = "persona-inherited".to_string();
        custom_agent.name = "继承人格".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), custom_agent, default_user_persona()],
        )
        .expect("write agents");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some("persona-inherited".to_string()),
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(true), conversation_kind: None,
                },
            )
            .expect("create draft with explicit inherited agent");

        let draft = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("draft conversation should exist");
        assert_eq!(
            draft.agent_id, "persona-inherited",
            "draft must inherit the explicitly passed agent (current conversation persona)"
        );
    }

    #[test]
    fn conversation_service_v2_should_keep_normal_create_non_draft() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: None, conversation_kind: None,
                },
            )
            .expect("create normal conversation");

        let conversation = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("conversation should exist");
        assert!(!conversation.is_draft, "normal create must not set draft flag");
        let found =
            find_existing_draft_conversation_id(&state).expect("find draft after normal create");
        assert!(found.is_none(), "normal conversation must not be treated as draft");
    }

    #[tokio::test]
    async fn conversation_service_v2_should_promote_draft_on_first_user_message_and_create_next_draft()
    {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: None,
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(true), conversation_kind: None,
                },
            )
            .expect("create draft with fallback defaults");

        let now = now_iso();
        conversation_service_v2()
            .append_user_message(
                &state,
                &UserMessageAppendInput {
                    conversation_id: created.conversation_id.clone(),
                    message: test_text_message("user", "第一条消息，转正", &now),
                    memory_recall_ids: Vec::new(),
                },
            )
            .await
            .expect("append user message should promote draft");

        let promoted = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("read promoted conversation");
        assert!(
            !promoted.is_draft,
            "draft must be cleared after first user message is persisted"
        );
        let promoted_meta = conversation_service_v2()
            .get_conversation_meta(&state, &created.conversation_id)
            .expect("read promoted meta view");
        assert!(
            !promoted_meta.is_draft,
            "is_draft=false must be written back to storage meta"
        );

        let next_draft = find_existing_draft_conversation_id(&state)
            .expect("find next draft after promotion");
        assert!(
            next_draft.is_some() && next_draft.as_deref() != Some(created.conversation_id.as_str()),
            "a fresh backup draft should exist after promotion"
        );
        if let Some(next_draft_id) = next_draft {
            let next_meta = conversation_service_v2()
                .get_conversation_meta(&state, &next_draft_id)
                .expect("read next draft meta");
            assert!(next_meta.is_draft, "backup draft must keep is_draft=true");
            assert_eq!(
                next_meta.agent_id, promoted_meta.agent_id,
                "backup draft should inherit agent"
            );
        }
    }

    #[test]
    fn draft_should_reset_team_mode_to_single_on_open() {
        let state = test_chat_runtime_state();
        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(true), conversation_kind: None,
                },
            )
            .expect("create draft conversation");

        // 模拟上次在草稿里选过初始队员
        state_update_conversation_metadata_cached(&state, &created.conversation_id, |conversation| {
            conversation.team.pending_member_agents = vec!["agent-a".to_string()];
            Ok(())
        })
        .expect("seed draft team state");

        reset_draft_team_state(&state, &created.conversation_id).expect("reset draft team state");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &created.conversation_id)
            .expect("read draft meta after reset");
        assert!(
            meta.team.pending_member_agents.is_empty(),
            "草稿的预选队员必须清空"
        );
    }

    #[test]
    fn conversation_service_v2_should_reject_unknown_draft_agent() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        // 草稿人格必须存在于当前组织：不存在的人格必须拒绝
        let result = validate_draft_agent(&state, "agent-not-exists");
        assert!(result.is_err(), "unknown agent must be rejected");
    }

    #[test]
    fn conversation_service_v2_should_create_independent_worktree_conversation() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    title: Some("独立工作树会话".to_string()),
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: Some(SHELL_WORK_MODE_INDEPENDENT_WORKTREE.to_string()),
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: Some(false), conversation_kind: None,
                },
            )
            .expect("create independent worktree conversation");

        let conversation = state_read_conversation_cached(&state, &created.conversation_id)
            .expect("created conversation should exist");
        assert_eq!(
            conversation.shell_work_mode,
            SHELL_WORK_MODE_WORKTREE
        );
    }

    #[test]
    fn conversation_service_v2_should_reject_isolated_worktree_for_read_only_workspace() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let result = conversation_service_v2().create_conversation(
            &state,
            &CreateUnarchivedConversationInput {
                api_config_id: None,
                agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                title: Some("只读隔离会话".to_string()),
                copy_source_conversation_id: None,
                shell_workspaces: Some(vec![ShellWorkspaceConfig {
                    id: "main-workspace".to_string(),
                    name: "测试 Git 根".to_string(),
                    path: terminal_path_for_user(&state.llm_workspace_path),
                    level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                    access: SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string(),
                    built_in: false,
                }]),
                shell_work_mode: Some(SHELL_WORK_MODE_ISOLATED_WORKTREE.to_string()),
                shell_work_branch: None,
                shell_autonomous_mode: None,
                is_draft: Some(false), conversation_kind: None,
            },
        );

        match result {
            Ok(_) => panic!("read-only workspace must reject isolated worktree mode"),
            Err(error) => assert_eq!(error, "工作树至少需要审批权限。"),
        }
    }

    #[test]
    fn conversation_service_v2_should_reject_independent_worktree_for_read_only_workspace() {
        let state = test_chat_runtime_state();
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&state.llm_workspace_path)
            .output()
            .expect("initialize git workspace");
        assert!(git_init.status.success(), "git init should succeed");

        let result = conversation_service_v2().create_conversation(
            &state,
            &CreateUnarchivedConversationInput {
                api_config_id: None,
                agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                title: Some("只读独立工作树会话".to_string()),
                copy_source_conversation_id: None,
                shell_workspaces: Some(vec![ShellWorkspaceConfig {
                    id: "main-workspace".to_string(),
                    name: "测试 Git 根".to_string(),
                    path: terminal_path_for_user(&state.llm_workspace_path),
                    level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                    access: SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string(),
                    built_in: false,
                }]),
                shell_work_mode: Some(SHELL_WORK_MODE_INDEPENDENT_WORKTREE.to_string()),
                shell_work_branch: None,
                shell_autonomous_mode: None,
                is_draft: Some(false), conversation_kind: None,
            },
        );

        match result {
            Ok(_) => panic!("read-only workspace must reject independent worktree mode"),
            Err(error) => assert_eq!(error, "工作树至少需要审批权限。"),
        }
    }

    #[test]
    fn isolated_worktree_should_require_git_repository_root() {
        let temp_root = std::env::temp_dir().join(format!(
            "eca-isolated-worktree-root-test-{}",
            Uuid::new_v4()
        ));
        let git_root = temp_root.join("repo");
        let nested_path = git_root.join("nested");
        let plain_path = temp_root.join("plain");
        std::fs::create_dir_all(&nested_path).expect("create nested Git path");
        std::fs::create_dir_all(&plain_path).expect("create plain path");
        let git_init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&git_root)
            .output()
            .expect("initialize Git repository");
        assert!(git_init.status.success(), "git init should succeed");

        assert!(validate_isolated_worktree_root(&git_root.to_string_lossy()).is_ok());
        let nested_error = validate_isolated_worktree_root(&nested_path.to_string_lossy())
            .expect_err("Git repository subdirectory must be rejected");
        assert!(nested_error.contains("必须选择 Git 仓库根目录"));
        let plain_error = validate_isolated_worktree_root(&plain_path.to_string_lossy())
            .expect_err("non-Git directory must be rejected");
        assert!(plain_error.contains("需要 Git 仓库根目录"));

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn build_unarchived_conversation_record_from_runtime_should_refresh_profile_snapshot() {
        let state = test_chat_runtime_state();
        memory_store_upsert_drafts(
            &state.data_path,
            &[MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "本地用户长期偏好结构化回复".to_string(),
                reasoning: "创建会话前已存在画像记忆".to_string(),
                tags: vec![
                    "本地用户".to_string(),
                    USER_PERSONA_ID.to_string(),
                    "用户要求".to_string(),
                ],
                owner_agent_id: None,
            }],
        )
        .expect("seed profile memory");
        let agents = state_read_agents_cached(&state).expect("read agents");
        let assistant_agent_id =
            state_service_get_assistant_agent_id(&state).expect("read agent id");

        let conversation = build_unarchived_conversation_record_from_runtime(
            &state.data_path,
            &agents,
            &assistant_agent_id,
            "api-1",
            DEFAULT_AGENT_ID,
            "新会话",
        );

        assert!(conversation.user_profile_snapshot.contains("<user_profile_snapshot>"));
        assert!(conversation.user_profile_snapshot.contains("本地用户长期偏好结构化回复"));
    }

    #[test]
    fn conversation_service_v2_should_allow_import_snapshot_via_privileged_method() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-import-overwrite", "active", &now);
        conversation.title = "导入后的会话".to_string();
        conversation.current_todos = vec![ConversationTodoItem {
            content: "导入待办".to_string(),
            status: "in_progress".to_string(),
        }];
        conversation.messages.push(test_text_message("user", "第一条导入消息", &now));
        conversation
            .messages
            .push(test_text_message("assistant", "第二条导入消息", &now));
        conversation.updated_at = now.clone();
        conversation.last_user_at = Some(now.clone());
        conversation.last_assistant_at = Some(now.clone());

        conversation_service_v2()
            .import_conversation_snapshot(
                &state,
                "import-job-test",
                "test_import",
                "测试导入覆写",
                &conversation,
            )
            .expect("privileged import overwrite should succeed");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("conversation should be cached after import overwrite");
        assert_eq!(cached.title, "导入后的会话");
        assert_eq!(cached.messages.len(), 2);
        assert_eq!(cached.current_todos.len(), 1);

        flush_pending_persists_blocking(&state).expect("flush imported conversation");
        let persisted = conversation_service_v2()
            .read_persisted_conversation(&state, &conversation.id)
            .expect("read persisted imported conversation");
        assert_eq!(persisted.title, "导入后的会话");
        assert_eq!(persisted.messages.len(), 2);
    }

    #[test]
    fn conversation_service_v2_should_allow_export_sync_snapshot_via_privileged_method() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-export-sync-overwrite", "active", &now);
        conversation.title = "同步回灌后的会话".to_string();
        conversation.messages.push(test_text_message("user", "同步消息A", &now));
        conversation.messages.push(test_text_message("assistant", "同步消息B", &now));

        conversation_service_v2()
            .sync_replace_conversation_snapshot(
                &state,
                "sync-job-test",
                "test_sync",
                "测试导出同步回灌",
                &conversation,
            )
            .expect("privileged export sync overwrite should succeed");

        let cached = state_read_conversation_cached(&state, &conversation.id)
            .expect("conversation should be cached after sync overwrite");
        assert_eq!(cached.title, "同步回灌后的会话");
        assert_eq!(cached.messages.len(), 2);

        flush_pending_persists_blocking(&state).expect("flush sync conversation");
        let persisted = conversation_service_v2()
            .read_persisted_conversation(&state, &conversation.id)
            .expect("read persisted sync conversation");
        assert_eq!(persisted.title, "同步回灌后的会话");
        assert_eq!(persisted.messages.len(), 2);
    }

    #[test]
    fn conversation_service_v2_should_reject_privileged_overwrite_without_audit_fields() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-v2-invalid-audit", "active", &now);

        let err = conversation_service_v2()
            .import_conversation_snapshot(&state, "", "operator", "reason", &conversation)
            .expect_err("missing job id should be rejected");
        assert!(err.contains("jobId"));

        let err = conversation_service_v2()
            .sync_replace_conversation_snapshot(&state, "job", "", "reason", &conversation)
            .expect_err("missing operator should be rejected");
        assert!(err.contains("operator"));
    }

    fn test_v2_single_tool_group_result(call_id: &str, tool_name: &str) -> (Value, Value) {
        let assistant_tool_event = serde_json::json!({
            "role": "assistant",
            "reasoning_content": "先调用工具",
            "tool_calls": [{
                "id": call_id,
                "type": "function",
                "function": {
                    "name": tool_name,
                    "arguments": "{\"path\":\"README.md\"}"
                }
            }]
        });
        let tool_result_event = serde_json::json!({
            "role": "tool",
            "tool_call_id": call_id,
            "content": "tool result"
        });
        (assistant_tool_event, tool_result_event)
    }

    #[test]
    fn conversation_service_v2_should_forbid_tool_append_after_final_text_committed() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-tool-append-closed", "active", &now);
        let mut assistant = test_text_message("assistant", "已经有最终正文", &now);
        assistant.id = "assistant-final".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        conversation.messages.push(assistant);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let (assistant_tool_event, tool_result_event) =
            test_v2_single_tool_group_result("call-v2-1", "read_file");
        let err = conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-final".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect_err("final text should close tool append");

        assert!(err.contains("MSG_TOOL_APPEND_CLOSED"));
    }

    #[test]
    fn conversation_service_v2_should_append_tool_to_last_assistant_without_final_text() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-tool-append-open", "active", &now);
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.id = "assistant-open".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        conversation.messages.push(assistant);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let (assistant_tool_event, tool_result_event) =
            test_v2_single_tool_group_result("call-v2-2", "read_file");
        let append = conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-open".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect("tool append should succeed");

        assert_eq!(append.assistant_message_id, "assistant-open");
        assert_eq!(append.tool_event_count, 2);
        assert!(!append.tool_append_closed);

        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-open")
            .expect("read updated assistant message");
        assert_eq!(stored.tool_call.as_ref().map(Vec::len), Some(2));
        assert!(
            stored.parts.is_empty(),
            "开放组（未提交 final text）落盘为纯工具行组，读回是未闭合组语义：无正文 part"
        );
    }

    #[test]
    fn conversation_service_v2_should_keep_multiple_results_for_same_tool_call_id() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-tool-append-duplicate", "active", &now);
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.id = "assistant-duplicate".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        conversation.messages.push(assistant);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let (assistant_tool_event, pending_result) =
            test_v2_single_tool_group_result("call-v2-dup", "exec");
        conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-duplicate".to_string(),
                    assistant_tool_event: assistant_tool_event.clone(),
                    tool_result_event: pending_result,
                },
            )
            .expect("pending append should succeed");

        let real_result = serde_json::json!({
            "role": "tool",
            "tool_call_id": "call-v2-dup",
            "content": "真实结果"
        });
        let append = conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-duplicate".to_string(),
                    assistant_tool_event,
                    tool_result_event: real_result,
                },
            )
            .expect("real append should succeed");

        // call 组只写一次，两次结果都保留，由消费端取最后一条。
        assert_eq!(append.tool_event_count, 3);
        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-duplicate")
            .expect("read updated assistant message");
        let events = stored.tool_call.unwrap_or_default();
        assert_eq!(events.len(), 3);
        assert_eq!(
            events
                .iter()
                .filter(|event| event.get("role").and_then(Value::as_str) == Some("tool"))
                .count(),
            2
        );
    }

    #[test]
    fn conversation_service_v2_should_keep_completed_tool_round_when_compaction_message_is_appended()
    {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-compaction-keeps-tool-round", "active", &now);
        let mut user = test_text_message("user", "连续检查两个目标", &now);
        user.id = "user-before-tool-rounds".to_string();
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.id = "assistant-tool-rounds".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        conversation.messages = vec![user, assistant];
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        // 第一轮未超限，已经正式写入聚合 assistant 消息。
        let (mut first_assistant_event, first_tool_result) =
            test_v2_single_tool_group_result("call-round-1", "read_file");
        first_assistant_event["content"] = serde_json::json!("第一轮工具检查已经完成。");
        conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-tool-rounds".to_string(),
                    assistant_tool_event: first_assistant_event,
                    tool_result_event: first_tool_result,
                },
            )
            .expect("persist first completed tool round");

        // 第二轮命中写入前压缩闸门；此时压缩读取必须先看到已持久化的第一轮。
        let before_compaction = conversation_service_v2()
            .get_conversation_prompt_context(&state, &conversation.id)
            .expect("read prompt context before compaction");
        let before_assistant = before_compaction
            .messages
            .iter()
            .find(|message| message.id == "assistant-tool-rounds")
            .expect("completed tool round should be visible before compaction");
        let before_events = before_assistant
            .tool_call
            .as_ref()
            .expect("completed tool history before compaction");
        assert_eq!(before_events.len(), 2);
        assert_eq!(
            before_events[0]
                .get("tool_calls")
                .and_then(Value::as_array)
                .and_then(|calls| calls.first())
                .and_then(|call| call.get("id"))
                .and_then(Value::as_str),
            Some("call-round-1")
        );
        assert_eq!(
            before_events[1].get("tool_call_id").and_then(Value::as_str),
            Some("call-round-1")
        );
        assert_eq!(
            before_events[1].get("content").and_then(Value::as_str),
            Some("tool result")
        );

        let compaction_source = conversation_service_v2()
            .read_archive_pipeline_last_block_conversation(&state, &conversation.id)
            .expect("read compaction source after completed tool round");
        let compaction_assistant = compaction_source
            .messages
            .iter()
            .find(|message| message.id == "assistant-tool-rounds")
            .expect("tool-stage assistant message should be retained for compaction");
        assert_eq!(
            compaction_assistant
                .tool_call
                .as_ref()
                .and_then(|events| events.first())
                .and_then(|event| event.get("content"))
                .and_then(Value::as_str),
            Some("第一轮工具检查已经完成。")
        );
        let preserved_dialogue = collect_block_preserved_dialogue(
            &compaction_source.messages,
            "用户",
            "助手",
            PreservedDialogueBudget::Tokens(10_000),
        );
        assert!(preserved_dialogue.contains("助手：第一轮工具检查已经完成。"));
        assert!(!preserved_dialogue.contains("tool result"));

        let compression_message = build_compaction_message(
            "第一轮工具检查已经完成。",
            Some("工具调度压缩"),
            "force_context_usage_90",
            Some("用户：连续检查两个目标\n助手：第一轮工具检查已经完成。"),
            &[],
        );
        conversation_service_v2()
            .persist_compaction_message(&state, &conversation, &compression_message, None)
            .expect("append compaction message");

        let stored_assistant = conversation_service_v2()
            .get_raw_message_by_id(&state, &conversation.id, "assistant-tool-rounds")
            .expect("completed tool round should remain after compaction append");
        let stored_events = stored_assistant
            .tool_call
            .as_ref()
            .expect("completed tool history after compaction append");
        assert_eq!(stored_events, before_events);

        let snapshot = conversation_service_v2()
            .get_conversation_snapshot(&state, &conversation.id)
            .expect("read conversation after compaction append");
        assert_eq!(
            snapshot
                .messages
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "user-before-tool-rounds",
                "assistant-tool-rounds",
                compression_message.id.as_str(),
            ]
        );
    }

    #[test]
    fn conversation_service_v2_should_preserve_final_text_verbatim() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-final-text-open", "active", &now);
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.id = "assistant-final-open".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        assistant.tool_call = Some(vec![serde_json::json!({
            "role": "assistant",
            "tool_calls": [{
                "id": "call-final-open",
                "type": "function",
                "function": {
                    "name": "read_file",
                    "arguments": "{}"
                }
            }]
        }), serde_json::json!({
            "role": "tool",
            "tool_call_id": "call-final-open",
            "content": "tool result"
        })]);
        conversation.messages.push(assistant);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let final_text = "\n```python\ndef hello():\n    return True\n```\n";
        let append = conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-final-open".to_string(),
                    final_text: final_text.to_string(),
                    reasoning_text: Some("  这是最终思考  ".to_string()),
                    provider_meta_patch: Some(serde_json::json!({
                        "usage": { "outputTokens": 12 }
                    })),
                    meme_annotations: None,
                },
            )
            .expect("final text append should succeed");

        assert!(append.final_text_committed);
        assert!(append.tool_append_closed);

        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-final-open")
            .expect("read updated assistant message");
        match &stored.parts[0] {
            MessagePart::Text {
                text,
                reasoning_content,
            } => {
                assert_eq!(text, final_text);
                assert_eq!(reasoning_content.as_deref(), Some("  这是最终思考  "));
            }
            _ => panic!("expected text part"),
        }
        assert_eq!(stored.tool_call.as_ref().map(Vec::len), Some(2));
        assert_eq!(
            stored
                .provider_meta
                .as_ref()
                .and_then(|value| value.get("usage"))
                .and_then(|value| value.get("outputTokens"))
                .and_then(Value::as_u64),
            Some(12)
        );
    }

    #[test]
    fn merge_last_tool_call_usage_should_derive_meta_from_tool_call_events() {
        let tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "tool_calls": [],
                "u": [1000, 30, 0, 0],
            }),
            serde_json::json!({"role": "tool", "tool_call_id": "a"}),
            serde_json::json!({
                "role": "assistant",
                "tool_calls": [],
                "u": [2500, 45, 800, 0],
            }),
        ]);
        let mut meta = Some(serde_json::json!({"dispatchElapsedMs": 12}));
        merge_last_tool_call_usage_into_provider_meta(&mut meta, &tool_call, Some(10000));
        let merged = meta.expect("meta present");
        assert_eq!(merged["providerPromptTokens"].as_u64(), Some(2500), "取最后一个带用量的事件");
        assert_eq!(merged["effectivePromptTokens"].as_u64(), Some(2500));
        assert_eq!(
            merged["effectivePromptSource"].as_str(),
            Some("provider_tool_round")
        );
        assert_eq!(merged["contextUsagePercent"].as_u64(), Some(25));
        assert_eq!(
            merged["contextWindowTokens"].as_u64(),
            Some(10000),
            "u 里没有窗口，窗口由调用方给的兜底值补齐"
        );

        // 已有真实用量（最终 call 写入）时不覆盖
        let mut meta = Some(serde_json::json!({"providerPromptTokens": 999}));
        merge_last_tool_call_usage_into_provider_meta(&mut meta, &tool_call, Some(10000));
        assert_eq!(
            meta.unwrap()["providerPromptTokens"].as_u64(),
            Some(999),
            "不覆盖已有真实用量"
        );

        // 旧数据/外部补丁写入 0 或 null 时不算有效用量，仍应从工具事件恢复
        for stale_meta in [
            serde_json::json!({"providerPromptTokens": 0}),
            serde_json::json!({"providerPromptTokens": null}),
            serde_json::json!({"providerPromptTokens": "not-a-number"}),
        ] {
            let mut meta = Some(stale_meta);
            merge_last_tool_call_usage_into_provider_meta(&mut meta, &tool_call, Some(10000));
            let merged = meta.expect("meta present");
            assert_eq!(
                merged["providerPromptTokens"].as_u64(),
                Some(2500),
                "0/null/非数字视为无有效用量，从工具事件恢复"
            );
            assert_eq!(
                merged["effectivePromptSource"].as_str(),
                Some("provider_tool_round")
            );
        }

        // 事件只有 u、也没有兜底窗口：占用率算不出真值，跳过而不是派生出错误比例。
        let tool_call_u_only = Some(vec![serde_json::json!({
            "role": "assistant",
            "tool_calls": [],
            "u": [1200, 30, 0, 0],
        })]);
        let mut meta = Some(serde_json::json!({}));
        merge_last_tool_call_usage_into_provider_meta(&mut meta, &tool_call_u_only, None);
        assert!(
            meta.as_ref().and_then(|m| m.get("contextUsageRatio")).is_none(),
            "拿不到窗口时不写入 contextUsageRatio"
        );
        assert!(
            meta.as_ref().and_then(|m| m.get("providerPromptTokens")).is_none(),
            "拿不到窗口时不写入 providerPromptTokens（不留下半套字段）"
        );

        // 同一份 u，给了兜底窗口就必须全写：中断收尾走的就是这条。
        let mut meta = Some(serde_json::json!({}));
        merge_last_tool_call_usage_into_provider_meta(&mut meta, &tool_call_u_only, Some(128000));
        let merged = meta.expect("meta present");
        assert_eq!(merged["providerPromptTokens"].as_u64(), Some(1200));
        assert_eq!(merged["contextWindowTokens"].as_u64(), Some(128000));
        assert_eq!(
            merged["contextUsagePercent"].as_u64(),
            Some(1),
            "1200/128000 = 0.9375%，四舍五入为 1"
        );
    }

    #[test]
    fn stop_chat_partial_should_append_final_text_and_keep_persisted_tool_events() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-stop-append-final", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-stop-append".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap assistant should succeed");

        let (assistant_tool_event, mut tool_result_event) =
            test_v2_single_tool_group_result("call-stop-append", "apply_patch");
        // 工具结果落盘时带备份记录号：打断不得把它覆盖掉。
        tool_result_event["metadata"] = serde_json::json!({
            "backup_record_id": "backup-stop-append",
            "changed_files": ["README.md"]
        });
        conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-stop-append".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect("tool append should succeed");

        let before = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-stop-append")
            .expect("read message before stop");
        let before_tool_call = before.tool_call.clone().expect("tool call present");
        assert_eq!(before_tool_call.len(), 2, "落库工具事件应为调用行加结果行");

        // 流式缓存里的工具事件是展示副本，不带 metadata。打断只写正文，
        // 不得用它回头覆盖已经按 id 落盘的工具结果。
        let stream_cached_tool_history = vec![
            serde_json::json!({
                "role": "assistant",
                "content": Value::Null,
                "tool_calls": [{
                    "id": "call-stop-append",
                    "type": "function",
                    "function": { "name": "apply_patch", "arguments": "{\"path\":\"README.md\"}" }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-stop-append",
                "content": "tool result"
            }),
        ];
        let partial_text = "先看看这个文件：";
        let stop_result = conversation_service_v2()
            .persist_stop_chat_partial_message(
                &state,
                Some(conversation.id.as_str()),
                DEFAULT_AGENT_ID,
                partial_text,
                "",
                "",
                &stream_cached_tool_history,
                Some("assistant-stop-append"),
            )
            .expect("stop chat partial should succeed");
        assert!(stop_result.persisted, "打断应当落盘");
        assert_eq!(
            stop_result
                .assistant_message
                .as_ref()
                .map(|message| message.id.as_str()),
            Some("assistant-stop-append"),
            "落盘仍写在原来那条 assistant 消息上"
        );

        let after = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-stop-append")
            .expect("read message after stop");
        assert_eq!(
            after.tool_call.as_ref(),
            Some(&before_tool_call),
            "打断不得改动已落盘的工具事件：数量、tool_call_id、metadata 都要保持不变"
        );
        let after_text = after.parts.iter().find_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(after_text, Some(partial_text), "正文取自流式缓存那部分");
    }

    /// 中断收尾（`PersistedRef` → `provider_meta_patch: None`）只能靠工具事件回填用量。
    ///
    /// 工具事件现在只落 `u = [输入, 输出, 缓存读, 缓存写]`，没有 `usage` 对象、
    /// 也没有窗口。这条测试锁的就是：只带 `u` 时用量仍然能取到，
    /// 窗口由会话选中 API 配置补齐，占用率算得出来。
    #[test]
    fn stop_chat_partial_should_recover_usage_from_u_only_tool_events() {
        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        config.expert_api_config_id = "provider-a::model-a".to_string();
        // 测试用配置的窗口是 128_000。
        config.api_configs = vec![test_model_api_config("provider-a::model-a")];
        state_write_config_cached(&state, &config).expect("write config");

        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-stop-u-only", "active", &now);
        conversation.preferred_api_config_id = Some("provider-a::model-a".to_string());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-u-only".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap assistant should succeed");

        // 工具轮用量：只有四元组，形状与 `tool_event_projection` 落的完全一致。
        let assistant_tool_event = serde_json::json!({
            "role": "assistant",
            "content": Value::Null,
            "u": [1200, 30, 0, 0],
            "tool_calls": [{
                "id": "call-u-only",
                "type": "function",
                "function": { "name": "read_file", "arguments": "{\"path\":\"README.md\"}" }
            }]
        });
        let tool_result_event = serde_json::json!({
            "role": "tool",
            "tool_call_id": "call-u-only",
            "content": "tool result"
        });
        conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-u-only".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect("tool append should succeed");

        // 中断：正文只写半截，provider_meta_patch 为 None——用量只能从工具事件回填。
        conversation_service_v2()
            .persist_stop_chat_partial_message(
                &state,
                Some(conversation.id.as_str()),
                DEFAULT_AGENT_ID,
                "写到一半被打断",
                "",
                "",
                &[],
                Some("assistant-u-only"),
            )
            .expect("stop chat partial should succeed");

        let message = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-u-only")
            .expect("read message after stop");
        let meta = message
            .provider_meta
            .as_ref()
            .expect("中断后必须留下 provider_meta");
        assert_eq!(
            meta["providerPromptTokens"].as_u64(),
            Some(1200),
            "只带 u 的工具事件必须能把输入用量回填出来，实际 meta: {meta}"
        );
        assert_eq!(
            meta["contextWindowTokens"].as_u64(),
            Some(128_000),
            "u 里没有窗口，必须回落到会话选中 API 配置的窗口"
        );
        assert_eq!(
            meta["contextUsagePercent"].as_u64(),
            Some(1),
            "1200/128000 = 0.9375%，四舍五入为 1"
        );
    }

    #[test]
    fn conversation_service_v2_should_bootstrap_then_append_tool_and_final_text() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-v2-bootstrap-open", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        let bootstrap = conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-bootstrap".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap assistant should succeed");

        assert!(bootstrap.created);
        assert_eq!(bootstrap.assistant_message_id, "assistant-bootstrap");

        let (assistant_tool_event, tool_result_event) =
            test_v2_single_tool_group_result("call-v2-bootstrap", "read_file");
        let tool_append = conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-bootstrap".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect("tool append after bootstrap should succeed");
        assert_eq!(tool_append.tool_event_count, 2);

        let final_append = conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-bootstrap".to_string(),
                    final_text: "bootstrap 完成正文".to_string(),
                    reasoning_text: Some("bootstrap 完成思考".to_string()),
                    provider_meta_patch: None,
                    meme_annotations: Some(vec![MemeAnnotation {
                        meme: ":坏笑:".to_string(),
                        path: "E:/fake/坏笑.webp".to_string(),
                    }]),
                },
            )
            .expect("final append after bootstrap should succeed");
        assert!(final_append.final_text_committed);

        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-bootstrap")
            .expect("read bootstrapped assistant");
        assert_eq!(stored.tool_call.as_ref().map(Vec::len), Some(2));
        match &stored.parts[0] {
            MessagePart::Text {
                text,
                reasoning_content,
            } => {
                assert_eq!(text, "bootstrap 完成正文");
                assert_eq!(reasoning_content.as_deref(), Some("bootstrap 完成思考"));
            }
            _ => panic!("expected text part"),
        }
        assert_eq!(stored.meme_annotations.as_ref().map(Vec::len), Some(1));
        assert_eq!(
            stored
                .meme_annotations
                .as_ref()
                .and_then(|items| items.first())
                .map(|item| item.meme.as_str()),
            Some(":坏笑:")
        );
    }

    #[test]
    fn conversation_service_v2_should_bootstrap_compaction_preserved_tools_without_final_text() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-v2-bootstrap-preserved-tools", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let preserved_assistant_text = "我先读取仓库状态，再根据结果继续。";
        let preserved_reasoning_text = "需要先调用 exec 获取 git status。";
        let preserved_events = vec![
            serde_json::json!({
                "role": "assistant",
                "content": preserved_assistant_text,
                "reasoning_content": preserved_reasoning_text,
                "tool_calls": [{
                    "id": "call-v2-preserved",
                    "type": "function",
                    "function": {
                        "name": "exec",
                        "arguments": "{\"command\":\"git status --short\"}"
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": "call-v2-preserved",
                "content": " M src-tauri/src/features/chat/tests.rs"
            }),
        ];

        let bootstrap = conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-bootstrap-preserved".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: Some(CompactionPreservedMessages::new(
                        preserved_assistant_text,
                        preserved_reasoning_text,
                        preserved_events.clone(),
                    )),
                },
            )
            .expect("bootstrap preserved assistant should succeed");

        assert!(bootstrap.created);
        let stored_before_final = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-bootstrap-preserved")
            .expect("read preserved bootstrapped assistant before final");
        let stored_before_tool_events = stored_before_final
            .tool_call
            .as_ref()
            .expect("preserved tool history should exist");
        assert_eq!(stored_before_tool_events.len(), 2);
        assert_eq!(
            stored_before_tool_events[0].get("content").and_then(Value::as_str),
            Some(preserved_assistant_text)
        );
        assert_eq!(
            stored_before_tool_events[0]
                .get("reasoning_content")
                .and_then(Value::as_str),
            Some(preserved_reasoning_text)
        );
        assert_eq!(
            stored_before_tool_events[0]
                .get("tool_calls")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(1)
        );
        assert_eq!(
            stored_before_tool_events[1]
                .get("tool_call_id")
                .and_then(Value::as_str),
            Some("call-v2-preserved")
        );
        assert_eq!(
            stored_before_tool_events[1].get("role").and_then(Value::as_str),
            Some("tool")
        );
        assert!(stored_before_final.extra_text_blocks.is_empty());
        assert!(
            stored_before_final.parts.is_empty(),
            "开放组（未提交 final text）落盘为纯工具行组，读回是未闭合组语义：无正文 part"
        );

        let final_append = conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-bootstrap-preserved".to_string(),
                    final_text: "压缩续调后的最终正文".to_string(),
                    reasoning_text: Some("压缩续调后的最终思考".to_string()),
                    provider_meta_patch: None,
                    meme_annotations: None,
                },
            )
            .expect("final append after preserved bootstrap should succeed");
        assert!(final_append.final_text_committed);

        let stored_after_final = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-bootstrap-preserved")
            .expect("read preserved bootstrapped assistant after final");
        let stored_after_tool_events = stored_after_final
            .tool_call
            .as_ref()
            .expect("preserved tool history should remain after final");
        assert_eq!(stored_after_tool_events.len(), 2);
        assert_eq!(
            stored_after_tool_events[0].get("content").and_then(Value::as_str),
            Some(preserved_assistant_text)
        );
        assert_eq!(
            stored_after_tool_events[0]
                .get("reasoning_content")
                .and_then(Value::as_str),
            Some(preserved_reasoning_text)
        );
        match &stored_after_final.parts[0] {
            MessagePart::Text {
                text,
                reasoning_content,
            } => {
                assert_eq!(text, "压缩续调后的最终正文");
                assert_eq!(reasoning_content.as_deref(), Some("压缩续调后的最终思考"));
            }
            _ => panic!("expected text part"),
        }
    }

    #[test]
    fn conversation_service_v2_should_bootstrap_delegate_in_delegate_store() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let entry = delegate_store_create_delegate(
            &state.data_path,
            &DelegateCreateInput {
                kind: "delegate".to_string(),
                conversation_id: "root-conversation".to_string(),
                parent_delegate_id: None,
                source_agent_id: "source-agent".to_string(),
                target_agent_id: DEFAULT_AGENT_ID.to_string(),
                title: "委托启动测试".to_string(),
                why: "验证委托会话启动".to_string(),
                goal: "初始化助理消息".to_string(),
                todo: "写入会话".to_string(),
                prompt: String::new(),
                notify_assistant_when_done: false,
                call_stack: Vec::new(),
            },
        )
        .expect("create delegate record");
        let mut conversation =
            test_chat_conversation(&entry.delegate_id, "active", &now);
        conversation.conversation_kind = CONVERSATION_KIND_DELEGATE.to_string();
        conversation.root_conversation_id = Some(entry.conversation_id.clone());
        conversation.delegate_id = Some(entry.delegate_id.clone());
        conversation
            .messages
            .push(test_text_message("user", "执行委托任务", &now));
        delegate_conversation_store_write(&state.data_path, &conversation)
            .expect("persist delegate conversation");

        let bootstrap = conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-delegate-bootstrap".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap delegate assistant should succeed");

        assert!(bootstrap.created);
        let stored = delegate_runtime_thread_conversation_get(&state, &conversation.id)
            .expect("read delegate conversation")
            .expect("delegate conversation should remain in delegate store");
        assert!(stored
            .messages
            .iter()
            .any(|message| message.id == "assistant-delegate-bootstrap"));
        assert!(conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .is_err());
    }

    #[test]
    fn delegate_block_page_should_read_remote_reply_process_from_contact_conversation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut root = test_chat_conversation("root-conversation", "active", &now);
        root.messages
            .push(test_text_message("user", "远程来的问题", &now));
        root.messages
            .push(test_text_message("assistant", "应答正文", &now));
        let trigger_id = root.messages[0].id.clone();
        let reply_id = root.messages[1].id.clone();
        state_schedule_conversation_persist(&state, &root).expect("persist root conversation");

        let delegate = delegate_store_create_delegate(
            &state.data_path,
            &DelegateCreateInput {
                kind: "remote_im_reply".to_string(),
                conversation_id: root.id.clone(),
                parent_delegate_id: None,
                source_agent_id: DEFAULT_AGENT_ID.to_string(),
                target_agent_id: DEFAULT_AGENT_ID.to_string(),
                title: "远程应答".to_string(),
                why: "验证归档读取应答委托".to_string(),
                goal: "读到这轮过程".to_string(),
                todo: "读取".to_string(),
                prompt: String::new(),
                notify_assistant_when_done: false,
                call_stack: Vec::new(),
            },
        )
        .expect("create delegate record");
        // 应答委托不写自己的会话正文（173b781be）；这里刻意不建委托目录，模拟真实形态
        let mut snapshot = delegate_snapshot_from_entry(&delegate, None);
        snapshot.process_message_ids = vec![trigger_id.clone(), reply_id.clone()];
        snapshot.message_count = 2;
        delegate_snapshot_cache_write(&state.data_path, snapshot).expect("write delegate snapshot");

        let page = get_delegate_conversation_block_page_inner(
            GetConversationBlockPageInput {
                conversation_id: delegate.delegate_id.clone(),
                block_id: None,
            },
            &state,
        )
        .expect("应答委托的过程应当可读，而不是报委托不存在");

        assert_eq!(page.messages.len(), 2);
        assert_eq!(page.blocks.len(), 1);
        assert_eq!(page.messages[0].id, trigger_id);
        assert_eq!(page.messages[1].id, reply_id);
        assert!(!page.has_prev_block);
        assert!(!page.has_next_block);
    }

    #[test]
    fn delegate_block_page_should_still_reject_unknown_delegate_conversation() {
        let state = test_chat_runtime_state();
        let error = get_delegate_conversation_block_page_inner(
            GetConversationBlockPageInput {
                conversation_id: "delegate-不存在".to_string(),
                block_id: None,
            },
            &state,
        )
        .expect_err("不存在的委托仍须报错");
        assert!(error.contains("Delegate conversation not found."), "实际错误：{error}");
    }

    #[test]
    fn delegate_fast_request_should_append_atomically_and_be_readable_as_misc_work() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let root_conversation =
            test_chat_conversation("root-conversation", "active", &now);
        state_schedule_conversation_persist(&state, &root_conversation)
            .expect("persist root conversation");
        let delegate = delegate_store_create_delegate(
            &state.data_path,
            &DelegateCreateInput {
                kind: "remote_im_reply".to_string(),
                conversation_id: root_conversation.id.clone(),
                parent_delegate_id: None,
                source_agent_id: DEFAULT_AGENT_ID.to_string(),
                target_agent_id: DEFAULT_AGENT_ID.to_string(),
                title: "远程应答".to_string(),
                why: "验证应答委托杂务".to_string(),
                goal: "记录回复改写".to_string(),
                todo: "执行改写".to_string(),
                prompt: String::new(),
                notify_assistant_when_done: false,
                call_stack: Vec::new(),
            },
        )
        .expect("create delegate record");
        delegate_runtime_thread_create(&state, &delegate, None, None, None)
            .expect("create delegate runtime thread");
        let turn = build_fast_request_turn(
            FAST_REQUEST_KIND_REMOTE_IM_REPLY_DECISION,
            "压缩请求",
            "压缩结果",
            true,
            None,
            Some("quick-model".to_string()),
            Some(25),
        );

        assert!(delegate_runtime_thread_append_fast_request(
            &state,
            &delegate.delegate_id,
            turn,
        )
        .expect("append delegate fast request"));

        let turns = conversation_service_v2()
            .get_conversation_fast_request_turns(&state, &delegate.delegate_id)
            .expect("read delegate fast requests");
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].kind, FAST_REQUEST_KIND_REMOTE_IM_REPLY_DECISION);
        assert_eq!(turns[0].response_text, "压缩结果");
    }

    #[tokio::test]
    async fn conversation_service_v2_should_refresh_preview_after_appending_final_text() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-v2-preview-refresh-final-text", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        conversation_service_v2()
            .append_user_message(
                &state,
                &UserMessageAppendInput {
                    conversation_id: conversation.id.clone(),
                    message: test_text_message("user", "你会rust语言吗", &now),
                    memory_recall_ids: Vec::new(),
                },
            )
            .await
            .expect("append user message");

        conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-preview-refresh".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap assistant should succeed");

        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        let meta_before = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready meta before final text")
            .expect("ready meta exists before final text");
        assert_eq!(meta_before.preview_messages().len(), 1);
        assert_eq!(
            meta_before.preview_messages()[0].text_preview,
            "你会rust语言吗"
        );

        conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-preview-refresh".to_string(),
                    final_text: "会。Rust 是一门系统级编程语言。".to_string(),
                    reasoning_text: None,
                    provider_meta_patch: None,
                    meme_annotations: None,
                },
            )
            .expect("append final text");

        let meta_after = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready meta after final text")
            .expect("ready meta exists after final text");
        assert_eq!(meta_after.preview_messages().len(), 2);
        assert_eq!(
            meta_after.preview_messages()[1].text_preview,
            "会。Rust 是一门系统级编程语言。"
        );
    }

    #[test]
    fn conversation_service_v2_should_close_tool_append_after_empty_final_commit() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-v2-empty-final-close", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");

        conversation_service_v2()
            .bootstrap_streaming_assistant_message(
                &state,
                &AssistantMessageBootstrapInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-empty-final".to_string(),
                    speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                    created_at: Some(now.clone()),
                    provider_meta_patch: None,
                    compaction_preserved_messages: None,
                },
            )
            .expect("bootstrap assistant should succeed");

        let final_append = conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-empty-final".to_string(),
                    final_text: String::new(),
                    reasoning_text: None,
                    provider_meta_patch: None,
                    meme_annotations: None,
                },
            )
            .expect("empty final text should still commit");
        assert!(final_append.final_text_committed);
        assert!(final_append.tool_append_closed);

        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-empty-final")
            .expect("read assistant message");
        match &stored.parts[0] {
            MessagePart::Text {
                text,
                reasoning_content,
            } => {
                assert!(text.is_empty());
                assert_eq!(reasoning_content.as_deref(), None);
            }
            _ => panic!("expected text part"),
        }
        assert_eq!(
            stored
                .provider_meta
                .as_ref()
                .and_then(|value| value.get("streamFinalCommitted"))
                .and_then(Value::as_bool),
            Some(true)
        );

        let (assistant_tool_event, tool_result_event) =
            test_v2_single_tool_group_result("call-v2-empty-final", "read_file");
        let err = conversation_service_v2()
            .append_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-empty-final".to_string(),
                    assistant_tool_event,
                    tool_result_event,
                },
            )
            .expect_err("empty final commit should close further tool append");

        assert!(err.contains("MSG_TOOL_APPEND_CLOSED"));
    }

    #[test]
    fn conversation_service_v2_should_allow_final_text_append_on_non_tail_assistant() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v2-final-text-non-tail", "active", &now);
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.id = "assistant-non-tail".to_string();
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        let user_tail = test_text_message("user", "后面还有用户消息", &now);
        conversation.messages.push(assistant);
        conversation.messages.push(user_tail);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let append = conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id: conversation.id.clone(),
                    assistant_message_id: "assistant-non-tail".to_string(),
                    final_text: "按 ID 写入成功".to_string(),
                    reasoning_text: None,
                    provider_meta_patch: None,
                    meme_annotations: None,
                },
            )
            .expect("non-tail assistant should still be writable by id");

        assert!(append.final_text_committed);
        assert_eq!(append.assistant_message_id, "assistant-non-tail");

        let stored = conversation_service_v2()
            .read_message_by_id(&state, &conversation.id, "assistant-non-tail")
            .expect("read updated assistant message");
        match &stored.parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "按 ID 写入成功"),
            _ => panic!("expected text part"),
        }
    }

    #[test]
    fn state_schedule_conversation_delete_should_remove_memory_chat_index_item() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-memory-delete", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("schedule persist");

        state_schedule_conversation_delete(&state, &conversation.id).expect("schedule delete");

        let chat_index = state_read_chat_index_cached(&state).expect("read memory chat index");
        assert!(chat_index.conversations.is_empty());
        assert!(!app_layout_chat_dir(&state.data_path).join("index.json").exists());
    }

    #[test]
    fn conversation_delete_should_not_be_overwritten_by_waiting_metadata_update() {
        let state = std::sync::Arc::new(test_chat_runtime_state());
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-delete-metadata-race", "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("schedule persist");

        let mutation_gate = conversation_mutation_gate(&state.data_path, &conversation.id)
            .expect("mutation gate");
        let guard = mutation_gate.lock().expect("hold mutation gate");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let state_for_update = std::sync::Arc::clone(&state);
        let conversation_id = conversation.id.clone();
        let metadata_update = std::thread::spawn(move || {
            started_tx.send(()).expect("notify metadata update start");
            let result = state_update_conversation_metadata_cached(
                &state_for_update,
                &conversation_id,
                |cached| {
                    cached.title = "must-not-resurrect".to_string();
                    Ok(())
                },
            );
            result_tx.send(result).expect("return metadata update result");
        });
        started_rx.recv().expect("wait metadata update start");
        assert!(matches!(result_rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));

        state_schedule_conversation_delete(&state, &conversation.id).expect("schedule delete while holding gate");
        drop(guard);
        let result = result_rx.recv().expect("wait metadata update result");
        metadata_update.join().expect("join metadata update");
        assert!(result.is_err());
        assert!(state_read_conversation_metadata_cached(&state, &conversation.id).is_err());
        assert!(state.cached_deleted_conversation_ids.lock().expect("read deleted ids").contains(&conversation.id));
        let pending = state.conversation_persist_pending.lock().expect("read pending delete");
        assert!(pending.as_ref().expect("pending exists").deleted_conversation_ids.contains(&conversation.id));
    }

    #[test]
    fn conversation_delete_should_not_be_overwritten_by_waiting_shell_workspace_direct_write() {
        let state = std::sync::Arc::new(test_chat_runtime_state());
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-delete-workspace-race", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");

        let mutation_gate = conversation_mutation_gate(&state.data_path, &conversation.id)
            .expect("mutation gate");
        let guard = mutation_gate.lock().expect("hold mutation gate");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let state_for_write = std::sync::Arc::clone(&state);
        let conversation_id = conversation.id.clone();
        let workspace_path = state.llm_workspace_path.to_string_lossy().to_string();
        let direct_write = std::thread::spawn(move || {
            started_tx.send(()).expect("notify direct write start");
            let result = state_write_conversation_shell_workspace_metadata_direct(
                &state_for_write,
                &conversation_id,
                vec![ShellWorkspaceConfig {
                    id: "main".to_string(),
                    name: "main".to_string(),
                    path: workspace_path,
                    level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                    access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                    built_in: false,
                }],
            );
            result_tx.send(result).expect("return direct write result");
        });
        started_rx.recv().expect("wait direct write start");
        assert!(matches!(result_rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));

        state_schedule_conversation_delete(&state, &conversation.id)
            .expect("schedule delete while holding gate");
        drop(guard);
        let result = result_rx.recv().expect("wait direct write result");
        direct_write.join().expect("join direct write");

        assert!(result.is_err());
        assert!(state_read_conversation_metadata_cached(&state, &conversation.id).is_err());
        assert!(state
            .cached_deleted_conversation_ids
            .lock()
            .expect("read deleted ids")
            .contains(&conversation.id));
        let pending = state
            .conversation_persist_pending
            .lock()
            .expect("read pending delete");
        assert!(pending
            .as_ref()
            .expect("pending exists")
            .deleted_conversation_ids
            .contains(&conversation.id));
    }

    #[tokio::test]
    async fn update_unarchived_conversation_by_id_should_publish_v3_message_replacements() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-v3-generic-message-update", "active", &now);
        let mut message = test_text_message("assistant", "待更新工具审查", &now);
        message.id = "tool-review-message".to_string();
        message.tool_call = Some(vec![serde_json::json!({
            "tool_call_id": "call-v3-review",
            "content": "原始结果"
        })]);
        conversation.messages.push(message);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        conversation_service_v2()
            .update_unarchived_conversation_by_id(&state, &conversation.id, |updated| {
                updated.messages[0].tool_call.as_mut().expect("tool call")[0]["content"] =
                    serde_json::Value::String("已审查结果".to_string());
                Ok(())
            })
            .await
            .expect("update v3 message");

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let stored = message_store::chat_store_read_message_by_id(
            &paths,
            "tool-review-message",
        )
        .expect("read stored message")
        .expect("stored message exists");
        assert_eq!(
            stored.tool_call.as_ref().expect("stored tool call")[0]["content"],
            serde_json::Value::String("已审查结果".to_string())
        );
    }

    #[tokio::test]
    async fn update_latest_summary_title_should_keep_summary_title_consistent_in_v3() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation(
            "conversation-summary-title-consistency",
            "active",
            &now,
        );
        let mut summary = test_text_message("assistant", "旧摘要正文", &now);
        summary.id = "summary-message".to_string();
        summary.provider_meta = Some(serde_json::json!({
            "message_meta": {
                "kind": "context_compaction",
                "title": "旧标题",
                "schemaVersion": 1,
            }
        }));
        let mut user = test_text_message("user", "你好", &now);
        user.id = "user-message".to_string();
        conversation.messages.push(summary);
        conversation.messages.push(user);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        let changed = conversation_service_v2()
            .update_latest_summary_title(&state, &conversation.id, "新标题")
            .await
            .expect("update summary title");
        assert!(changed);

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let stored =
            message_store::chat_store_read_message_by_id(&paths, "summary-message")
                .expect("read stored summary message")
                .expect("summary message exists");
        assert_eq!(
            stored.provider_meta.as_ref().expect("provider meta")["message_meta"]["title"],
            serde_json::Value::String("新标题".to_string())
        );
        let persisted = message_store::chat_store_read_meta(&paths)
            .expect("read persisted meta")
            .expect("persisted meta exists");
        assert_eq!(persisted.latest_summary_title().as_deref(), Some("新标题"));
        let cached = state
            .cached_conversation_metadata
            .lock()
            .expect("lock cached metadata")
            .get(&conversation.id)
            .cloned()
            .expect("cached meta exists");
        assert_eq!(cached.latest_summary_title().as_deref(), Some("新标题"));
        let meta_view = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("read meta view");
        assert_eq!(meta_view.latest_summary_title.as_deref(), Some("新标题"));
    }

    #[tokio::test]
    async fn full_refresh_should_read_updated_summary_title() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation(
            "conversation-summary-title-full-refresh",
            "active",
            &now,
        );
        let mut summary = test_text_message("assistant", "摘要正文", &now);
        summary.id = "full-refresh-summary".to_string();
        summary.provider_meta = Some(serde_json::json!({
            "message_meta": {"kind": "context_compaction", "title": "刷新前标题", "schemaVersion": 1}
        }));
        conversation.messages.push(summary);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        conversation_service_v2()
            .update_latest_summary_title(&state, &conversation.id, "刷新后标题")
            .await
            .expect("update summary title");

        let summaries = conversation_service_v2()
            .list_unarchived_conversation_summaries(&state)
            .expect("list unarchived summaries")
            .summaries;
        let target = summaries
            .iter()
            .find(|item| item.conversation_id == conversation.id)
            .expect("conversation in full list");
        assert_eq!(target.summary_title.as_deref(), Some("刷新后标题"));
    }

    #[tokio::test]
    async fn replacing_non_latest_summary_message_should_not_override_latest_summary_title() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation(
            "conversation-summary-title-preserve",
            "active",
            &now,
        );
        let mut older = test_text_message("assistant", "旧摘要", &now);
        older.id = "older-summary".to_string();
        older.provider_meta = Some(serde_json::json!({
            "message_meta": {"kind": "context_compaction", "title": "旧标题", "schemaVersion": 1}
        }));
        let mut newer = test_text_message("assistant", "新摘要", &now);
        newer.id = "newer-summary".to_string();
        newer.provider_meta = Some(serde_json::json!({
            "message_meta": {"kind": "context_compaction", "title": "最新标题", "schemaVersion": 1}
        }));
        conversation.messages.push(older);
        conversation.messages.push(newer);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        conversation_service_v2()
            .update_unarchived_conversation_by_id(&state, &conversation.id, |updated| {
                let target = updated
                    .messages
                    .iter_mut()
                    .find(|message| message.id == "older-summary")
                    .expect("older summary exists");
                target.provider_meta = Some(serde_json::json!({
                    "message_meta": {"kind": "context_compaction", "title": "被改写", "schemaVersion": 1}
                }));
                Ok(())
            })
            .await
            .expect("replace older summary");

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let persisted = message_store::chat_store_read_meta(&paths)
            .expect("read persisted meta")
            .expect("persisted meta exists");
        assert_eq!(
            persisted.latest_summary_title().as_deref(),
            Some("最新标题")
        );
    }

    #[test]
    fn batch_provider_meta_patch_should_publish_final_summary_title() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation(
            "conversation-summary-title-batch",
            "active",
            &now,
        );
        let mut summary = test_text_message("assistant", "摘要正文", &now);
        summary.id = "batch-summary".to_string();
        summary.provider_meta = Some(serde_json::json!({
            "message_meta": {"kind": "context_compaction", "title": "原始标题", "schemaVersion": 1}
        }));
        let mut user = test_text_message("user", "你好", &now);
        user.id = "batch-user".to_string();
        conversation.messages.push(summary);
        conversation.messages.push(user);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        conversation_service_v2()
            .patch_message_provider_meta_batch(
                &state,
                &MessageProviderMetaBatchPatchInput {
                    conversation_id: conversation.id.clone(),
                    items: vec![
                        MessageProviderMetaPatchItem {
                            message_id: "batch-summary".to_string(),
                            provider_meta: Some(serde_json::json!({
                                "message_meta": {"kind": "context_compaction", "title": "批量新标题", "schemaVersion": 1}
                            })),
                        },
                        MessageProviderMetaPatchItem {
                            message_id: "batch-user".to_string(),
                            provider_meta: Some(serde_json::json!({"custom": true})),
                        },
                    ],
                },
            )
            .expect("batch patch provider meta");

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let persisted = message_store::chat_store_read_meta(&paths)
            .expect("read persisted meta")
            .expect("persisted meta exists");
        assert_eq!(
            persisted.latest_summary_title().as_deref(),
            Some("批量新标题")
        );
    }

    #[tokio::test]
    async fn replacing_plain_message_should_keep_summary_title_and_derived_fields() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation(
            "conversation-summary-title-plain-replace",
            "active",
            &now,
        );
        let mut summary = test_text_message("assistant", "摘要正文", &now);
        summary.id = "plain-summary".to_string();
        summary.provider_meta = Some(serde_json::json!({
            "message_meta": {"kind": "context_compaction", "title": "原标题", "schemaVersion": 1}
        }));
        let mut user = test_text_message("user", "很短", &now);
        user.id = "plain-user".to_string();
        conversation.messages.push(summary);
        conversation.messages.push(user);
        write_conversation_shard(&state.data_path, &conversation).expect("write v2 conversation");
        message_store::chat_metadata_store_run_v3_migration(&state.data_path)
            .expect("migrate conversation to v3");

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        let before = message_store::chat_store_read_meta(&paths)
            .expect("read persisted meta before")
            .expect("persisted meta exists before");

        conversation_service_v2()
            .update_unarchived_conversation_by_id(&state, &conversation.id, |updated| {
                let target = updated
                    .messages
                    .iter_mut()
                    .find(|message| message.id == "plain-user")
                    .expect("plain user message exists");
                target.parts = vec![MessagePart::Text {
                    text: "这是一条长很多的普通用户消息".to_string(),
                    reasoning_content: None,
                }];
                Ok(())
            })
            .await
            .expect("replace plain message");

        let after = message_store::chat_store_read_meta(&paths)
            .expect("read persisted meta after")
            .expect("persisted meta exists after");
        assert_eq!(
            after.latest_summary_title().as_deref(),
            before.latest_summary_title().as_deref()
        );
        assert_eq!(after.latest_summary_title().as_deref(), Some("原标题"));
        assert_eq!(after.body_text_length(), before.body_text_length() + 12);
        assert_eq!(after.last_message_id(), before.last_message_id());
        assert_eq!(after.message_count(), before.message_count());
    }

    #[test]
    fn pending_worker_snapshot_taken_before_delete_should_not_rewrite_conversation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-delete-worker-full-race", "active", &now);
        start_conversation_persist_worker(&state).expect("start persist worker");

        let mutation_gate = conversation_mutation_gate(&state.data_path, &conversation.id)
            .expect("mutation gate");
        let guard = mutation_gate.lock().expect("hold mutation gate");
        state_schedule_conversation_persist(&state, &conversation).expect("schedule full persist");
        for _ in 0..100 {
            if state
                .conversation_persist_pending
                .lock()
                .expect("read pending")
                .is_none()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(state
            .conversation_persist_pending
            .lock()
            .expect("pending snapshot taken")
            .is_none());

        state_schedule_conversation_delete(&state, &conversation.id)
            .expect("schedule delete after worker took snapshot");
        drop(guard);
        for _ in 0..100 {
            let pending_is_empty = state
                .conversation_persist_pending
                .lock()
                .expect("read pending")
                .is_none();
            let delete_flushed = !state
                .cached_deleted_conversation_ids
                .lock()
                .expect("read deleted ids")
                .contains(&conversation.id);
            if pending_is_empty && delete_flushed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        assert!(state
            .conversation_persist_pending
            .lock()
            .expect("pending delete flushed")
            .is_none());
        assert!(!app_layout_chat_conversations_dir(&state.data_path)
            .join(&conversation.id)
            .exists());
        assert!(state_read_chat_index_cached(&state)
            .expect("read chat index")
            .conversations
            .iter()
            .all(|item| item.id != conversation.id));
    }

    #[test]
    fn pending_worker_metadata_taken_before_delete_should_not_rewrite_conversation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-delete-worker-meta-race", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark persisted");
        start_conversation_persist_worker(&state).expect("start persist worker");

        let mutation_gate = conversation_mutation_gate(&state.data_path, &conversation.id)
            .expect("mutation gate");
        let guard = mutation_gate.lock().expect("hold mutation gate");
        state_update_conversation_metadata_cached(&state, &conversation.id, |cached| {
            cached.title = "must-not-write".to_string();
            Ok(())
        })
        .expect("schedule metadata update");
        for _ in 0..100 {
            if state
                .conversation_persist_pending
                .lock()
                .expect("read pending")
                .is_none()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(state
            .conversation_persist_pending
            .lock()
            .expect("pending metadata taken")
            .is_none());

        state_schedule_conversation_delete(&state, &conversation.id)
            .expect("schedule delete after worker took metadata");
        drop(guard);
        for _ in 0..100 {
            let pending_is_empty = state
                .conversation_persist_pending
                .lock()
                .expect("read pending")
                .is_none();
            let delete_flushed = !state
                .cached_deleted_conversation_ids
                .lock()
                .expect("read deleted ids")
                .contains(&conversation.id);
            if pending_is_empty && delete_flushed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        assert!(state
            .conversation_persist_pending
            .lock()
            .expect("pending delete flushed")
            .is_none());
        assert!(!app_layout_chat_conversations_dir(&state.data_path)
            .join(&conversation.id)
            .exists());
        assert!(state_read_chat_index_cached(&state)
            .expect("read chat index")
            .conversations
            .iter()
            .all(|item| item.id != conversation.id));
    }

    #[test]
    fn resolve_archive_request_by_id_should_allow_missing_department() {
        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        // apiConfigs 是派生数据、不落盘（写盘前清空，读回时按 apiProviders 重算），
        // 所以模型端点必须通过 apiProviders 造，直接改 config.api_configs 会被写读一轮抹掉。
        config.api_providers = vec![ApiProviderConfig {
            id: "api-archive".to_string(),
            name: "归档供应商".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_keys: vec!["k".to_string()],
            models: vec![ApiModelConfig {
                model: "gpt-4o-mini".to_string(),
                ..ApiModelConfig::default()
            }],
            ..ApiProviderConfig::default()
        }];
        config.expert_api_config_id = "api-archive".to_string();
        let expected_api_id = api_endpoint_id("api-archive", "gpt-4o-mini", &default_reasoning_effort());
        write_config(&state.config_path, &config).expect("write config");
        let now = now_iso();
        let mut source = test_chat_conversation("conversation-archive-missing-dept", "active", &now);
        source.agent_id = String::new();
        source.messages = vec![
            test_text_message("user", "第一轮问题", &now),
            test_text_message("assistant", "第一轮回复", &now),
            test_text_message("user", "第二轮问题", &now),
            test_text_message("assistant", "第二轮回复", &now),
        ];
        write_conversation_shard(&state.data_path, &source).expect("write source conversation");

        let (selected_api, _resolved_api, resolved_source, effective_agent_id) =
            conversation_service_v2()
                .resolve_archive_request_conversation_by_id(&state, &source.id)
                .expect("resolve archive request without department");

        assert_eq!(resolved_source.id, source.id);
        assert_eq!(selected_api.id, expected_api_id);
        assert!(effective_agent_id.is_empty());
    }

    #[test]
    fn read_archive_block_page_should_reject_legacy_archive_without_v3_store() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-archive-legacy-page", "active", &now);
        conversation.status = "archived".to_string();
        conversation.archived_at = Some(now.clone());
        conversation.messages = vec![
            test_text_message("user", "第一条", &now),
            test_text_message("assistant", "第二条", &now),
            test_text_message("user", "第三条", &now),
        ];
        let legacy_path =
            app_layout_chat_conversation_path(&state.data_path, &conversation.id);
        fs::create_dir_all(app_layout_chat_conversations_dir(&state.data_path))
            .expect("create conversations dir");
        fs::write(
            &legacy_path,
            serde_json::to_string_pretty(&conversation).expect("serialize legacy archive"),
        )
        .expect("write legacy archive");

        let paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        assert!(
            message_store::chat_store_read_status(&paths)
                .expect("read ready status before archive page")
                .is_none()
        );

        let err = match conversation_service_v2()
            .read_archive_block_page(&state, &conversation.id, None)
        {
            Ok(_) => panic!("legacy archive must not be migrated by production paging"),
            Err(err) => err,
        };

        assert!(err.contains("请先完成消息存储迁移"));
        assert!(message_store::chat_store_read_status(&paths)
            .expect("read status after rejected archive page")
            .is_none());
        assert!(legacy_path.exists());
    }

    #[test]
    fn list_remote_im_contact_conversations_should_skip_missing_conversation() {
        let state = test_chat_runtime_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let now = now_iso();
        let contact = RemoteImContact {
            id: "contact-a".to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "remote-a".to_string(),
            remote_contact_name: "测试群".to_string(),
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
            last_message_at: Some(now),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let items = conversation_service_v2()
            .list_remote_im_contact_conversations(&state)
            .expect("list remote im contact conversations");

        assert!(items.is_empty());
        let persisted = state_service_get_remote_im_contact(&state, "contact-a")
            .expect("read contact")
            .expect("contact exists");
        assert!(persisted.bound_conversation_id.is_none());
    }

    fn seed_session_forward_test_state() -> (AppState, String, String, String) {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut config = AppConfig::default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "remote-channel-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({ "mockSend": true }),
            receive_files: true,
            ..Default::default()
        });
        write_config(&state.config_path, &config).expect("write config");

        let mut agent = default_agent();
        agent.id = DEFAULT_AGENT_ID.to_string();
        agent.name = "通知人格".to_string();
        state_write_agents_cached(&state, &[agent, default_user_persona()])
            .expect("write agents");

        let mut source = test_chat_conversation("source-session", "active", &now);
        source.title = "源会话".to_string();
        source.messages.push(test_text_message("user", "第一条原消息", &now));
        source.messages.push(test_text_message("assistant", "第二条原消息", &now));
        source.last_assistant_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &source).expect("persist source");

        let mut target_local = test_chat_conversation("target-local-session", "active", &now);
        target_local.title = "本地目标".to_string();
        state_schedule_conversation_persist(&state, &target_local).expect("persist local target");

        let contact = RemoteImContact {
            id: "contact-session-a".to_string(),
            channel_id: "remote-channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-user-a".to_string(),
            remote_contact_name: "联系人乙".to_string(),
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
            bound_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            bound_conversation_id: Some("target-remote-session".to_string()),
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: Some(now.clone()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        let mut target_remote = build_conversation_record(
            "",
            DEFAULT_AGENT_ID,
            "联系人会话",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&contact)),
            None,
        );
        target_remote.id = "target-remote-session".to_string();
        target_remote.updated_at = now.clone();
        state_schedule_conversation_persist(&state, &target_remote).expect("persist remote target");
        flush_pending_persists_blocking(&state).expect("flush seeded sessions");

        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        (
            state,
            "source-session".to_string(),
            "target-local-session".to_string(),
            "target-remote-session".to_string(),
        )
    }

    /// 等到目标会话里真的出现 `session_notification`（内容包含 `expected_text`，空串表示不限）。
    ///
    /// 旧实现的条件是「会话里有任意消息就返回」，与「会话里有那条通知」对不上：投递与断言
    /// 之间本来就可能有别的消息先落地（源会话、系统消息、上一轮的残留），于是等到了消息、
    /// 断言却还在等通知，随机变红。这里直接等条件本身。
    ///
    /// 预算按**时间**算而不是按迭代次数：等的是另一线程现建 tokio 运行时再异步写进来的消息，
    /// 机器快的时候若按固定次数 yield，总预算可能只有几十毫秒，等于把随机红从一种换成另一种。
    /// 这里是 2 秒截止，轮询之间让一小会儿（`sleep` 1ms），超时返回最后一次快照，
    /// 让调用方的断言把实际内容打出来。
    fn wait_for_session_notification_matching(
        state: &AppState,
        conversation_id: &str,
        expected_text: &str,
    ) -> Conversation {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut last_error: Option<String> = None;
        let mut last_conversation: Option<Conversation> = None;
        loop {
            match state_read_conversation_cached(state, conversation_id) {
                Ok(conversation) => {
                    let matched = conversation.messages.iter().any(|message| {
                        message
                            .provider_meta
                            .as_ref()
                            .and_then(|meta| meta.get("messageKind"))
                            .and_then(Value::as_str)
                            == Some("session_notification")
                            && message_text_content(message).contains(expected_text)
                    });
                    if matched {
                        return conversation;
                    }
                    last_conversation = Some(conversation);
                    last_error = None;
                }
                Err(err) => last_error = Some(err),
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        match last_conversation {
            Some(conversation) => conversation,
            None => panic!(
                "等待通知超时且读会话一直报错：{}",
                last_error.unwrap_or_default()
            ),
        }
    }

    fn wait_for_session_notification(
        state: &AppState,
        conversation_id: &str,
    ) -> Conversation {
        wait_for_session_notification_matching(state, conversation_id, "")
    }

    /// 断言失败时把目标会话里到底有什么打出来，免得只有一句「通知没写进去」。
    fn describe_conversation_messages(conversation: &Conversation) -> String {
        if conversation.messages.is_empty() {
            return "目标会话一条消息都没有".to_string();
        }
        conversation
            .messages
            .iter()
            .map(|message| {
                let kind = message
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("messageKind"))
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                format!("[{kind}] {}", message_text_content(message))
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    #[test]
    fn list_tool_session_targets_should_include_local_and_remote_sessions() {
        let (state, _source_id, _local_target_id, remote_target_id) = seed_session_forward_test_state();

        let all_items = conversation_service_v2()
            .list_tool_session_targets(&state, None)
            .expect("list session targets");
        assert_eq!(all_items.len(), 3);
        assert!(all_items.iter().any(|item| item.session_id == remote_target_id && item.kind == "remote_im_contact"));
        assert!(all_items.iter().any(|item| item.title == "本地目标" && item.kind == "local_unarchived"));

        let remote_items = conversation_service_v2()
            .list_tool_session_targets(&state, Some("联系人乙"))
            .expect("filter remote session targets");
        assert_eq!(remote_items.len(), 1);
        assert_eq!(remote_items[0].kind, "remote_im_contact");
        assert_eq!(remote_items[0].remote_contact_name.as_deref(), Some("联系人乙"));
        assert_eq!(remote_items[0].channel_name.as_deref(), Some("测试渠道"));
    }

    #[test]
    fn inform_session_should_append_notification_to_local_conversation() {
        let (state, source_id, target_local_id, _remote_target_id) = seed_session_forward_test_state();

        let result = conversation_service_v2()
            .inform_session(&state, &source_id, &target_local_id, "请跟进")
            .expect("inform local session");

        assert!(!result.pushed_to_remote);
        // 本地会话走引导队列：空会话批次先补种初始摘要，通知消息随后写入并激活主助理。
        let target = {
            let mut found = None;
            for _ in 0..60 {
                if let Ok(conversation) = state_read_conversation_cached(&state, &target_local_id) {
                    if let Some(index) = conversation.messages.iter().position(|message| {
                        message
                            .provider_meta
                            .as_ref()
                            .and_then(|meta| meta.get("messageKind"))
                            .and_then(Value::as_str)
                            == Some("session_notification")
                    }) {
                        found = Some(conversation);
                        let _ = index;
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            found.expect("通知消息应写入本地目标会话历史")
        };
        let notification_index = target
            .messages
            .iter()
            .position(|message| {
                message
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("messageKind"))
                    .and_then(Value::as_str)
                    == Some("session_notification")
            })
            .expect("通知消息应写入本地目标会话历史");
        let notification = &target.messages[notification_index];
        assert_eq!(notification.role, "assistant");
        assert_eq!(
            notification.speaker_agent_id.as_deref(),
            Some(SYSTEM_PERSONA_ID)
        );
        match &notification.parts[0] {
            MessagePart::Text { text, .. } => {
                assert_eq!(
                    text,
                    "<details>\n<summary>[源会话·通知人格]</summary>\n请跟进\n</details>"
                );
            }
            _ => panic!("expected text notification"),
        }
    }

    /// 工具链短号出口：目标列表与 get_session 回执都要带出 shortId，且号能反向解析回同一会话。
    #[test]
    fn tool_session_targets_and_get_session_should_expose_short_id() {
        let (state, _source_id, local_target_id, remote_target_id) = seed_session_forward_test_state();
        run_global_short_id_bootstrap(&state).expect("bootstrap short ids");

        let items = conversation_service_v2()
            .list_tool_session_targets(&state, None)
            .expect("list session targets");
        let local_item = items
            .iter()
            .find(|item| item.session_id == local_target_id)
            .expect("本地目标在列表里");
        let remote_item = items
            .iter()
            .find(|item| item.session_id == remote_target_id)
            .expect("远程目标在列表里");
        let local_short_id = local_item.short_id.expect("本地会话要带短号");
        let remote_short_id = remote_item.short_id.expect("远程联系人会话要带短号");

        // 短号必须真的指向这条会话：按号解析回来还是同一个主键。
        assert_eq!(
            resolve_conversation_id_reference(&state, &local_short_id.to_string())
                .expect("resolve local short id"),
            Some(local_target_id.clone())
        );
        assert_eq!(
            resolve_conversation_id_reference(&state, &remote_short_id.to_string())
                .expect("resolve remote short id"),
            Some(remote_target_id.clone())
        );

        let value = builtin_get_session(
            &state,
            "agent-1::source-session",
            GetSessionToolArgs { keyword: None },
        )
        .expect("get_session 回执");
        let rows = value.as_array().expect("回执是数组");
        let local_row = rows
            .iter()
            .find(|row| row["shortId"] == serde_json::json!(local_short_id))
            .expect("回执里有本地目标");
        assert_eq!(
            local_row["sessionId"],
            serde_json::json!(local_short_id.to_string()),
            "回执 sessionId 优先使用短号字符串，杜绝长 UUID"
        );
        assert_eq!(
            local_row["shortId"],
            serde_json::json!(local_short_id),
            "回执要带出可寻址的短号"
        );
        assert!(local_row.get("kind").is_some(), "原有字段不许被删");
        let remote_row = rows
            .iter()
            .find(|row| row["shortId"] == serde_json::json!(remote_short_id))
            .expect("回执里有远程目标");
        assert_eq!(
            remote_row["sessionId"],
            serde_json::json!(remote_short_id.to_string())
        );

        let receipt_text = provider_tool_output_from_value("get_session", &value);
        assert!(
            receipt_text.contains(&format!("#{local_short_id}")),
            "给模型与界面的回执文本必须带出 #{local_short_id} 短号：{receipt_text}"
        );
        assert!(
            receipt_text.contains(&format!("#{remote_short_id}")),
            "给模型与界面的回执文本必须带出 #{remote_short_id} 短号：{receipt_text}"
        );
        assert!(
            !receipt_text.contains(&local_target_id),
            "给模型与界面的回执文本绝对禁止露出 36 位长 UUID：{receipt_text}"
        );
        assert!(
            !receipt_text.contains(&remote_target_id),
            "给模型与界面的回执文本绝对禁止露出 36 位长 UUID：{receipt_text}"
        );
    }

    /// inform_session 传纯数字短号：工具入口先解析成主键，通知照常写进目标会话。
    #[test]
    fn inform_session_tool_should_resolve_numeric_short_id() {
        let (state, _source_id, local_target_id, _remote_target_id) = seed_session_forward_test_state();
        run_global_short_id_bootstrap(&state).expect("bootstrap short ids");
        let short_id = conversation_service_v2()
            .list_tool_session_targets(&state, None)
            .expect("list session targets")
            .into_iter()
            .find(|item| item.session_id == local_target_id)
            .and_then(|item| item.short_id)
            .expect("本地目标要有短号");

        let result = builtin_inform_session(
            &state,
            "agent-1::source-session",
            InformSessionToolArgs {
                session_id: short_id.to_string(),
                content: "短号投递".to_string(),
            },
        )
        .expect("按短号投递");

        assert_eq!(
            result["session_id"],
            serde_json::json!(short_id.to_string()),
            "回执里的会话标识必须优先使用短号引用，杜绝长 UUID"
        );
        let receipt_text = provider_tool_output_from_value("inform_session", &result);
        assert!(
            !receipt_text.contains(&local_target_id),
            "inform_session 回执文本严禁泄露底层长 UUID：{receipt_text}"
        );
        let target = wait_for_session_notification_matching(&state, &local_target_id, "短号投递");
        assert!(
            target.messages.iter().any(|message| {
                message
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("messageKind"))
                    .and_then(Value::as_str)
                    == Some("session_notification")
                    && message_text_content(message).contains("短号投递")
            }),
            "通知要写进短号解析出的目标会话：{}",
            describe_conversation_messages(&target)
        );

        // 号不存在时如实报错，不拿原值硬投。
        let err = builtin_inform_session(
            &state,
            "agent-1::source-session",
            InformSessionToolArgs {
                session_id: "987654".to_string(),
                content: "短号投递".to_string(),
            },
        )
        .expect_err("不存在的短号必须失败");
        assert_eq!(err, "未找到目标会话: 987654");
    }

    #[test]
    fn inform_session_should_append_notification_to_remote_contact_conversation() {
        let (state, source_id, _target_local_id, remote_target_id) = seed_session_forward_test_state();

        let result = conversation_service_v2()
            .inform_session(&state, &source_id, &remote_target_id, "同步一下")
            .expect("inform remote session");

        assert!(!result.pushed_to_remote);
        let target = wait_for_session_notification(&state, &remote_target_id);
        assert_eq!(target.messages.len(), 1);
        match &target.messages[0].parts[0] {
            MessagePart::Text { text, .. } => {
                assert_eq!(
                    text,
                    "<details>\n<summary>[源会话·通知人格]</summary>\n同步一下\n</details>"
                );
            }
            _ => panic!("expected text notification"),
        }
    }

    /// 给任意测试 state 挂一个绑定联系人的远程联系人会话，返回该会话 id。
    /// `mock_error` 非空时渠道被配置成「一被调用发送就报错」，用来证明发送没有被调用：
    /// 若内容真的外发了，错误里必然带渠道错误文案，而不是来源校验的拒绝文案。
    fn seed_remote_contact_target(state: &AppState, mock_error: Option<&str>) -> String {
        let now = now_iso();
        let credentials = match mock_error {
            Some(message) => serde_json::json!({ "mockSendError": message }),
            None => serde_json::json!({ "mockSend": true }),
        };
        let mut config = state_read_config_cached(state).unwrap_or_default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "remote-channel-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials,
            receive_files: true,
            ..Default::default()
        });
        write_config(&state.config_path, &config).expect("write config");

        let contact = RemoteImContact {
            id: "contact-session-a".to_string(),
            channel_id: "remote-channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "remote-user-a".to_string(),
            remote_contact_name: "联系人乙".to_string(),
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
            bound_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            bound_conversation_id: Some("target-remote-session".to_string()),
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: Some(now.clone()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        let mut target_remote = build_conversation_record(
            "",
            DEFAULT_AGENT_ID,
            "联系人会话",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&contact)),
            None,
        );
        target_remote.id = "target-remote-session".to_string();
        target_remote.updated_at = now;
        state_schedule_conversation_persist(state, &target_remote).expect("persist remote target");
        flush_pending_persists_blocking(state).expect("flush remote target");
        state_service_upsert_remote_im_contact(state, &contact).expect("write contact");
        target_remote.id
    }

    /// 造一个用户自己开的追问会话：side_chat，但没有队伍身份。
    fn persist_user_side_chat(state: &AppState, parent_id: &str, conversation_id: &str) -> String {
        let now = now_iso();
        let mut conversation = test_chat_conversation(conversation_id, "active", &now);
        conversation.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        conversation.parent_conversation_id = Some(parent_id.to_string());
        state_schedule_conversation_persist(state, &conversation).expect("persist side chat");
        flush_pending_persists_blocking(state).expect("flush side chat");
        conversation_id.to_string()
    }

    fn mounted_all_tools(assembly: &RuntimeToolAssembly) -> Vec<String> {
        assembly
            .tool_definitions
            .iter()
            .map(|tool| tool.name.clone())
            .collect()
    }

    fn session_notification_message_count(state: &AppState, conversation_id: &str) -> usize {
        state_read_conversation_cached(state, conversation_id)
            .map(|conversation| {
                conversation
                    .messages
                    .iter()
                    .filter(|message| {
                        message
                            .provider_meta
                            .as_ref()
                            .and_then(|meta| meta.get("messageKind"))
                            .and_then(Value::as_str)
                            == Some("session_notification")
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    /// 断言目标会话没有收到任何会话通知消息：投递被拒绝时不应该留下写入痕迹。
    fn assert_no_session_notification(state: &AppState, conversation_id: &str) {
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(
            session_notification_message_count(state, conversation_id),
            0,
            "目标会话不该收到通知消息，conversation_id={conversation_id}"
        );
    }

    #[test]
    fn retired_session_tools_should_not_mount_for_any_role() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let leader_tools = mounted_all_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        assert!(
            !leader_tools.iter().any(|name| name == "inform_session"),
            "队长会话也不该挂已退役的 inform_session：{leader_tools:?}"
        );
        assert!(
            !leader_tools.iter().any(|name| name == "get_session"),
            "队长会话也不该挂已退役的 get_session：{leader_tools:?}"
        );

        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let member_tools = mounted_all_tools(&team_assembly(&state, &team_session_id(&member_id)));
        assert!(
            member_tools.iter().any(|name| name == "team_report"),
            "队员会话应保留 team_report：{member_tools:?}"
        );
        assert!(
            !member_tools.iter().any(|name| name == "inform_session"),
            "队员会话不该挂已退役的 inform_session：{member_tools:?}"
        );
        assert!(
            !member_tools.iter().any(|name| name == "get_session"),
            "队员会话不该挂已退役的 get_session：{member_tools:?}"
        );
    }

    #[test]
    fn team_member_session_should_not_push_to_remote_contact() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let remote_id = seed_remote_contact_target(&state, Some("mock remote rejected before send"));

        let err = match conversation_service_v2().inform_session(
            &state,
            &member_id,
            &remote_id,
            "队员要把内容发到微信",
        ) {
            Ok(_) => panic!("队员会话不该能把内容投递到远程渠道"),
            Err(err) => err,
        };

        assert!(err.contains("远程渠道"), "拒绝文案应指向远程渠道：{err}");
        assert!(
            !err.contains("mock"),
            "渠道发送不该被调用，错误里出现渠道错误说明内容已经发出：{err}"
        );
        assert_no_session_notification(&state, &remote_id);
    }

    #[test]
    fn team_member_session_should_not_push_even_with_discovered_remote_id() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let remote_id = seed_remote_contact_target(&state, Some("mock remote rejected before send"));

        // 发现目标不等于获得权限：会话列表照旧能看到远程会话，边界落在投递点。
        let targets = conversation_service_v2()
            .list_tool_session_targets(&state, None)
            .expect("list session targets");
        assert!(
            targets.iter().any(|item| item.session_id == remote_id),
            "队员应仍能在会话列表里发现远程会话：{targets:?}"
        );

        let err = match conversation_service_v2().inform_session(
            &state,
            &member_id,
            &remote_id,
            "用刚查到的 id 再发一次",
        ) {
            Ok(_) => panic!("知道远程会话 id 也不该能投递"),
            Err(err) => err,
        };

        assert!(err.contains("远程渠道"), "拒绝文案应指向远程渠道：{err}");
        assert!(
            !err.contains("mock"),
            "渠道发送不该被调用，错误里出现渠道错误说明内容已经发出：{err}"
        );
        assert_no_session_notification(&state, &remote_id);
    }

    #[test]
    fn local_chat_session_should_still_push_to_remote_contact() {
        let (state, source_id, _target_local_id, remote_target_id) =
            seed_session_forward_test_state();

        conversation_service_v2()
            .inform_session(&state, &source_id, &remote_target_id, "队长同步给远程联系人")
            .expect("本地主对话应仍能投递到远程渠道");

        wait_for_session_notification(&state, &remote_target_id);
        assert_eq!(
            session_notification_message_count(&state, &remote_target_id),
            1,
            "本地主对话向远程投递应照旧送达"
        );
    }

    #[test]
    fn local_chat_session_should_still_push_to_local_session() {
        let (state, source_id, target_local_id, _remote_target_id) =
            seed_session_forward_test_state();

        conversation_service_v2()
            .inform_session(&state, &source_id, &target_local_id, "本地会话之间的通知")
            .expect("本地会话之间的通知应保持可用");

        wait_for_session_notification(&state, &target_local_id);
        assert_eq!(
            session_notification_message_count(&state, &target_local_id),
            1,
            "本地会话通知不受本次收紧影响"
        );
    }

    #[test]
    fn auto_push_remote_contact_should_keep_working_for_local_chat_source() {
        // 防误伤：权限层如果落到了 enqueue_session_notification_dispatch，这条会红。
        let (state, source_id, _target_local_id, remote_target_id) =
            seed_session_forward_test_state();

        conversation_service_v2()
            .enqueue_auto_push_remote_contact_message(
                &state,
                &source_id,
                "contact-session-a",
                "自动推送正文",
            )
            .expect("本地主对话的自动推送应保持可用");

        wait_for_session_notification(&state, &remote_target_id);
        assert_eq!(
            session_notification_message_count(&state, &remote_target_id),
            1,
            "自动推送路径应保持原行为"
        );
    }

    #[test]
    fn auto_push_remote_contact_should_skip_side_chat_source() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let side_chat_id = persist_user_side_chat(&state, &leader.id, "side-chat-auto-push");
        let remote_id = seed_remote_contact_target(&state, Some("mock remote rejected before send"));

        conversation_service_v2()
            .enqueue_auto_push_remote_contact_message(
                &state,
                &side_chat_id,
                "contact-session-a",
                "追问内容",
            )
            .expect("来源不合格时自动推送应静默跳过，不报错");

        assert_no_session_notification(&state, &remote_id);
    }

    #[test]
    fn side_chat_session_should_not_send_files_to_remote_contact() {
        // 这条守的是「side_chat 走不到外发」，不是「side_chat 的外发被拦住」。
        // 当前实现里它在「未绑定联系人」这一步就失败，压根到不了发送。
        // 若将来有人给 side_chat 继承绑定来源，这条会变红——那说明边界被放宽了。
        // 所以它不是冗余用例：现状与保证是两件事，别因为「它本来就没绑定」删掉。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let side_chat_id = persist_user_side_chat(&state, &leader.id, "side-chat-send-files");
        let remote_id = seed_remote_contact_target(&state, Some("mock remote rejected before send"));

        let err = test_runtime()
            .block_on(builtin_contact_send_files(
                &state,
                &team_session_id(&side_chat_id),
                ContactSendFilesToolArgs {
                    file_paths: vec!["report.png".to_string()],
                },
            ))
            .expect_err("追问会话不该能用联系人文件工具外发");

        assert!(err.contains("未绑定"), "应在绑定联系人这一步被拦住：{err}");
        assert!(
            !err.contains("mock"),
            "渠道发送不该被调用，错误里出现渠道错误说明文件已经发出：{err}"
        );
        assert_no_session_notification(&state, &remote_id);
    }

    #[test]
    fn user_side_chat_without_membership_should_also_be_denied() {
        // 口径守卫：判据只看 conversation_kind，不看 team.membership。
        // 谁要是把判据改回按 membership 判、给用户自建追问开例外，这条会立刻变红。
        // 它不是冗余用例，删掉就等于放开了那个例外。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let side_chat_id = persist_user_side_chat(&state, &leader.id, "side-chat-user-followup");
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &side_chat_id)
            .expect("side chat meta");
        assert!(
            meta.team.membership.is_none(),
            "本用例要求追问会话没有队伍身份"
        );
        let remote_id = seed_remote_contact_target(&state, Some("mock remote rejected before send"));

        let err = match conversation_service_v2().inform_session(
            &state,
            &side_chat_id,
            &remote_id,
            "追问里让助理发远程通知",
        ) {
            Ok(_) => panic!("追问会话同样不该能把内容投递到远程渠道"),
            Err(err) => err,
        };

        assert!(err.contains("远程渠道"), "拒绝文案应指向远程渠道：{err}");
        assert!(
            !err.contains("mock"),
            "渠道发送不该被调用，错误里出现渠道错误说明内容已经发出：{err}"
        );
        assert_no_session_notification(&state, &remote_id);
    }

    #[test]
    fn system_notification_session_should_still_push_to_remote_contact() {
        // 合法来源的另一支：系统会话放行，否则系统流程会被一起挡掉。
        let state = team_test_state();
        let remote_id = seed_remote_contact_target(&state, None);
        let now = now_iso();
        let mut system = build_system_notification_conversation_record();
        system.status = "active".to_string();
        system
            .messages
            .push(test_text_message("assistant", "系统流程记录", &now));
        state_schedule_conversation_persist(&state, &system).expect("persist system session");
        flush_pending_persists_blocking(&state).expect("flush system session");

        conversation_service_v2()
            .inform_session(
                &state,
                SYSTEM_NOTIFICATION_CONVERSATION_ID,
                &remote_id,
                "系统流程通知",
            )
            .expect("系统会话应仍能把内容送到远程渠道");

        wait_for_session_notification(&state, &remote_id);
        assert_eq!(
            session_notification_message_count(&state, &remote_id),
            1,
            "系统会话的远程投递应保持可用"
        );
    }

    #[test]
    fn auto_push_remote_contact_should_not_depend_on_contact_list_snapshot() {
        let (state, source_id, _target_local_id, remote_target_id) = seed_session_forward_test_state();
        let target =
            state_read_conversation_cached(&state, &remote_target_id).expect("read remote target");
        let store_paths = message_store::message_store_paths(&state.data_path, &remote_target_id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &target)
            .expect("write message store");

        conversation_service_v2()
            .enqueue_auto_push_remote_contact_message(
                &state,
                &source_id,
                "contact-session-a",
                "自动推送正文",
            )
            .expect("enqueue auto push remote contact");

        let target = wait_for_session_notification(&state, &remote_target_id);
        assert_eq!(target.messages.len(), 1);
        match &target.messages[0].parts[0] {
            MessagePart::Text { text, .. } => {
                assert_eq!(
                    text,
                    "<details>\n<summary>[源会话·通知人格]</summary>\n自动推送正文\n</details>"
                );
            }
            _ => panic!("expected text notification"),
        }
    }

    #[test]
    fn forward_selection_to_remote_im_contact_should_append_single_notification_message() {
        let (state, source_id, _target_local_id, remote_target_id) = seed_session_forward_test_state();
        let source = state_read_conversation_cached(&state, &source_id).expect("read source");
        let selected_message_ids = source
            .messages
            .iter()
            .map(|message| message.id.clone())
            .collect::<Vec<_>>();

        let result = conversation_service_v2()
            .forward_selection_to_remote_im_contact(
                &state,
                &source_id,
                &remote_target_id,
                "contact-session-a",
                &selected_message_ids,
            )
            .expect("forward selection to remote contact");

        assert_eq!(result.forwarded_count, 2);
        let target = wait_for_session_notification(&state, &remote_target_id);
        assert_eq!(target.messages.len(), 1);
        assert_eq!(target.messages[0].role, "assistant");
        assert_eq!(
            target.messages[0].speaker_agent_id.as_deref(),
            Some(SYSTEM_PERSONA_ID)
        );
        match &target.messages[0].parts[0] {
            MessagePart::Text { text, .. } => {
                assert_eq!(
                    text,
                    "<details>\n<summary>[源会话·通知人格]</summary>\n[用户]: 第一条原消息\n\n[助手]: 第二条原消息\n</details>"
                );
            }
            _ => panic!("expected text notification"),
        }
    }

    #[test]
    fn list_remote_im_contact_conversations_should_reuse_existing_history_and_rebind_contact() {
        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "channel-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: true,
            ..Default::default()
        });
        write_config(&state.config_path, &config).expect("write config");
        let now = now_iso();
        let contact = RemoteImContact {
            id: "contact-a".to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "remote-a".to_string(),
            remote_contact_name: "测试群".to_string(),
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
            last_message_at: Some(now.clone()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let mut conversation = build_conversation_record(
            "",
            "",
            "联系人 · 测试群",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&contact)),
            None,
        );
        conversation.id = "conversation-contact-old".to_string();
        // 列表时间必须取最新一条消息（这里 user 晚于 assistant），
        // 不能只取最近一次外发，否则用户刚发来消息、列表仍显示上次回复时间。
        let earlier = "2020-01-01T00:00:00Z".to_string();
        conversation
            .messages
            .push(test_text_message("assistant", "上次回复", &earlier));
        conversation.messages.push(test_text_message("user", "历史消息", &now));
        conversation.updated_at = now.clone();
        conversation.last_assistant_at = Some(earlier);
        conversation.last_user_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush contact conversation");

        let items = conversation_service_v2()
            .list_remote_im_contact_conversations(&state)
            .expect("list remote im contact conversations");

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].conversation_id, "conversation-contact-old");
        assert_eq!(items[0].message_count, 2);
        assert_eq!(items[0].last_message_at.as_deref(), Some(now.as_str()));
        let updated_contact = state_service_get_remote_im_contact(&state, "contact-a")
            .expect("read contact")
            .expect("contact exists");
        assert_eq!(
            updated_contact.bound_conversation_id.as_deref(),
            Some("conversation-contact-old")
        );
        let updated_conversation =
            state_read_conversation_cached(&state, "conversation-contact-old")
                .expect("read rebound conversation");
        assert_eq!(updated_conversation.agent_id, SUPPORT_AGENT_ID);
        assert_eq!(items[0].running_delegate_count, 0);
        let delegate = delegate_store_create_delegate(&state.data_path, &DelegateCreateInput {
            kind: "remote_im_reply".into(),
            conversation_id: conversation.id.clone(),
            parent_delegate_id: None,
            source_agent_id: SUPPORT_AGENT_ID.into(),
            target_agent_id: SUPPORT_AGENT_ID.into(),
            title: "远程应答".into(),
            why: "验证联系人侧栏".into(),
            goal: "同步委托计数".into(),
            todo: "应答".into(),
            prompt: String::new(),
            notify_assistant_when_done: false,
            call_stack: Vec::new(),
        }).expect("创建应答委托");
        let id = delegate_runtime_thread_create(&state, &delegate, None, None, None)
            .expect("启动委托");
        let check_count = |expected: usize| {
            let list = conversation_service_v2().list_remote_im_contact_conversations(&state)
                .expect("读取联系人列表");
            assert_eq!(list[0].running_delegate_count, expected);
            assert!(conversation_service_v2().read_unarchived_conversation_summary(&state, &conversation.id)
                .expect("读取本地列表").is_none());
            let summary = conversation_service_v2().read_overview_broadcast_item(&state, &conversation.id)
                .expect("读取推送概览").expect("联系人应有单项概览");
            assert_eq!(summary.running_delegate_count, expected);
        };
        check_count(1);
        delegate_runtime_thread_archive(&state, &id, &now_iso()).expect("归档委托");
        check_count(0);
    }

    #[tokio::test]
    async fn remote_im_contact_conversation_should_be_readable_and_writable_as_unarchived() {
        let state = test_chat_runtime_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let now = now_iso();
        let contact = RemoteImContact {
            id: "contact-a".to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "remote-a".to_string(),
            remote_contact_name: "测试群".to_string(),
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
            bound_conversation_id: Some("conversation-contact-old".to_string()),
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: Some(now.clone()),
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let mut conversation = build_conversation_record(
            "",
            "",
            "联系人 · 测试群",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&contact)),
            None,
        );
        conversation.id = "conversation-contact-old".to_string();
        conversation.messages.push(test_text_message("user", "历史消息", &now));
        conversation.updated_at = now.clone();
        conversation.last_user_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush contact conversation");

        let messages = conversation_service_v2()
            .read_unarchived_messages(&state, "conversation-contact-old")
            .expect("read remote im contact conversation as unarchived");
        assert_eq!(messages.len(), 1);
        match &messages[0].parts[0] {
            MessagePart::Text { text, .. } => assert_eq!(text, "历史消息"),
            _ => panic!("expected text message"),
        }

        conversation_service_v2()
            .update_unarchived_conversation_by_id(
                &state,
                "conversation-contact-old",
                |conversation| {
                    conversation.title = "联系人 · 已改名".to_string();
                    Ok(())
                },
            )
            .await
            .expect("update remote im contact conversation as unarchived");
        let updated = state_read_conversation_cached(&state, "conversation-contact-old")
            .expect("read updated conversation");
        assert_eq!(updated.title, "联系人 · 已改名");
    }

    #[test]
    fn rewind_remote_im_contact_conversation_should_hydrate_messages_from_store() {
        let state = test_chat_runtime_state();
        // 保留可识别的非 QQ 渠道；已解绑且渠道也已删除的会话不能拿来测试本机重试。
        let config = AppConfig {
            remote_im_channels: vec![RemoteImChannelConfig {
                id: "channel-a".into(),
                name: "测试群渠道".into(),
                platform: RemoteImPlatform::OnebotV11,
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        state_write_config_cached(&state, &config).expect("保存非 QQ 渠道");
        let now = now_iso();
        let mut first_user = test_text_message("user", "第一句", &now);
        first_user.id = "user-1".to_string();
        let mut first_assistant = test_text_message("assistant", "第一句回复", &now);
        first_assistant.id = "assistant-1".to_string();
        let mut recalled_user = test_text_message("user", "需要撤回", &now);
        recalled_user.id = "user-2".to_string();
        let mut trailing_assistant = test_text_message("assistant", "后续回复", &now);
        trailing_assistant.id = "assistant-2".to_string();
        let mut conversation = build_conversation_record(
            "",
            DEFAULT_AGENT_ID,
            "联系人 · 测试群",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some("remote_im_contact:channel-a:group:remote-a".to_string()),
            None,
        );
        conversation.id = "conversation-contact-rewind".to_string();
        conversation.status = "inactive".to_string();
        conversation.messages = vec![
            first_user,
            first_assistant,
            recalled_user.clone(),
            trailing_assistant,
        ];
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist full conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        conversation.messages = Vec::new();
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist slim conversation");

        let input = RewindConversationInput {
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some(conversation.id.clone()),
            },
            message_id: recalled_user.id.clone(),
            undo_apply_patch: false,
        };
        let result = conversation_service_v2()
            .rewind_conversation_from_message(
                &state,
                &input,
                &recalled_user.id,
                &std::time::Instant::now(),
            )
            .expect("rewind remote im contact conversation");

        assert_eq!(result.removed_count, 2);
        assert_eq!(result.remaining_count, 2);
        assert_eq!(
            result
                .recalled_user_message
                .as_ref()
                .map(|message| message.id.as_str()),
            Some("user-2")
        );
        let stored = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read truncated message store")
            .expect("message store exists");
        assert_eq!(
            stored
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            vec!["user-1", "assistant-1"]
        );
    }

    #[test]
    fn rewind_conversation_should_rebuild_message_derived_meta_from_store() {
        let state = test_chat_runtime_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let now = now_iso();
        let mut first_user = test_text_message("user", "第一句", &now);
        first_user.id = "user-1".to_string();
        let mut first_assistant = test_text_message("assistant", "第一句回复", &now);
        first_assistant.id = "assistant-1".to_string();
        let mut recalled_user = test_text_message("user", "需要撤回", &now);
        recalled_user.id = "user-2".to_string();
        let mut trailing_assistant = test_text_message("assistant", "后续回复", &now);
        trailing_assistant.id = "assistant-2".to_string();
        let mut conversation = build_conversation_record(
            "",
            DEFAULT_AGENT_ID,
            "撤回重建 metadata",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = "conversation-rewind-rebuild-meta".to_string();
        conversation.status = "active".to_string();
        conversation.messages = vec![
            first_user,
            first_assistant,
            recalled_user.clone(),
            trailing_assistant,
        ];
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        state_update_conversation_metadata_cached(&state, &conversation.id, |cached| {
            cached.updated_at = now.clone();
            Ok(())
        })
        .expect("prime metadata pending");
        {
            let mut cached = state
                .cached_conversation_metadata
                .lock()
                .expect("lock cached conversation metadata");
            let current = cached
                .get(&conversation.id)
                .cloned()
                .expect("cached meta exists");
            let mut broken_conversation =
                conversation_service_v2().build_conversation_snapshot_from_meta(&current, Vec::new());
            broken_conversation.messages = vec![
                test_text_message("user", "伪造一", &now),
                test_text_message("assistant", "伪造二", &now),
                test_text_message("user", "伪造三", &now),
                test_text_message("assistant", "伪造四", &now),
                test_text_message("user", "伪造五", &now),
            ];
            let broken = message_store::ConversationStoredMeta::from_conversation(
                &broken_conversation,
            );
            cached.insert(conversation.id.clone(), broken);
        }

        let input = RewindConversationInput {
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some(conversation.id.clone()),
            },
            message_id: recalled_user.id.clone(),
            undo_apply_patch: false,
        };
        let result = conversation_service_v2()
            .rewind_conversation_from_message(
                &state,
                &input,
                &recalled_user.id,
                &std::time::Instant::now(),
            )
            .expect("rewind conversation with stale cached meta");

        assert_eq!(result.removed_count, 2);
        assert_eq!(result.remaining_count, 2);
        let ready_meta = message_store::chat_store_read_meta(&store_paths)
            .expect("read ready meta after rewind")
            .expect("ready meta exists after rewind");
        assert_eq!(ready_meta.message_count(), 2);
        assert_eq!(ready_meta.body_message_count(), 2);
        assert_eq!(ready_meta.body_text_length(), 8);
        assert_eq!(ready_meta.preview_messages().len(), 2);
    }

    fn setup_rewind_busy_test_conversation(
        conversation_id: &str,
    ) -> (AppState, RewindConversationInput, String) {
        let state = test_chat_runtime_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let now = now_iso();
        let mut first_user = test_text_message("user", "第一句", &now);
        first_user.id = "user-1".to_string();
        let mut first_assistant = test_text_message("assistant", "第一句回复", &now);
        first_assistant.id = "assistant-1".to_string();
        let mut recalled_user = test_text_message("user", "需要撤回", &now);
        recalled_user.id = "user-2".to_string();
        let mut trailing_assistant = test_text_message("assistant", "后续回复", &now);
        trailing_assistant.id = "assistant-2".to_string();
        let mut conversation = build_conversation_record(
            "",
            DEFAULT_AGENT_ID,
            "撤回忙碌态测试",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = conversation_id.to_string();
        conversation.status = "active".to_string();
        conversation.messages = vec![
            first_user,
            first_assistant,
            recalled_user.clone(),
            trailing_assistant,
        ];
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        let input = RewindConversationInput {
            session: SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some(conversation.id.clone()),
            },
            message_id: recalled_user.id.clone(),
            undo_apply_patch: false,
        };
        (state, input, recalled_user.id)
    }

    #[test]
    fn rewind_conversation_should_fail_without_mutation_while_assistant_streaming() {
        let (state, input, recalled_user_id) =
            setup_rewind_busy_test_conversation("conversation-rewind-streaming");
        set_conversation_runtime_state(
            &state,
            "conversation-rewind-streaming",
            MainSessionState::AssistantStreaming,
        )
        .expect("set runtime state");

        let result = conversation_service_v2().rewind_conversation_from_message(
            &state,
            &input,
            &recalled_user_id,
            &std::time::Instant::now(),
        );

        assert!(result.is_err());
        assert!(
            result
                .err()
                .unwrap_or_default()
                .contains("当前会话正在运行或整理上下文")
        );
        let cached = state_read_conversation_cached(&state, "conversation-rewind-streaming")
            .expect("read cached conversation");
        assert_eq!(cached.messages.len(), 4);
        let store_paths =
            message_store::message_store_paths(&state.data_path, "conversation-rewind-streaming")
                .expect("message store paths");
        let stored = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read message store")
            .expect("message store exists");
        assert_eq!(stored.len(), 4);
    }

    #[test]
    fn rewind_conversation_should_fail_without_mutation_while_organizing_context() {
        let (state, input, recalled_user_id) =
            setup_rewind_busy_test_conversation("conversation-rewind-organizing");
        set_conversation_runtime_state(
            &state,
            "conversation-rewind-organizing",
            MainSessionState::OrganizingContext,
        )
        .expect("set runtime state");

        let result = conversation_service_v2().rewind_conversation_from_message(
            &state,
            &input,
            &recalled_user_id,
            &std::time::Instant::now(),
        );

        assert!(result.is_err());
        let cached = state_read_conversation_cached(&state, "conversation-rewind-organizing")
            .expect("read cached conversation");
        assert_eq!(cached.messages.len(), 4);
        let store_paths =
            message_store::message_store_paths(&state.data_path, "conversation-rewind-organizing")
                .expect("message store paths");
        let stored = message_store::chat_store_read_all_messages(&store_paths)
            .expect("read message store")
            .expect("message store exists");
        assert_eq!(stored.len(), 4);
    }

    /// 续调度回状态 1：同一会话连续两条消息，第二批由状态 7 自己认领，顺序不乱。
    #[test]
    fn claim_next_event_for_conversation_should_take_second_message_in_order() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(
            &state,
            "conversation-a",
            MainSessionState::AssistantStreaming,
        )
        .expect("set streaming state");

        let first = match ingress_chat_event(&state, test_pending_event("conversation-a"))
            .expect("queue first")
        {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected first event queued"),
        };
        let second = match ingress_chat_event(&state, test_pending_event("conversation-a"))
            .expect("queue second")
        {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected second event queued"),
        };
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let claimed =
            claim_queued_conversation_batches(&state).expect("claim first batch");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].1[0].id, first);

        // 一批跑完：释放占位，再由状态 7 认领下一批。
        release_conversation_processing_claim(&state, "conversation-a").expect("release claim");
        let next = claim_next_event_for_conversation(&state, "conversation-a")
            .expect("claim next event")
            .expect("second event should be claimable");
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].id, second, "续调度要按队列顺序取第二条");

        // 取完之后队列真的空了，再取应当拿不到（状态 7 据此结束调度）。
        assert!(claim_next_event_for_conversation(&state, "conversation-a")
            .expect("claim after empty")
            .is_none());
    }

    /// 续调度只认本会话：另一个会话的占位释放后仍能被调度器认领，不会被本会话饿住。
    #[test]
    fn claim_next_event_for_conversation_should_not_starve_other_conversations() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(
            &state,
            "conversation-a",
            MainSessionState::AssistantStreaming,
        )
        .expect("set a streaming");
        set_conversation_runtime_state(
            &state,
            "conversation-b",
            MainSessionState::AssistantStreaming,
        )
        .expect("set b streaming");

        ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue a1");
        let a2 = match ingress_chat_event(&state, test_pending_event("conversation-a"))
            .expect("queue a2")
        {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected a2 queued"),
        };
        ingress_chat_event(&state, test_pending_event("conversation-b")).expect("queue b1");
        let b2 = match ingress_chat_event(&state, test_pending_event("conversation-b"))
            .expect("queue b2")
        {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected b2 queued"),
        };
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore a idle");
        set_conversation_runtime_state(&state, "conversation-b", MainSessionState::Idle)
            .expect("restore b idle");

        // 两个会话各认领一条，进入「并行跑」的初始状态。
        let claimed = claim_queued_conversation_batches(&state).expect("claim both");
        assert_eq!(claimed.len(), 2);

        // A 先跑完、续调度取走自己第二条；此时 A 仍占着占位。
        release_conversation_processing_claim(&state, "conversation-a").expect("release a");
        let next_a = claim_next_event_for_conversation(&state, "conversation-a")
            .expect("claim a next")
            .expect("a second event should be claimable");
        assert_eq!(next_a[0].id, a2);

        // B 释放占位后，调度器仍然能认领它——本会话续跑没有把别的会话锁死。
        release_conversation_processing_claim(&state, "conversation-b").expect("release b");
        let batches = claim_queued_conversation_batches(&state).expect("claim after b released");
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].0, "conversation-b");
        assert_eq!(batches[0].1[0].id, b2);
    }

    #[test]
    fn scheduler_should_allow_two_conversations_to_run_in_parallel() {
        let state = test_chat_runtime_state();
        let ingress_a =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("ingress a");
        let ingress_b =
            ingress_chat_event(&state, test_pending_event("conversation-b")).expect("ingress b");

        assert!(matches!(ingress_a, ChatEventIngress::Direct(_)));
        assert!(matches!(ingress_b, ChatEventIngress::Direct(_)));
        assert_eq!(total_queue_len(&state).expect("queue len"), 0);

        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(claims.contains("conversation-a"));
        assert!(claims.contains("conversation-b"));
        assert_eq!(claims.len(), 2);
    }

    #[test]
    fn scheduler_should_keep_same_conversation_serial() {
        let state = test_chat_runtime_state();
        let ingress_a1 =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("ingress a1");
        let ingress_a2 =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("ingress a2");

        assert!(matches!(ingress_a1, ChatEventIngress::Direct(_)));
        assert!(matches!(ingress_a2, ChatEventIngress::Queued { .. }));
        assert_eq!(total_queue_len(&state).expect("queue len"), 1);
    }

    #[test]
    fn queue_snapshot_should_keep_full_message_text_for_recall() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let long_text = "0123456789".repeat(8);
        let created_at = now_iso();
        let mut event = test_pending_event("conversation-a");
        event.messages = vec![test_text_message("user", &long_text, &created_at)];

        let ingress = ingress_chat_event(&state, event).expect("queue event");
        assert!(matches!(ingress, ChatEventIngress::Queued { .. }));

        let snapshot = get_queue_snapshot(&state).expect("queue snapshot");
        assert_eq!(snapshot.len(), 1);
        assert!(snapshot[0].message_preview.ends_with("..."));
        assert_eq!(snapshot[0].message_text, long_text);
    }

    #[test]
    fn mark_queue_event_guided_should_force_activation_and_guided_dispatch_reason() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let mut event = test_pending_event("conversation-a");
        event.activate_assistant = false;
        event.runtime_context = Some(runtime_context_new("user_message", "user_send"));

        let ingress = ingress_chat_event(&state, event).expect("queue event");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected queued guided candidate"),
        };

        let updated_conversation_id =
            mark_queue_event_guided(&state, &event_id).expect("mark guided");
        assert_eq!(updated_conversation_id.as_deref(), Some("conversation-a"));

        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        let queued = slot
            .pending_queue
            .iter()
            .find(|item| item.id == event_id)
            .expect("guided event still queued");
        assert_eq!(queued.queue_mode, ChatQueueMode::Guided);
        assert!(queued.activate_assistant);
        assert_eq!(
            queued
                .runtime_context
                .as_ref()
                .and_then(|ctx| ctx.dispatch_reason.as_deref()),
            Some("guided_queue")
        );
    }

    #[test]
    fn mark_queue_event_guided_should_allow_remote_im_queue_event() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let mut event = test_pending_event("conversation-a");
        event.source = ChatEventSource::RemoteIm;
        event.runtime_context = Some(runtime_context_new("remote_im", "remote_im_enqueue"));

        let ingress = ingress_chat_event(&state, event).expect("queue event");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected queued remote im candidate"),
        };

        let updated_conversation_id =
            mark_queue_event_guided(&state, &event_id).expect("mark guided");
        assert_eq!(updated_conversation_id.as_deref(), Some("conversation-a"));

        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        let queued = slot
            .pending_queue
            .iter()
            .find(|item| item.id == event_id)
            .expect("guided event still queued");
        assert_eq!(queued.queue_mode, ChatQueueMode::Guided);
        assert!(queued.activate_assistant);
        assert_eq!(
            queued
                .runtime_context
                .as_ref()
                .and_then(|ctx| ctx.dispatch_reason.as_deref()),
            Some("guided_queue")
        );
    }

    #[test]
    fn recall_chat_queue_event_inner_should_report_not_in_queue_on_miss() {
        let state = test_chat_runtime_state();
        let result =
            recall_chat_queue_event_inner("missing-event-id", &state).expect("recall miss");
        assert!(!result.removed);
        assert!(result.not_in_queue);
        assert!(result.images.is_empty());
        assert!(result.attachments.is_empty());
    }

    #[test]
    fn mark_chat_queue_event_guided_inner_should_report_not_in_queue_on_miss() {
        let state = test_chat_runtime_state();
        let result =
            mark_chat_queue_event_guided_inner("missing-event-id", &state).expect("mark miss");
        assert!(!result.updated);
        assert!(result.not_in_queue);
    }

    #[test]
    fn recall_chat_queue_event_inner_should_report_removed_on_hit() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue event");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected queued recall candidate"),
        };

        let result = recall_chat_queue_event_inner(&event_id, &state).expect("recall hit");
        assert!(result.removed);
        assert!(!result.not_in_queue);
        assert_eq!(result.message_text, "hello");
        assert!(result.images.is_empty());
        assert!(result.attachments.is_empty());
    }

    #[test]
    fn recall_chat_queue_event_inner_should_return_images_and_attachments() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let created_at = now_iso();
        let mut message = test_text_message("user", "hello with files", &created_at);
        message.parts = vec![
            MessagePart::Image {
                mime: "image/png".to_string(),
                bytes_base64: "iVBORw0KGgo=".to_string(),
                name: Some("screenshot.png".to_string()),
                compressed: false,
            },
            MessagePart::Text {
                text: "hello with files".to_string(),
                reasoning_content: None,
            },
            MessagePart::Attachment {
                path: "D:/tmp/report.pdf".to_string(),
                mime: "application/pdf".to_string(),
                name: "report.pdf".to_string(),
            },
            MessagePart::Audio {
                mime: "audio/wav".to_string(),
                bytes_base64: "UklGRg==".to_string(),
                name: Some("voice.wav".to_string()),
                compressed: false,
            },
        ];
        let mut event = test_pending_event("conversation-a");
        event.messages = vec![message];
        let ingress = ingress_chat_event(&state, event).expect("queue event");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected queued recall candidate"),
        };

        let result = recall_chat_queue_event_inner(&event_id, &state).expect("recall hit");
        assert!(result.removed);
        assert!(!result.not_in_queue);
        assert_eq!(result.message_text, "hello with files");
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.images[0].mime, "image/png");
        assert_eq!(result.images[0].bytes_base64, "iVBORw0KGgo=");
        assert_eq!(result.images[0].name.as_deref(), Some("screenshot.png"));
        assert_eq!(result.attachments.len(), 1);
        assert_eq!(result.attachments[0].path, "D:/tmp/report.pdf");
        assert_eq!(result.attachments[0].mime, "application/pdf");
        assert_eq!(result.attachments[0].name, "report.pdf");
    }

    #[test]
    fn claim_queued_conversation_batches_should_only_take_one_normal_event_per_round() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");

        let ingress_first =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue first");
        let first_event_id = match ingress_first {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected first event queued"),
        };
        let ingress_second =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue second");
        let second_event_id = match ingress_second {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected second event queued"),
        };

        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let claimed_batches = claim_queued_conversation_batches(&state).expect("claim queued batches");
        assert_eq!(claimed_batches.len(), 1);
        assert_eq!(claimed_batches[0].0, "conversation-a");
        assert_eq!(claimed_batches[0].1.len(), 1);
        assert_eq!(claimed_batches[0].1[0].id, first_event_id);

        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        assert_eq!(slot.pending_queue.len(), 1);
        assert_eq!(slot.pending_queue[0].id, second_event_id);
        drop(slots);

        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(claims.contains("conversation-a"));
    }

    #[test]
    fn claim_queued_conversation_batches_should_skip_conversation_when_guided_exists() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");

        let guided_ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue guided");
        let guided_event_id = match guided_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected guided event queued"),
        };
        let normal_ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue normal");
        let normal_event_id = match normal_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected normal event queued"),
        };

        mark_queue_event_guided(&state, &guided_event_id).expect("mark guided");
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let claimed_batches = claim_queued_conversation_batches(&state).expect("claim queued batches");
        assert!(claimed_batches.is_empty());

        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        assert_eq!(slot.pending_queue.len(), 2);
        assert_eq!(slot.pending_queue[0].id, guided_event_id);
        assert_eq!(slot.pending_queue[1].id, normal_event_id);
        drop(slots);

        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(!claims.contains("conversation-a"));
    }

    #[test]
    fn set_queue_event_held_should_skip_claim_and_restore_original_order() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let mut ids = Vec::new();
        for _ in 0..3 {
            let ingress = ingress_chat_event(&state, test_pending_event("conversation-a"))
                .expect("queue event");
            match ingress {
                ChatEventIngress::Queued { event_id } => ids.push(event_id),
                _ => panic!("expected event queued"),
            }
        }
        let first = set_chat_queue_event_held_inner(&ids[0], true, &state).expect("hold first");
        assert!(first.updated && !first.not_in_queue);
        let again = set_chat_queue_event_held_inner(&ids[0], true, &state).expect("hold again");
        assert!(again.updated && !again.not_in_queue, "重复置挂起应幂等");
        let snapshot = get_queue_snapshot(&state).expect("snapshot");
        assert!(snapshot.iter().find(|item| item.id == ids[0]).expect("held summary").held);
        assert!(!snapshot.iter().find(|item| item.id == ids[1]).expect("normal summary").held);

        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");
        let claimed = claim_queued_conversation_batches(&state).expect("claim batches");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].1[0].id, ids[1], "认领应跳过挂起取第二条");
        state
            .conversation_processing_claims
            .lock()
            .expect("lock claims")
            .remove("conversation-a");

        let released = set_chat_queue_event_held_inner(&ids[0], false, &state).expect("release");
        assert!(released.updated && !released.not_in_queue);
        let next = claim_next_event_for_conversation(&state, "conversation-a")
            .expect("claim next")
            .expect("next batch");
        assert_eq!(next[0].id, ids[0], "解除后应按原序认领，不插队头也不沉底");
    }

    #[test]
    fn set_queue_event_held_should_reject_guided_reminder_and_remote() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let queue_one = |state: &AppState, mut event: ChatPendingEvent| {
            event.held = false;
            match ingress_chat_event(state, event).expect("queue event") {
                ChatEventIngress::Queued { event_id } => event_id,
                _ => panic!("expected event queued"),
            }
        };
        let guided_id = queue_one(&state, test_pending_event("conversation-a"));
        mark_queue_event_guided(&state, &guided_id).expect("mark guided");
        assert!(set_queue_event_held(&state, &guided_id, true).is_err(), "引导不能挂起");
        assert!(mark_queue_event_guided(&state, &guided_id).is_ok());

        let reminder = test_reminder_event("conversation-a");
        let reminder_id = queue_one(&state, reminder);
        assert!(set_queue_event_held(&state, &reminder_id, true).is_err(), "提醒不能挂起");

        let mut remote = test_pending_event("conversation-a");
        remote.source = ChatEventSource::RemoteIm;
        let remote_id = queue_one(&state, remote);
        assert!(set_queue_event_held(&state, &remote_id, true).is_err(), "非用户来源不能挂起");

        let mut user = test_pending_event("conversation-a");
        user.held = true;
        let held_id = match ingress_chat_event(&state, user) {
            Ok(ChatEventIngress::Queued { event_id }) => event_id,
            _ => panic!("expected held event queued"),
        };
        assert!(mark_queue_event_guided(&state, &held_id).is_err(), "挂起不能改引导");

        let miss = set_chat_queue_event_held_inner("missing-event-id", true, &state)
            .expect("hold miss");
        assert!(!miss.updated && miss.not_in_queue);
    }

    fn queue_move_test_ids(state: &AppState, count: usize) -> Vec<String> {
        let mut ids = Vec::new();
        for _ in 0..count {
            match ingress_chat_event(state, test_pending_event("conversation-a"))
                .expect("queue event")
            {
                ChatEventIngress::Queued { event_id } => ids.push(event_id),
                _ => panic!("expected event queued"),
            }
        }
        ids
    }

    #[test]
    fn chat_queue_move_should_change_claim_order_inside_segment() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ids = queue_move_test_ids(&state, 3);

        // 第三条移到首条之前：认领顺序必须真的跟着变，不是只改了别的副本。
        let moved = chat_queue_move_inner(&ids[2], Some(&ids[0]), &state).expect("move third first");
        assert!(moved.updated && !moved.not_in_queue);
        {
            let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = slots.get("conversation-a").expect("conversation slot");
            let order = slot
                .pending_queue
                .iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                order,
                vec![ids[2].as_str(), ids[0].as_str(), ids[1].as_str()],
                "内存顺序必须是调序后的顺序"
            );
        }

        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");
        let claimed = claim_queued_conversation_batches(&state).expect("claim batches");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].1[0].id, ids[2], "认领必须先取调序后的第一条");
        state
            .conversation_processing_claims
            .lock()
            .expect("lock claims")
            .remove("conversation-a");

        // None = 移到本段末尾：把当前第一条（ids[0]，ids[2] 已被认领走）移到 ids[1] 之后。
        let moved = chat_queue_move_inner(&ids[0], None, &state).expect("move to segment end");
        assert!(moved.updated && !moved.not_in_queue);
        let next = claim_next_event_for_conversation(&state, "conversation-a")
            .expect("claim next")
            .expect("next batch");
        assert_eq!(next[0].id, ids[1], "移到段尾后下一条认领应是原来第二位");

        // 指向自身幂等成功，顺序不变。
        let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        assert_eq!(slot.pending_queue.len(), 1);
        assert_eq!(slot.pending_queue[0].id, ids[0]);
    }

    #[test]
    fn chat_queue_move_should_reject_cross_segment_and_non_user() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ids = queue_move_test_ids(&state, 3);
        // 挂起一条：它在队列里原位，但不在可移动段内。
        set_queue_event_held(&state, &ids[2], true).expect("hold third");

        // 跨段被拒：把普通条移到挂起条前面、移到段尾想越过挂起条，都不许。
        assert!(
            chat_queue_move_inner(&ids[0], Some(&ids[2]), &state).is_err(),
            "挂起条不能当移动目标"
        );
        assert!(
            chat_queue_move_inner(&ids[2], Some(&ids[0]), &state).is_err(),
            "挂起条本身不能移动"
        );
        assert!(
            chat_queue_move_inner(&ids[0], None, &state).is_ok(),
            "移到本段末尾应成功（停在挂起条之前）"
        );
        {
            let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = slots.get("conversation-a").expect("conversation slot");
            // 队列：[普通, 普通, 挂起]；把第一条移段尾 → [ids[1], ids[0], 挂起]。
            assert_eq!(slot.pending_queue[2].id, ids[2], "挂起条仍在最后原位");
            assert_eq!(slot.pending_queue[1].id, ids[0], "被移的普通条停在段尾、没有越过挂起条");
            assert_eq!(slot.pending_queue[0].id, ids[1], "另一条普通条顶上段首");
        }

        // 引导条不能参与：既不能移、也不能当目标。
        mark_queue_event_guided(&state, &ids[1]).expect("mark guided");
        assert!(
            chat_queue_move_inner(&ids[1], Some(&ids[0]), &state).is_err(),
            "引导条不能移动"
        );
        assert!(
            chat_queue_move_inner(&ids[0], Some(&ids[1]), &state).is_err(),
            "引导条不能当移动目标"
        );

        // 非用户来源被拒：提醒（System）与远程（RemoteIm）都不在段内。
        let reminder_id = match ingress_chat_event(&state, test_reminder_event("conversation-a"))
            .expect("queue reminder")
        {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected reminder queued"),
        };
        assert!(
            chat_queue_move_inner(&reminder_id, Some(&ids[0]), &state).is_err(),
            "提醒条不能移动"
        );
        assert!(
            chat_queue_move_inner(&ids[0], Some(&reminder_id), &state).is_err(),
            "提醒条不能当移动目标"
        );
        let mut remote = test_pending_event("conversation-a");
        remote.source = ChatEventSource::RemoteIm;
        let remote_id = match ingress_chat_event(&state, remote).expect("queue remote") {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected remote queued"),
        };
        assert!(
            chat_queue_move_inner(&remote_id, Some(&ids[0]), &state).is_err(),
            "远程来源不能移动"
        );
        assert!(
            chat_queue_move_inner(&ids[0], Some(&remote_id), &state).is_err(),
            "远程来源不能当移动目标"
        );
    }

    #[test]
    fn chat_queue_move_should_report_missing_event_and_target() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ids = queue_move_test_ids(&state, 2);

        // ⑤ 事件不存在：按现有口径返回可识别结果，前端凭 notInQueue 走广播，不当报错。
        let miss = chat_queue_move_inner("missing-event-id", None, &state).expect("move miss");
        assert!(!miss.updated && miss.not_in_queue, "缺失事件必须可识别：{miss:?}");

        // 目标不存在：明确错误，回显目标 id，不静默。
        let err = chat_queue_move_inner(&ids[0], Some("missing-target-id"), &state)
            .expect_err("move to missing target");
        assert!(err.contains("missing-target-id"), "错误要回显目标：{err}");

        // 唯一一条在段内时没有参照点：明确报错而非假成功。
        let single = test_chat_runtime_state();
        set_conversation_runtime_state(&single, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let only = queue_move_test_ids(&single, 1);
        assert!(
            chat_queue_move_inner(&only[0], None, &single).is_err(),
            "段内只有一条时移末尾没有参照点，必须报错"
        );
        assert!(
            chat_queue_move_inner(&only[0], Some(&only[0]), &single).is_ok(),
            "指向自身是幂等成功，不需要参照点"
        );
    }

    #[test]
    fn held_field_should_default_false_for_legacy_json_and_roundtrip() {
        let mut event = test_pending_event("conversation-a");
        let mut value = serde_json::to_value(&event).expect("serialize event");
        value.as_object_mut().expect("object").remove("held");
        let legacy: ChatPendingEvent =
            serde_json::from_value(value).expect("legacy json without held");
        assert!(!legacy.held, "旧快照缺 held 应按 false");

        event.held = true;
        let json = serde_json::to_string(&event).expect("serialize held event");
        assert!(json.contains("\"held\":true"));
        let decoded: ChatPendingEvent = serde_json::from_str(&json).expect("decode held event");
        assert!(decoded.held, "挂起状态应快照往返保住");
    }

    pub(crate) fn qq_board_test_event(board: &str, text: &str) -> ChatPendingEvent {
        let mut event = test_pending_event("qq-board-test");
        event.source = ChatEventSource::RemoteIm;
        event.queue_mode = ChatQueueMode::Guided;
        let sender = RemoteImMessageSource {
            channel_id: "qq-test-bot".into(),
            platform: RemoteImPlatform::QqOfficial,
            im_name: "QQ".into(),
            remote_contact_type: "guild".into(),
            remote_contact_id: "123".into(),
            remote_contact_name: "测试频道".into(),
            sender_id: "789".into(),
            sender_name: "成员".into(),
            sender_avatar_url: None,
            platform_message_id: Some(event.id.clone()),
        };
        let mut message = test_text_message("user", text, &event.created_at);
        message.speaker_agent_id = None;
        message.provider_meta = Some(serde_json::json!({
            "guildId": "123", "channelId": board,
            "origin": {
                "kind": "remote_im", "platform": sender.platform,
                "channel_id": sender.channel_id, "contact_type": sender.remote_contact_type,
                "contact_id": sender.remote_contact_id, "sender_id": sender.sender_id,
                "platform_message_id": sender.platform_message_id, "conversation_id": event.conversation_id,
            },
            "oneShotPromptExtraBlocks": ["非公开-附加块"],
            "retrievedMemoryIds": ["非公开-记忆"],
        }));
        message.extra_text_blocks.push("非公开-本机指令".into());
        message.tool_call = Some(vec![serde_json::json!({"result":"非公开-工具结果"})]);
        event.messages = vec![message];
        event.sender_info = Some(sender);
        event
    }

    fn queue_qq_test_events(state: &AppState, events: Vec<ChatPendingEvent>) {
        let id = "qq-board-test";
        set_conversation_runtime_state(state, id, MainSessionState::AssistantStreaming)
            .expect("模拟前一轮忙碌");
        for event in events {
            assert!(matches!(ingress_chat_event(state, event).expect("入队"), ChatEventIngress::Queued { .. }));
        }
        set_conversation_runtime_state(state, id, MainSessionState::Idle).expect("释放前一轮");
    }

    #[test]
    fn qq_guild_normal_claim_keeps_each_board_and_local_input_in_its_own_round() {
        let state = test_chat_runtime_state();
        let id = "qq-board-test";
        let incoming = |board: &str, text: &str| {
            let event = qq_board_test_event(board, text);
            create_pending_event(
                event.id,
                event.conversation_id,
                event.messages,
                true,
                event.session_info,
                event.sender_info.expect("频道来源"),
            )
        };
        let events = vec![incoming("11", "甲"), incoming("22", "乙"), test_pending_event(id)];
        assert!(events.iter().all(|event| event.queue_mode == ChatQueueMode::Normal));
        queue_qq_test_events(&state, events);
        for (index, expected) in [Some("成员：甲"), Some("成员：乙"), None].into_iter().enumerate() {
            let batch = if index == 0 {
                let mut batches = claim_queued_conversation_batches(&state).expect("普通队列首轮");
                assert_eq!(batches.len(), 1);
                batches.remove(0).1
            } else {
                claim_next_event_for_conversation(&state, id).expect("续调度").expect("下一轮")
            };
            assert_eq!(batch.len(), 1);
            let sources = collect_remote_im_sources_matching(&batch, &[true], |_| true);
            let prompt = qq_guild_round_prompt(id, &batch, &sources).expect("装配普通批次");
            assert_eq!(prompt.as_ref().map(|p| p.latest_user_text.as_str()), expected);
            release_conversation_processing_claim(&state, id).expect("结束该轮");
        }
        assert!(!conversation_has_pending_queue_events(&state, id).expect("查余量"));
    }

    #[test]
    fn qq_guild_guided_claim_and_model_input_keep_board_order_and_local_boundary() {
        let state = test_chat_runtime_state();
        let id = "qq-board-test";
        let mut local = test_pending_event(id);
        local.queue_mode = ChatQueueMode::Guided;
        local.messages[0] = test_text_message("user", "非公开-本机管理", &now_iso());
        let events = vec![
            qq_board_test_event("11", "甲一"),
            qq_board_test_event("11", "甲二"),
            qq_board_test_event("22", "乙一"),
            local,
            qq_board_test_event("11", "甲三"),
        ];
        let ids = events.iter().map(|event| event.id.clone()).collect::<Vec<_>>();
        queue_qq_test_events(&state, events);
        for (range, expected_board, expected_text) in [
            (0..2, "11", "成员：甲一\n成员：甲二"),
            (2..3, "22", "成员：乙一"),
            (3..4, "", ""),
            (4..5, "11", "成员：甲三"),
        ] {
            let batch = claim_guided_queue_events_for_conversation(&state, id).expect("领取本批");
            let actual = batch.iter().map(|event| event.id.clone()).collect::<Vec<_>>();
            assert_eq!(actual, ids[range]);
            let sources = collect_remote_im_sources_matching(&batch, &vec![true; batch.len()], |_| true);
            let prompt = qq_guild_round_prompt(id, &batch, &sources).expect("合法批次");
            if expected_board.is_empty() {
                assert!(sources.is_empty() && prompt.is_none(), "本机指令不得沿用上一轮来源");
            } else {
                assert_eq!(sources.len(), 1);
                assert_eq!(sources[0].qq_board_id.as_deref(), Some(expected_board));
                let prompt = prompt.expect("远端批次必须走隔离提示");
                assert_eq!(prompt.latest_user_text, expected_text);
                let request = build_genai_chat_request(&prompt).expect("构造模型请求");
                assert_eq!(request.messages.len(), 1);
                assert!(matches!(request.messages[0].role, genai::chat::ChatRole::User));
                let interface = request.system.as_deref().expect("客服提示");
                assert!(interface.contains("频道客服") && interface.contains("只读"));
                assert!(!interface.contains("boardId") && !interface.contains("本机用户直接对话"));
                let meta = format!("guild: 123 · channel: {expected_board}");
                assert_eq!(request.messages[0].content.texts(), vec![meta.as_str(), expected_text]);
            }
            release_conversation_processing_claim(&state, id).expect("本轮结束");
        }
        assert!(!conversation_has_pending_queue_events(&state, id).expect("查余量"));
    }

    #[test]
    fn qq_guild_attachment_only_preserves_source_without_exposing_paths() {
        let mut attachment = qq_board_test_event("11", "");
        attachment.messages[0].parts = vec![MessagePart::Attachment {
            path: "hidden/private.pdf".into(), name: "private.pdf".into(), mime: "application/pdf".into(),
        }];
        for events in [vec![attachment.clone()], vec![qq_board_test_event("11", "先前问题"), attachment]] {
            let sources = collect_remote_im_sources_matching(&events, &[true, true], |_| true);
            let prompt = qq_guild_round_prompt("qq-board-test", &events, &sources).expect("正确来源").expect("远端轮");
            assert!(prompt.latest_user_text.ends_with("成员：[仅收到附件，未读取附件内容]"));
            assert_eq!(prompt.latest_user_text.contains("先前问题"), events.len() == 2);
            assert!(!format!("{prompt:?}").contains("private.pdf"));
        }
    }

    #[test]
    fn qq_guild_model_input_rejects_wrong_or_missing_sources_and_skips_inactive_events() {
        let id = "qq-board-test";
        let mut hidden = qq_board_test_event("11", "未授权");
        hidden.activate_assistant = false;
        let active = qq_board_test_event("11", "已授权");
        let mut events = vec![hidden, active];
        let sources = collect_remote_im_sources_matching(&events, &[false, true], |_| true);
        let prompt = qq_guild_round_prompt(id, &events, &sources).expect("组装").expect("远端");
        assert_eq!(prompt.latest_user_text, "成员：已授权");
        assert!(qq_guild_round_prompt(id, &[], &sources).is_err(), "不得借用历史激活");
        let other = qq_board_test_event("22", "另一板块");
        events.push(other.clone());
        let mixed = collect_remote_im_sources_matching(&events, &[false, true, true], |_| true);
        assert!(qq_guild_round_prompt(id, &events, &mixed).is_err());
        assert!(qq_guild_round_prompt(id, &events, &sources).is_err());
        events.pop();
        events[1].messages.extend(other.messages);
        assert!(qq_guild_event_board(&events[1]).is_none(), "不能只看事件首条消息");
        assert!(qq_guild_round_prompt(id, &events, &sources).is_err());
        events[1].messages.truncate(1);
        events[1].messages[0].provider_meta = None;
        assert!(qq_guild_round_prompt(id, &events, &sources).is_err());
    }

    #[test]
    fn qq_guild_model_request_uses_public_identity_and_effective_duties_only() {
        let contact: RemoteImContact = serde_json::from_value(serde_json::json!({
            "id": "target", "platform": "qq_official", "channelId": "qq-test-bot",
            "remoteContactType": "guild", "remoteContactId": "123",
            "boundConversationId": "qq-board-test", "allowReceive": true, "allowSend": true,
        })).expect("合成频道");
        let mut channel = RemoteImChannelConfig {
            id: "qq-test-bot".into(),
            platform: RemoteImPlatform::QqOfficial,
            enabled: true,
            ..Default::default()
        };
        channel.qq_scenes.private.response_guidance = "非公开-私聊要求".into();
        channel.qq_scenes.guild.contacts.entry("other".into()).or_default().response_guidance = Some("其他频道职责".into());
        let mut agent = default_agent();
        agent.name = "公开名字".into();
        agent.summary = "公开简介".into();
        agent.system_prompt = "非公开-内部指令".into();
        agent.resident_skill_names = vec!["非公开-常驻技能".into()];
        let events = [qq_board_test_event("11", "当前问题")];
        let sources = collect_remote_im_sources_matching(&events, &[true], |_| true);
        let mut prompt = qq_guild_round_prompt("qq-board-test", &events, &sources)
            .expect("合法输入").expect("远端轮");
        for (override_text, expected, excluded) in [
            (None, "公开名字", "其他频道职责"),
            (Some("对象职责"), "对象职责", "其他频道职责"),
        ] {
            channel.qq_scenes.guild.contacts.insert(contact.id.clone(), QqContactOverride {
                enabled: Some(true),
                board_ids: vec!["11".into()],
                response_guidance: override_text.map(str::to_owned),
                ..Default::default()
            });
            prompt.preamble = qq_guild_public_preamble(&agent, &channel, &contact);
            let request = build_provider_genai_request(&prompt).expect("供应商请求");
            let system = request.system.as_deref().expect("公开提示");
            for required in ["公开名字", "公开简介", expected, "<interface>"] {
                assert!(system.contains(required), "缺少 {required}");
            }
            // 频道界面说明本身含「非公开资料」；逐个断言夹具的完整私有内容。
            for forbidden in [
                channel.qq_scenes.private.response_guidance.as_str(),
                agent.system_prompt.as_str(),
                agent.resident_skill_names[0].as_str(),
                "非公开-附加块",
                "非公开-记忆",
                "非公开-本机指令",
                "非公开-工具结果",
                excluded,
            ] {
                assert!(!system.contains(forbidden), "频道系统提示泄漏：{forbidden}");
            }
            assert_eq!(request.messages.len(), 1);
            assert_eq!(request.messages[0].content.texts(), vec!["guild: 123 · channel: 11", "成员：当前问题"]);
        }
    }

    #[test]
    fn qq_private_guided_claim_obeys_merge_messages() {
        for (merge_messages, expected) in [(false, 1), (true, 2)] {
            let state = test_chat_runtime_state();
            let mut channel = RemoteImChannelConfig {
                id: "qq-test-bot".into(),
                name: "测试机器人".into(),
                platform: RemoteImPlatform::QqOfficial,
                enabled: true,
                ..Default::default()
            };
            channel.qq_scenes.private.merge_messages = merge_messages;
            let mut config = AppConfig::default();
            config.remote_im_channels = vec![channel];
            state_write_config_cached(&state, &config).expect("写合成配置");
            let mut first = qq_board_test_event("11", "第一条");
            first.sender_info.as_mut().expect("私聊来源").remote_contact_type = "private".into();
            first.messages[0].provider_meta = None;
            let mut second = first.clone();
            second.id = Uuid::new_v4().to_string();
            let second_id = second.id.clone();
            let id = "qq-board-test";
            queue_qq_test_events(&state, vec![first, second]);
            let batch = claim_guided_queue_events_for_conversation(&state, id).expect("领取私聊");
            assert_eq!(batch.len(), expected, "merge_messages={merge_messages}");
            release_conversation_processing_claim(&state, id).expect("结束首批");
            let tail = claim_guided_queue_events_for_conversation(&state, id).expect("领取余下私聊");
            if merge_messages {
                assert!(tail.is_empty());
            } else {
                assert_eq!(tail.len(), 1);
                assert_eq!(tail[0].id, second_id);
                release_conversation_processing_claim(&state, id).expect("结束第二批");
            }
        }
    }

    #[test]
    fn claim_guided_queue_events_for_conversation_should_remove_guided_and_keep_normal_events() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");

        let guided_ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue guided");
        let guided_event_id = match guided_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected first event queued"),
        };
        let normal_ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue normal");
        let normal_event_id = match normal_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected second event queued"),
        };

        mark_queue_event_guided(&state, &guided_event_id).expect("mark guided");
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let guided_events =
            claim_guided_queue_events_for_conversation(&state, "conversation-a").expect("claim guided");

        assert_eq!(guided_events.len(), 1);
        assert_eq!(guided_events[0].id, guided_event_id);
        assert_eq!(guided_events[0].queue_mode, ChatQueueMode::Guided);
        assert!(guided_events[0].activate_assistant);
        assert_eq!(
            guided_events[0]
                .runtime_context
                .as_ref()
                .and_then(|ctx| ctx.dispatch_reason.as_deref()),
            Some("guided_queue")
        );

        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        assert_eq!(slot.state, MainSessionState::Idle);
        assert_eq!(slot.pending_queue.len(), 1);
        assert_eq!(slot.pending_queue[0].id, normal_event_id);
        drop(slots);

        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(claims.contains("conversation-a"));
    }

    #[test]
    fn guided_queue_should_not_claim_while_round_still_running_after_cancel_reply() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue guided");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected guided event queued"),
        };
        mark_queue_event_guided(&state, &event_id).expect("mark guided");

        // cancel 请求已发出（对端甚至已应答），但这一轮流还没收尾：
        // 停止标记只负责打断，不负责出队；引导事件必须继续留在队列里。
        mark_round_stop_requested(&state, &["request-running".to_string()]).expect("mark stop");
        let claimed = claim_guided_queue_events_for_conversation(&state, "conversation-a")
            .expect("claim while running");
        assert!(claimed.is_empty(), "流未收尾时引导事件不得出队");
        let slots = state
            .conversation_runtime_slots
            .lock()
            .expect("lock slots");
        let slot = slots.get("conversation-a").expect("conversation slot");
        assert_eq!(slot.pending_queue.len(), 1);
        assert_eq!(slot.pending_queue[0].id, event_id);
        assert_eq!(slot.pending_queue[0].queue_mode, ChatQueueMode::Guided);
        drop(slots);

        // 流真正收尾后（run_external_turn 返回、会话回到 Idle），才轮到出队重发。
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("round finished");
        let claimed = claim_guided_queue_events_for_conversation(&state, "conversation-a")
            .expect("claim after round end");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].id, event_id);
    }

    #[test]
    fn guided_enqueue_should_not_stop_builtin_conversation_round() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-builtin", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        register_inflight_chat_abort_handle(
            &state,
            "agent::conversation-builtin",
            "request-builtin",
            "",
        )
        .expect("register running round");

        // 内置模型的轮次由工具切点收口，引导入队不应写入停止标记。
        let ingress =
            ingress_chat_event(&state, test_pending_event("conversation-builtin")).expect("queue");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected guided event queued"),
        };
        mark_queue_event_guided(&state, &event_id).expect("mark guided");

        let stopped = state
            .stopped_request_ids
            .lock()
            .expect("lock stopped request ids");
        assert!(
            stopped.is_empty(),
            "内置会话的引导入队不得触发对外部执行器的打断"
        );
    }

    #[test]
    fn guided_enqueue_should_stop_running_external_round() {
        let state = team_test_state();
        persist_team_leader(&state, "team-leader-guided-ext");
        recruit_member(&state, "team-leader-guided-ext", "agent-ext");
        flush_pending_persists_blocking(&state).expect("flush team conversations");

        let leader = team_leader_meta_for_roster(&state, &team_session_id("team-leader-guided-ext"))
            .expect("leader roster");
        let member_conversation_id = leader
            .team
            .members
            .iter()
            .find(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
            .map(|member| member.conversation_id.trim().to_string())
            .expect("有在队外部队员");
        assert!(
            read_conversation_external_binding(&state, &member_conversation_id).is_some(),
            "外部队员会话必须解析出外部执行绑定"
        );

        // 正在跑的这一轮：登记在飞请求号，会话处于流式中。
        set_conversation_runtime_state(
            &state,
            &member_conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("set streaming state");
        register_inflight_chat_abort_handle(
            &state,
            &format!("agent::{member_conversation_id}"),
            "request-external",
            "",
        )
        .expect("register running external round");

        // 引导事件直接入队（团队来信 / 定时任务等路径），必须当场打断外部轮次。
        let mut event = test_pending_event(&member_conversation_id);
        event.queue_mode = ChatQueueMode::Guided;
        event.activate_assistant = true;
        let ingress = ingress_chat_event(&state, event).expect("queue guided");
        assert!(matches!(ingress, ChatEventIngress::Queued { .. }));

        let stopped = state
            .stopped_request_ids
            .lock()
            .expect("lock stopped request ids");
        assert!(
            stopped.contains("request-external"),
            "外部队员会话的引导入队必须给正在跑的轮次写入停止请求"
        );
    }

    #[test]
    fn failed_claimed_batch_should_report_error_and_stop_before_next_queue_event() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-missing-batch-failure";
        let first = test_pending_event(conversation_id);
        let second = test_pending_event(conversation_id);
        let first_id = first.id.clone();
        let second_id = second.id.clone();
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = conversation_slot_mut(&mut slots, conversation_id);
            slot.state = MainSessionState::Idle;
            slot.pending_queue.push_back(second);
        }
        let (result_tx, result_rx) = tokio::sync::oneshot::channel();
        state
            .pending_chat_result_senders
            .lock()
            .expect("lock pending senders")
            .insert(first_id, result_tx);

        let runtime = test_runtime();
        let err = runtime
            .block_on(process_claimed_conversation_batch(
                &state,
                conversation_id,
                vec![first],
            ))
            .expect_err("missing conversation batch should fail");
        assert!(err.contains("目标会话不存在"), "错误={err}");

        let delivered = runtime
            .block_on(result_rx)
            .expect("待处理事件必须收到失败结果");
        assert!(delivered.is_err(), "失败批次必须回传错误，不能静默挂起");
        {
            let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = slots.get(conversation_id).expect("conversation slot");
            let pending_ids = slot
                .pending_queue
                .iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                pending_ids,
                vec![second_id.as_str()],
                "失败后不得自动认领下一条队列事件"
            );
            assert!(
                slot.pending_queue.front().map(|event| event.held) == Some(true),
                "失败后未认领的用户消息必须转为挂起"
            );
        }
        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(!claims.contains(conversation_id));
    }

    #[test]
    fn failed_claimed_batch_should_hold_user_messages_and_continue_with_system_guided() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-failure-hold-system-guided";
        let first = test_pending_event(conversation_id);

        let user_normal = test_pending_event(conversation_id);
        let mut user_guided = test_pending_event(conversation_id);
        user_guided.queue_mode = ChatQueueMode::Guided;
        user_guided.activate_assistant = true;
        let mut system_guided = test_pending_event(conversation_id);
        system_guided.source = ChatEventSource::System;
        system_guided.queue_mode = ChatQueueMode::Guided;
        system_guided.activate_assistant = true;
        system_guided.runtime_context =
            Some(runtime_context_new("session_notification", "system_notification"));

        let user_normal_id = user_normal.id.clone();
        let user_guided_id = user_guided.id.clone();
        let system_guided_id = system_guided.id.clone();
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = conversation_slot_mut(&mut slots, conversation_id);
            slot.state = MainSessionState::Idle;
            slot.pending_queue.push_back(user_normal);
            slot.pending_queue.push_back(user_guided);
            slot.pending_queue.push_back(system_guided);
        }

        let (system_result_tx, system_result_rx) = tokio::sync::oneshot::channel();
        state
            .pending_chat_result_senders
            .lock()
            .expect("lock pending senders")
            .insert(system_guided_id.clone(), system_result_tx);

        let runtime = test_runtime();
        let err = runtime
            .block_on(process_claimed_conversation_batch(
                &state,
                conversation_id,
                vec![first],
            ))
            .expect_err("missing conversation batch should fail");
        assert!(err.contains("目标会话不存在"), "错误={err}");

        let guided_result = runtime
            .block_on(system_result_rx)
            .expect("系统引导被继续认领并尝试执行，必须收到失败回传");
        assert!(guided_result.is_err(), "系统引导失败必须回传错误");

        {
            let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = slots.get(conversation_id).expect("conversation slot");
            let remaining = slot
                .pending_queue
                .iter()
                .map(|event| (event.id.as_str(), event.held))
                .collect::<Vec<_>>();
            assert_eq!(
                remaining,
                vec![(user_normal_id.as_str(), true), (user_guided_id.as_str(), true)],
                "两条用户消息都应自动挂起并留在队列原位，系统引导已被取走"
            );
        }
        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(!claims.contains(conversation_id));
    }

    #[test]
    fn process_guided_queue_when_idle_failure_should_hold_remaining_user_message() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-guided-idle-fail-hold";
        let mut guided = test_pending_event(conversation_id);
        guided.queue_mode = ChatQueueMode::Guided;
        guided.activate_assistant = true;
        let pending_user = test_pending_event(conversation_id);
        let pending_user_id = pending_user.id.clone();
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = conversation_slot_mut(&mut slots, conversation_id);
            slot.state = MainSessionState::Idle;
            slot.pending_queue.push_back(pending_user);
            slot.pending_queue.push_back(guided);
        }

        let err = test_runtime()
            .block_on(process_guided_queue_when_idle(&state, conversation_id))
            .expect_err("guided processing should fail without conversation");
        assert!(err.contains("目标会话不存在"), "错误={err}");

        let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
        let slot = slots.get(conversation_id).expect("conversation slot");
        assert_eq!(slot.pending_queue.len(), 1);
        assert_eq!(slot.pending_queue[0].id, pending_user_id);
        assert!(slot.pending_queue[0].held, "空闲引导失败后剩余用户消息必须挂起");
        drop(slots);
        assert_eq!(
            get_conversation_runtime_state(&state, conversation_id).expect("runtime state"),
            MainSessionState::Idle
        );
        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(!claims.contains(conversation_id));
    }

    #[test]
    fn unholding_auto_held_user_guided_event_keeps_guided_mode() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-unhold-guided";
        set_conversation_runtime_state(
            &state,
            conversation_id,
            MainSessionState::AssistantStreaming,
        )
        .expect("set streaming state");
        let mut guided = test_pending_event(conversation_id);
        guided.queue_mode = ChatQueueMode::Guided;
        guided.held = true;
        guided.activate_assistant = true;
        let guided_id = guided.id.clone();
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("lock slots");
            let slot = conversation_slot_mut(&mut slots, conversation_id);
            slot.pending_queue.push_back(guided);
        }

        let updated = set_queue_event_held_with_log(&state, &guided_id, false, false)
            .expect("unhold event");
        assert_eq!(updated.as_deref(), Some(conversation_id));
        let slots = lock_conversation_runtime_slots(&state).expect("lock slots");
        let event = slots
            .get(conversation_id)
            .expect("conversation slot")
            .pending_queue
            .iter()
            .find(|event| event.id == guided_id)
            .expect("guided event remains");
        assert!(!event.held, "解除挂起后 held 必须归零");
        assert_eq!(event.queue_mode, ChatQueueMode::Guided, "必须保留原引导模式");
    }

    #[test]
    fn process_guided_queue_when_idle_should_remove_claimed_guided_event_after_failure() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");
        let ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue event");
        let event_id = match ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected queued event"),
        };
        mark_queue_event_guided(&state, &event_id).expect("mark guided");
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let err = test_runtime()
            .block_on(process_guided_queue_when_idle(&state, "conversation-a"))
            .expect_err("guided processing should fail without conversation");
        assert!(err.contains("目标会话不存在"));
        assert_eq!(total_queue_len(&state).expect("queue len"), 0);
        assert_eq!(
            get_conversation_runtime_state(&state, "conversation-a")
                .expect("runtime state"),
            MainSessionState::Idle
        );
        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert!(!claims.contains("conversation-a"));
    }

    #[test]
    fn guided_batch_should_fail_when_history_flushed_without_activation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-guided-no-activation", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        let mut guided_event = test_pending_event("conversation-guided-no-activation");
        guided_event.queue_mode = ChatQueueMode::Guided;
        guided_event.activate_assistant = false;
        guided_event.runtime_context = Some(runtime_context_new("user_message", "guided_queue"));

        let err = test_runtime()
            .block_on(process_conversation_batch(
                &state,
                "conversation-guided-no-activation",
                vec![guided_event],
            ))
            .expect_err("guided batch should fail");
        assert_eq!(err, "引导消息未能触发助理回复");

        let updated = state_read_conversation_cached(&state, "conversation-guided-no-activation")
            .expect("read updated conversation");
        assert!(updated.messages.len() >= 1);
        assert_eq!(
            updated
                .messages
                .last()
                .map(|message| message.role.as_str()),
            Some("user")
        );
    }

    #[test]
    fn reminder_only_batch_should_persist_history_without_activation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation =
            test_chat_conversation("conversation-reminder-no-activation", "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        let reminder_event = test_reminder_event("conversation-reminder-no-activation");

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            "conversation-reminder-no-activation",
            vec![reminder_event],
        ));
        assert_eq!(outcome, Ok(false), "只有提醒的批次不激活、正常收口");

        let updated = state_read_conversation_cached(&state, "conversation-reminder-no-activation")
            .expect("read updated conversation");
        assert!(
            updated
                .messages
                .iter()
                .any(|message| message_text_content(message).contains("系统提醒测试")),
            "提醒消息必须落进历史"
        );
        assert!(
            updated
                .messages
                .iter()
                .all(|message| message.role != "assistant"
                    || message_text_content(message).contains("系统提醒测试")),
            "不应产生新的助理回复"
        );
    }

    #[test]
    fn reminder_and_guided_same_batch_should_activate_with_both_persisted() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::AssistantStreaming)
            .expect("set streaming state");

        // 提醒入队（会话在忙时入队；它不激活也不打断）。
        let reminder_ingress = ingress_chat_event(&state, test_reminder_event("conversation-a"))
            .expect("queue reminder");
        let reminder_id = match reminder_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected reminder queued"),
        };
        let guided_ingress =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("queue guided");
        let guided_event_id = match guided_ingress {
            ChatEventIngress::Queued { event_id } => event_id,
            _ => panic!("expected guided queued"),
        };
        mark_queue_event_guided(&state, &guided_event_id).expect("mark guided");
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::Idle)
            .expect("restore idle");

        let claimed =
            claim_guided_queue_events_for_conversation(&state, "conversation-a").expect("claim batch");
        assert_eq!(claimed.len(), 2, "提醒与引导同批出队");
        let reminder = claimed
            .iter()
            .find(|event| event.id == reminder_id)
            .expect("reminder in batch");
        assert_eq!(reminder.queue_mode, ChatQueueMode::Reminder);
        assert!(!reminder.activate_assistant, "提醒事件本身仍不激活");
        let guided = claimed
            .iter()
            .find(|event| event.id == guided_event_id)
            .expect("guided in batch");
        assert!(guided.activate_assistant, "同批有引导时整批激活");
        assert!(
            claimed.iter().any(|event| event.activate_assistant),
            "批次 activate_assistant 必须有真值"
        );
        assert_eq!(guided.queue_mode, ChatQueueMode::Guided);
        assert!(
            claimed.iter().any(|event| event.queue_mode == ChatQueueMode::Reminder),
            "提醒事件必须出现在批次里"
        );
    }

    #[test]
    fn scheduler_should_allow_eight_conversations_and_queue_the_ninth() {
        let state = test_chat_runtime_state();
        for idx in 0..8 {
            let conversation_id = format!("conversation-{idx}");
            let ingress = ingress_chat_event(&state, test_pending_event(&conversation_id))
                .unwrap_or_else(|_| panic!("ingress {conversation_id}"));
            assert!(
                matches!(ingress, ChatEventIngress::Direct(_)),
                "expected direct ingress for {conversation_id}"
            );
        }

        let ninth = ingress_chat_event(&state, test_pending_event("conversation-8"))
            .expect("ingress ninth");
        assert!(matches!(ninth, ChatEventIngress::Queued { .. }));
        assert_eq!(total_queue_len(&state).expect("queue len"), 1);

        let claims = state
            .conversation_processing_claims
            .lock()
            .expect("lock claims");
        assert_eq!(claims.len(), 8);
        assert!(!claims.contains("conversation-8"));
    }

    #[test]
    fn compaction_state_should_only_block_its_own_conversation() {
        let state = test_chat_runtime_state();
        set_conversation_runtime_state(&state, "conversation-a", MainSessionState::OrganizingContext)
            .expect("set conversation state");

        let ingress_same =
            ingress_chat_event(&state, test_pending_event("conversation-a")).expect("same ingress");
        let ingress_other =
            ingress_chat_event(&state, test_pending_event("conversation-b")).expect("other ingress");

        assert!(matches!(ingress_same, ChatEventIngress::Queued { .. }));
        assert!(matches!(ingress_other, ChatEventIngress::Direct(_)));
    }

    #[test]
    fn ensure_main_conversation_index_should_keep_notification_home_stable() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut data = AppData::default();
        data.conversations = vec![
            test_chat_conversation("conversation-main", "inactive", &now),
            test_chat_conversation("conversation-sub", "active", &later),
        ];

        let idx = ensure_main_conversation_index(&mut data, &state, "", DEFAULT_AGENT_ID).expect("ensure main conversation index");

        assert_eq!(data.conversations[idx].id, SYSTEM_NOTIFICATION_CONVERSATION_ID);
        assert_eq!(data.conversations[idx].title, "P-ai系统");
        assert_eq!(
            data.conversations[idx].conversation_kind,
            CONVERSATION_KIND_SYSTEM_NOTIFICATION
        );
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID)
        );
        let previous_main = data
            .conversations
            .iter()
            .find(|conversation| conversation.id == "conversation-main")
            .expect("previous main conversation should stay as a normal chat");
        assert!(conversation_is_local_normal_chat(previous_main));
    }

    #[test]
    fn normalize_system_notification_conversation_should_restore_fixed_title() {
        let mut conversation = build_system_notification_conversation_record();
        conversation.title = "用户改过的名字".to_string();

        let changed = normalize_system_notification_conversation(&mut conversation);

        assert!(changed);
        assert_eq!(conversation.title, "P-ai系统");
    }

    #[test]
    fn notification_conversation_display_title_should_prefer_title_then_summary_then_time() {
        let expected_time_title = chrono::DateTime::parse_from_rfc3339("2026-07-13T10:20:00+08:00")
            .expect("parse fallback time")
            .with_timezone(&chrono::Local)
            .format("%m/%d %H:%M")
            .to_string();
        assert_eq!(
            notification_conversation_display_title_from_parts(
                "conversation-a",
                "正式标题",
                Some("摘要标题"),
                Some("2026-07-13T10:20:00+08:00"),
                "2026-07-13T10:00:00+08:00",
                "zh-CN",
            ),
            "正式标题"
        );
        assert_eq!(
            notification_conversation_display_title_from_parts(
                "conversation-a",
                "conversation-a",
                Some("摘要标题"),
                Some("2026-07-13T10:20:00+08:00"),
                "2026-07-13T10:00:00+08:00",
                "zh-CN",
            ),
            "摘要标题"
        );
        assert_eq!(
            notification_conversation_display_title_from_parts(
                "conversation-a",
                "",
                None,
                Some("2026-07-13T10:20:00+08:00"),
                "2026-07-13T10:00:00+08:00",
                "zh-CN",
            ),
            expected_time_title
        );
    }

    #[test]
    fn notification_title_from_parts_should_append_failure_suffix() {
        assert_eq!(
            notification_title_from_parts("会话标题", "zh-CN", false),
            "会话标题"
        );
        assert_eq!(
            notification_title_from_parts("会话标题", "zh-CN", true),
            "会话标题 · 失败"
        );
        assert_eq!(
            notification_title_from_parts("Session", "en-US", true),
            "Session · Failed"
        );
    }

    #[test]
    fn normalize_single_active_main_conversation_should_keep_inactive_main_foreground_chat_active() {
        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut data = AppData::default();
        let main = test_chat_conversation("conversation-main", "inactive", &now);
        data.conversations = vec![main, test_chat_conversation("conversation-sub", "active", &later)];

        let changed = normalize_single_active_main_conversation(&mut data);

        assert!(changed);
        assert_eq!(data.conversations[0].status, "active");
        assert_eq!(data.conversations[1].status, "active");
    }

    #[test]
    fn conversation_is_archived_should_require_archive_fields() {
        let now = now_iso();
        let conversation = test_chat_conversation("conversation-summary-only", "active", &now);

        assert!(!conversation_is_archived(&conversation));

        let item = build_chat_index_item(&conversation);
        assert!(!chat_index_item_is_archived(&item));
    }

    #[test]
    fn normalize_single_active_main_conversation_should_keep_all_foreground_chats_active() {
        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut data = AppData::default();
        data.conversations = vec![
            test_chat_conversation("conversation-main", "inactive", &now),
            test_chat_conversation("conversation-sub", "active", &later),
        ];

        let changed = normalize_single_active_main_conversation(&mut data);

        assert!(changed);
        assert_eq!(data.conversations[0].status, "active");
        assert_eq!(data.conversations[1].status, "active");
    }

    #[test]
    fn delegate_parse_session_parts_should_preserve_conversation_in_two_segment_session() {
        let (api_config_id, agent_id, conversation_id) =
            delegate_parse_session_parts("default-agent::conversation-sub");

        assert_eq!(api_config_id, "");
        assert_eq!(agent_id, "default-agent");
        assert_eq!(conversation_id.as_deref(), Some("conversation-sub"));
    }

    #[test]
    fn delegate_parse_session_parts_should_reject_legacy_three_segment_session() {
        let (api_config_id, agent_id, conversation_id) =
            delegate_parse_session_parts("api-config-a::default-agent::conversation-sub");

        assert_eq!(api_config_id, "");
        assert_eq!(agent_id, "");
        assert_eq!(conversation_id, None);
    }

    #[test]
    fn delegate_parse_session_parts_should_accept_remote_reply_delegate_session() {
        let (_, agent_id, conversation_id) = delegate_parse_session_parts(
            "agent-a::conversation-sub::remote_reply_delegate:delegate-a",
        );
        assert_eq!(agent_id, "agent-a");
        assert_eq!(conversation_id.as_deref(), Some("conversation-sub"));
    }

    #[test]
    fn delegate_session_helpers_should_handle_remote_reply_delegate_session() {
        let session_id = "agent-a::conversation-sub::remote_reply_delegate:delegate-a";

        assert_eq!(delegate_session_agent_id(session_id), "agent-a");
        assert_eq!(
            delegate_session_conversation_id(session_id).as_deref(),
            Some("conversation-sub")
        );
        assert!(delegate_session_is_remote_reply_delegate(session_id));
    }

    #[test]
    fn inflight_chat_key_should_join_agent_and_conversation() {
        assert_eq!(
            inflight_chat_key("agent-a", Some("conversation-main")),
            "agent-a::conversation-main"
        );
        assert_eq!(
            inflight_chat_key("agent-b", Some("conversation-main")),
            "agent-b::conversation-main"
        );
        assert_ne!(
            inflight_chat_key("agent-a", Some("conversation-main")),
            inflight_chat_key("agent-b", Some("conversation-main"))
        );
    }

    #[test]
    fn delegate_thread_chat_key_should_use_thread_agent() {
        let mut conversation = build_conversation_record(
            "api-a",
            "agent-a",
            "委托线程",
            CONVERSATION_KIND_DELEGATE,
            Some("conversation-root".to_string()),
            Some("delegate-a".to_string()),
        );
        conversation.id = "delegate-a".to_string();
        let thread = DelegateRuntimeThread {
            delegate_id: "delegate-a".to_string(),
            root_conversation_id: "conversation-root".to_string(),
            target_agent_id: "agent-b".to_string(),
            title: "委托线程".to_string(),
                call_stack: vec!["agent-root".to_string(), "agent-a".to_string()],
            parent_chat_session_key: Some("agent-root::conversation-root".to_string()),
            archived_at: None,
            conversation,
        };

        assert_eq!(
            delegate_thread_chat_key(&thread),
            "agent-a::delegate-a"
        );
    }

    #[test]
    fn delegate_runtime_thread_build_should_prefer_parent_session_workspace_for_async_delegate() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-delegate-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let root_workspace_path = temp_root.join("root-workspace");
        let current_workspace_path = temp_root.join("current-workspace");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&root_workspace_path).expect("create root workspace");
        std::fs::create_dir_all(&current_workspace_path).expect("create current workspace");

        let state = test_chat_runtime_state();
        std::fs::create_dir_all(&state.llm_workspace_path).expect("ensure llm workspace");
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");

        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-root".to_string(),
            title: "主会话".to_string(),
            agent_id: "agent-root".to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now.clone(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: Some(root_workspace_path.to_string_lossy().to_string()),
            shell_workspaces: vec![ShellWorkspaceConfig {
                id: "main-root".to_string(),
                name: "根会话目录".to_string(),
                path: terminal_path_for_user(&root_workspace_path),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                built_in: false,
            }],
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
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let parent_session_key = inflight_chat_key("dept-root", Some("conversation-root"));
        let mut session_conversation = build_conversation_record(
            "api-a",
            "agent-root",
            "当前运行会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        session_conversation.id = "conversation-root".to_string();
        session_conversation.shell_workspace_path =
            Some(current_workspace_path.to_string_lossy().to_string());
        session_conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "main-current".to_string(),
            name: "当前工作目录".to_string(),
            path: terminal_path_for_user(&current_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        state
            .terminal_session_roots
            .lock()
            .expect("terminal session roots")
            .insert(
                parent_session_key.clone(),
                current_workspace_path.to_string_lossy().to_string(),
            );
        state_schedule_conversation_persist(&state, &session_conversation)
            .expect("persist session conversation");

        let delegate = DelegateEntry {
            delegate_id: "delegate-async".to_string(),
            kind: DELEGATE_TOOL_KIND_USER_MENTION.to_string(),
            conversation_id: "conversation-root".to_string(),
            parent_delegate_id: None,
            source_agent_id: "agent-root".to_string(),
            target_agent_id: "agent-child".to_string(),
            title: "异步委托".to_string(),
            why: "背景".to_string(),
            goal: "目标".to_string(),
            todo: "待办".to_string(),
            prompt: "目标".to_string(),
            notify_assistant_when_done: false,
            call_stack: vec!["agent-root".to_string(), "agent-child".to_string()],
            created_at: now.clone(),
            updated_at: now,
            status: "pending".to_string(),
            delivered_at: None,
            completed_at: None,
        };

        let workspace_snapshot = delegate_capture_workspace_snapshot(
            &state,
            &delegate.conversation_id,
            Some(parent_session_key.as_str()),
        );
        let thread = delegate_runtime_thread_build(
            &delegate,
            Some("api-a"),
            workspace_snapshot,
            Some(parent_session_key),
        );

        assert_eq!(
            thread.conversation.shell_workspace_path.as_deref(),
            Some(current_workspace_path.to_string_lossy().as_ref())
        );
        assert_eq!(
            thread.conversation.shell_workspaces.first().map(|item| item.path.as_str()),
            Some(terminal_path_for_user(&current_workspace_path).as_str())
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn delegate_runtime_thread_build_should_inherit_session_workspaces_without_locked_root() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-delegate-workspaces-only-test-{}",
            uuid::Uuid::new_v4()
        ));
        let current_workspace_path = temp_root.join("current-workspace");
        std::fs::create_dir_all(&current_workspace_path).expect("create current workspace");

        let state = test_chat_runtime_state();
        let now = now_iso();
        let parent_session_key = inflight_chat_key("dept-root", Some("conversation-root"));
        let mut session_conversation = build_conversation_record(
            "api-a",
            "agent-root",
            "当前运行会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        session_conversation.id = "conversation-root".to_string();
        session_conversation.shell_workspace_path = None;
        session_conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "main-current".to_string(),
            name: "当前工作目录".to_string(),
            path: terminal_path_for_user(&current_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        state
            .terminal_session_roots
            .lock()
            .expect("terminal session roots")
            .insert(
                parent_session_key.clone(),
                current_workspace_path.to_string_lossy().to_string(),
            );
        state_schedule_conversation_persist(&state, &session_conversation)
            .expect("persist session conversation");

        let delegate = DelegateEntry {
            delegate_id: "delegate-workspaces-only".to_string(),
            kind: DELEGATE_TOOL_KIND_USER_MENTION.to_string(),
            conversation_id: "conversation-root".to_string(),
            parent_delegate_id: None,
            source_agent_id: "agent-root".to_string(),
            target_agent_id: "agent-child".to_string(),
            title: "异步委托".to_string(),
            why: "背景".to_string(),
            goal: "目标".to_string(),
            todo: "待办".to_string(),
            prompt: "目标".to_string(),
            notify_assistant_when_done: false,
            call_stack: vec!["agent-root".to_string(), "agent-child".to_string()],
            created_at: now.clone(),
            updated_at: now,
            status: "pending".to_string(),
            delivered_at: None,
            completed_at: None,
        };

        let workspace_snapshot = delegate_capture_workspace_snapshot(
            &state,
            &delegate.conversation_id,
            Some(parent_session_key.as_str()),
        );
        let thread = delegate_runtime_thread_build(
            &delegate,
            Some("api-a"),
            workspace_snapshot,
            Some(parent_session_key),
        );

        assert_eq!(thread.conversation.shell_workspace_path, None);
        assert_eq!(
            thread.conversation.shell_workspaces.first().map(|item| item.path.as_str()),
            Some(terminal_path_for_user(&current_workspace_path).as_str())
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn runtime_control_should_keep_conversation_bound_agent() {
        let state = test_chat_runtime_state();
        let mut old_agent = default_agent();
        old_agent.id = "old-agent".to_string();
        let mut new_agent = default_agent();
        new_agent.id = "new-agent".to_string();

        let config = AppConfig {
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[old_agent.clone(), new_agent.clone(), default_user_persona()],
        )
        .expect("write agents");

        let mut conversation = build_conversation_record(
            "api-a",
            &old_agent.id,
            "旧人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = "conversation-stop".to_string();
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let agent_id = resolve_runtime_control_agent_id(
            &state,
            Some("new-agent"),
            Some("conversation-stop"),
        )
        .expect("resolve runtime control identity");

        assert_eq!(agent_id, "old-agent");
        assert_eq!(
            inflight_chat_key(&agent_id, Some("conversation-stop")),
            "old-agent::conversation-stop"
        );
        assert_ne!(
            inflight_chat_key(&agent_id, Some("conversation-stop")),
            inflight_chat_key("new-agent", Some("conversation-stop"))
        );
    }

    #[test]
    fn runtime_control_should_fallback_to_requested_agent_when_conversation_agent_empty() {
        let state = test_chat_runtime_state();
        let mut agent = default_agent();
        agent.id = "fallback-agent".to_string();
        let config = AppConfig {
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("write agents");

        let mut conversation = build_conversation_record(
            "api-a",
            &agent.id,
            "缺少固化人格",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = "conversation-empty-agent".to_string();
        conversation.agent_id = String::new();
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let agent_id = resolve_runtime_control_agent_id(
            &state,
            Some(&agent.id),
            Some("conversation-empty-agent"),
        )
        .expect("empty conversation agent should fall back to requested agent");

        assert_eq!(agent_id, "fallback-agent");
    }

    #[test]
    fn assemble_runtime_tools_should_not_gate_delegate_by_executor_agent() {
        let state = test_chat_runtime_state();
        let mut shared_agent = default_agent();
        shared_agent.id = "shared-agent".to_string();
        shared_agent.name = "共享人格".to_string();
        shared_agent.child_agent_ids = Vec::new();
        shared_agent.permission_control = AgentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: vec!["fetch".to_string(), "delegate".to_string()],
            skill_names: Vec::new(),
            mcp_tool_names: Vec::new(),
        };

        let mut selected_api = ApiConfig::default();
        selected_api.id = "api-a".to_string();
        selected_api.name = "测试模型".to_string();
        selected_api.request_format = RequestFormat::OpenAI;
        selected_api.enable_text = true;
        selected_api.enable_tools = true;
        selected_api.base_url = "https://api.openai.com/v1".to_string();
        selected_api.api_key = "k".to_string();
        selected_api.model = "gpt-4o-mini".to_string();

        let config = AppConfig {
            api_configs: vec![selected_api.clone()],
            api_providers: Vec::new(),
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[shared_agent.clone(), default_user_persona()])
            .expect("write agents");

        let conversation = build_conversation_record(
            &selected_api.id,
            &shared_agent.id,
            "叶子人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");
        refresh_global_tool_schema_cache(&state);

        let session_id = format!("{}::{}", shared_agent.id, conversation.id);
        let assembly = test_runtime()
            .block_on(assemble_runtime_tools(
                &config,
                &selected_api,
                &shared_agent,
                Some(&state),
                &session_id,
            ));

        // 没有下级、与谁都没有上下级关系的人格，delegate 仍应出现在可用工具里。
        assert!(!assembly.tool_manifest.iter().any(|item| {
            item.get("source").and_then(Value::as_str) == Some("runtime_policy")
                && item.get("name").and_then(Value::as_str) == Some("delegate")
                && item.get("enabled").and_then(Value::as_bool) == Some(false)
        }));
        assert!(assembly.tool_definitions.iter().any(|tool| tool.name == "delegate"));
        assert!(assembly.tools.iter().any(|tool| tool.name() == "delegate"));
        // 权限白名单照旧生效：名单内的 fetch 可用，名单外的 config 不可用。
        assert!(assembly.tool_definitions.iter().any(|tool| tool.name == "fetch"));
        assert!(assembly.tools.iter().any(|tool| tool.name() == "fetch"));
        assert!(!assembly.tool_definitions.iter().any(|tool| tool.name == "config"));
        assert!(!assembly.tools.iter().any(|tool| tool.name() == "config"));
    }

    #[test]
    fn assemble_runtime_tools_should_keep_goal_tools_and_gate_contact_tools_by_conversation_state() {
        let state = test_chat_runtime_state();
        let mut agent = default_agent();
        agent.id = "state-agent".to_string();

        let mut selected_api = ApiConfig::default();
        selected_api.id = api_endpoint_id("provider-a", "model-a", &default_reasoning_effort());
        selected_api.name = "测试模型".to_string();
        selected_api.request_format = RequestFormat::OpenAI;
        selected_api.enable_text = true;
        selected_api.enable_tools = true;
        selected_api.base_url = "https://api.openai.com/v1".to_string();
        selected_api.api_key = "k".to_string();
        selected_api.model = "gpt-4o-mini".to_string();

        // apiConfigs 是派生数据、不落盘（写盘前清空，读回时按 apiProviders 重算），
        // 供应商必须走 apiProviders 造；否则读回时配置里一个模型都没有，
        // `normalize_app_config` 会把整份配置重置为默认，渠道配置随之丢失。
        let mut config = AppConfig {
            api_configs: vec![selected_api.clone()],
            api_providers: vec![ApiProviderConfig {
                id: "provider-a".to_string(),
                name: "测试供应商".to_string(),
                base_url: "https://api.openai.com/v1".to_string(),
                api_keys: vec!["k".to_string()],
                models: vec![ApiModelConfig {
                    model: "gpt-4o-mini".to_string(),
                    ..ApiModelConfig::default()
                }],
                ..ApiProviderConfig::default()
            }],
            ..AppConfig::default()
        };
        config.remote_im_channels.push(RemoteImChannelConfig {
            short_id: None,
            id: "channel-a".to_string(),
            name: "测试渠道".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            enabled: true,
            credentials: serde_json::json!({ "mockSend": true }),
            allow_send_files: true,
            ..Default::default()
        });
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("write agents");

        let local_without_goal = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "普通会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        let mut local_with_goal = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "目标会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        local_with_goal.id = "conversation-with-goal".to_string();
        local_with_goal.active_goal = Some(ConversationGoalState {
            goal_id: "goal-a".to_string(),
            status: "active".to_string(),
            objective: "继续推进".to_string(),
            started_at: now_iso(),
            ended_at: None,
            usage_start: ConversationCumulativeUsage::default(),
            usage_end: None,
        });
        let private_contact = RemoteImContact {
            id: "contact-private".to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "private-a".to_string(),
            remote_contact_name: "私聊联系人".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: true,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: Some(agent.id.clone()),
            bound_conversation_id: Some("conversation-remote-private".to_string()),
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
        let group_contact = RemoteImContact {
            id: "contact-group".to_string(),
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "group-a".to_string(),
            remote_contact_name: "群聊联系人".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: true,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: Some(agent.id.clone()),
            bound_conversation_id: Some("conversation-remote-group".to_string()),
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
        state_service_upsert_remote_im_contact(&state, &private_contact).expect("write private contact");
        state_service_upsert_remote_im_contact(&state, &group_contact).expect("write group contact");

        let mut remote_private_contact = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "私聊联系人会话",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&private_contact)),
            None,
        );
        remote_private_contact.id = "conversation-remote-private".to_string();
        let mut remote_group_contact = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "群聊联系人会话",
            CONVERSATION_KIND_REMOTE_IM_CONTACT,
            Some(remote_im_contact_conversation_key(&group_contact)),
            None,
        );
        remote_group_contact.id = "conversation-remote-group".to_string();
        let mut delegate_conversation = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "委托会话",
            CONVERSATION_KIND_DELEGATE,
            Some(local_without_goal.id.clone()),
            Some("delegate-runtime".to_string()),
        );
        delegate_conversation.id = "conversation-delegate".to_string();
        let mut system_conversation = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "系统通知会话",
            CONVERSATION_KIND_SYSTEM_NOTIFICATION,
            None,
            None,
        );
        system_conversation.id = "conversation-system-notification".to_string();

        for conversation in [
            &local_without_goal,
            &local_with_goal,
            &remote_private_contact,
            &remote_group_contact,
            &delegate_conversation,
            &system_conversation,
        ] {
            state_schedule_conversation_persist(&state, conversation)
                .expect("persist conversation");
        }
        refresh_global_tool_schema_cache(&state);

        let assemble_for = |conversation_id: &str| {
            let session_id = format!("{}::{}", agent.id, conversation_id);
            test_runtime()
                .block_on(assemble_runtime_tools(
                    &config,
                    &selected_api,
                    &agent,
                    Some(&state),
                    &session_id,
                ))
        };
        let has_attached_schema = |assembly: &RuntimeToolAssembly, name: &str| {
            assembly.tool_manifest.iter().any(|item| {
                item.get("name").and_then(Value::as_str) == Some(name)
                    && item.get("enabled").and_then(Value::as_bool) == Some(true)
                    && item.get("attached").and_then(Value::as_bool) == Some(true)
            })
        };
        let has_executor = |assembly: &RuntimeToolAssembly, name: &str| {
            assembly.tools.iter().any(|tool| tool.name() == name)
        };
        let has_definition = |assembly: &RuntimeToolAssembly, name: &str| {
            assembly.tool_definitions.iter().any(|def| def.name == name)
        };
        let assert_attached_sets_equal = |assembly: &RuntimeToolAssembly| {
            let mut definition_names = assembly
                .tool_definitions
                .iter()
                .map(|definition| definition.name.clone())
                .collect::<Vec<_>>();
            let mut executor_names = assembly
                .tools
                .iter()
                .map(|tool| tool.name())
                .collect::<Vec<_>>();
            let mut manifest_names = assembly
                .tool_manifest
                .iter()
                .filter(|item| {
                    item.get("enabled").and_then(Value::as_bool) == Some(true)
                        && item.get("attached").and_then(Value::as_bool) == Some(true)
                })
                .filter_map(|item| item.get("name").and_then(Value::as_str).map(str::to_string))
                .collect::<Vec<_>>();
            definition_names.sort();
            executor_names.sort();
            manifest_names.sort();
            assert_eq!(definition_names, executor_names);
            assert_eq!(definition_names, manifest_names);
        };

        let local_without_goal_assembly = assemble_for(&local_without_goal.id);
        assert!(has_attached_schema(&local_without_goal_assembly, "create_goal"));
        assert!(has_executor(&local_without_goal_assembly, "create_goal"));
        assert!(has_definition(&local_without_goal_assembly, "create_goal"));
        assert!(has_attached_schema(&local_without_goal_assembly, "update_goal"));
        assert!(has_executor(&local_without_goal_assembly, "update_goal"));
        assert!(!has_attached_schema(&local_without_goal_assembly, "contact_reply"));
        assert!(!has_executor(&local_without_goal_assembly, "contact_reply"));
        assert!(!has_definition(&local_without_goal_assembly, "contact_reply"));
        assert!(!has_definition(&local_without_goal_assembly, "contact_no_reply"));
        assert!(!has_definition(&local_without_goal_assembly, "contact_send_files"));
        assert_attached_sets_equal(&local_without_goal_assembly);

        let local_with_goal_assembly = assemble_for(&local_with_goal.id);
        assert!(has_attached_schema(&local_with_goal_assembly, "create_goal"));
        assert!(has_executor(&local_with_goal_assembly, "create_goal"));
        assert!(has_attached_schema(&local_with_goal_assembly, "update_goal"));
        assert!(has_executor(&local_with_goal_assembly, "update_goal"));
        assert!(!has_attached_schema(&local_with_goal_assembly, "contact_reply"));
        assert!(!has_executor(&local_with_goal_assembly, "contact_reply"));
        assert!(!has_definition(&local_with_goal_assembly, "contact_reply"));
        assert!(!has_definition(&local_with_goal_assembly, "contact_no_reply"));
        assert!(!has_definition(&local_with_goal_assembly, "contact_send_files"));
        assert_attached_sets_equal(&local_with_goal_assembly);

        let remote_private_contact_assembly = assemble_for(&remote_private_contact.id);
        assert!(has_attached_schema(&remote_private_contact_assembly, "create_goal"));
        assert!(has_executor(&remote_private_contact_assembly, "create_goal"));
        assert!(!has_attached_schema(&remote_private_contact_assembly, "contact_reply"));
        assert!(!has_executor(&remote_private_contact_assembly, "contact_reply"));
        assert!(!has_definition(&remote_private_contact_assembly, "contact_reply"));
        assert!(has_attached_schema(&remote_private_contact_assembly, "contact_send_files"));
        assert!(has_executor(&remote_private_contact_assembly, "contact_send_files"));
        assert!(!has_attached_schema(&remote_private_contact_assembly, "contact_no_reply"));
        assert!(!has_executor(&remote_private_contact_assembly, "contact_no_reply"));
        assert!(!has_definition(&remote_private_contact_assembly, "contact_no_reply"));
        assert_attached_sets_equal(&remote_private_contact_assembly);

        let remote_group_contact_assembly = assemble_for(&remote_group_contact.id);
        assert!(!has_attached_schema(&remote_group_contact_assembly, "create_goal"));
        assert!(!has_executor(&remote_group_contact_assembly, "create_goal"));
        assert!(!has_definition(&remote_group_contact_assembly, "create_goal"));
        assert!(!has_attached_schema(&remote_group_contact_assembly, "update_goal"));
        assert!(!has_executor(&remote_group_contact_assembly, "update_goal"));
        assert!(!has_definition(&remote_group_contact_assembly, "update_goal"));
        assert!(has_attached_schema(&remote_group_contact_assembly, "timer"));
        assert!(has_executor(&remote_group_contact_assembly, "timer"));
        assert!(!has_attached_schema(&remote_group_contact_assembly, "contact_reply"));
        assert!(!has_executor(&remote_group_contact_assembly, "contact_reply"));
        assert!(has_attached_schema(&remote_group_contact_assembly, "contact_send_files"));
        assert!(has_executor(&remote_group_contact_assembly, "contact_send_files"));
        assert!(!has_attached_schema(&remote_group_contact_assembly, "contact_no_reply"));
        assert!(!has_executor(&remote_group_contact_assembly, "contact_no_reply"));
        assert!(!has_definition(&remote_group_contact_assembly, "contact_no_reply"));
        assert_attached_sets_equal(&remote_group_contact_assembly);

        let remote_group_delegate_session = format!(
            "{}::{}::remote_reply_delegate:delegate-a",
            agent.id, remote_group_contact.id
        );
        let remote_group_delegate_assembly = test_runtime().block_on(assemble_runtime_tools(
            &config,
            &selected_api,
            &agent,
            Some(&state),
            &remote_group_delegate_session,
        ));
        assert!(!has_attached_schema(&remote_group_delegate_assembly, "create_goal"));
        assert!(!has_executor(&remote_group_delegate_assembly, "create_goal"));
        assert!(!has_attached_schema(&remote_group_delegate_assembly, "update_goal"));
        assert!(!has_executor(&remote_group_delegate_assembly, "update_goal"));
        assert!(has_attached_schema(&remote_group_delegate_assembly, "timer"));
        assert!(has_executor(&remote_group_delegate_assembly, "timer"));
        // 应答委托里可以建定时器；空 conversationId＝全局定时器，只能走委托。
        let created_timer = test_runtime()
            .block_on(builtin_timer(
                &state,
                &remote_group_delegate_session,
                TimerToolArgs {
                    action: "create".to_string(),
                    timer_id: None,
                    message: Some("跟进群聊事项".to_string()),
                    conversation_id: Some(String::new()),
                    dispatch_mode: None,
                    enabled: None,
                    run_at: Some(now_iso()),
                    cron: None,
                    end_at: None,
                },
            ))
            .expect("remote reply delegate should create a timer");
        let created_timer_id = created_timer
            .get("id")
            .and_then(Value::as_str)
            .expect("created timer id")
            .to_string();
        let stored_created_timer =
            timer_store_get_record(&state.data_path, &created_timer_id)
                .expect("read created timer");
        assert_eq!(stored_created_timer.conversation_id, None);
        assert_eq!(
            stored_created_timer.dispatch_mode,
            TimerDispatchMode::Delegate
        );
        assert_eq!(
            runtime_builtin_tool_authorization_error(
                &state,
                "create_goal",
                &remote_group_delegate_session,
                "assistant-department",
            )
            .as_deref(),
            Some("远程群聊的应答委托禁止使用 Goal 工具")
        );
        assert_attached_sets_equal(&remote_group_delegate_assembly);

        let mut disabled_channel_config = config.clone();
        disabled_channel_config.remote_im_channels[0].enabled = false;
        state_write_config_cached(&state, &disabled_channel_config)
            .expect("disable remote channel in config cache");
        let disabled_channel_assembly = test_runtime().block_on(assemble_runtime_tools(
            &disabled_channel_config,
            &selected_api,
            &agent,
            Some(&state),
            &remote_group_delegate_session,
        ));
        assert!(!has_attached_schema(&disabled_channel_assembly, "create_goal"));
        assert!(!has_executor(&disabled_channel_assembly, "create_goal"));
        assert!(!has_attached_schema(&disabled_channel_assembly, "update_goal"));
        assert!(!has_executor(&disabled_channel_assembly, "update_goal"));
        assert_eq!(
            runtime_builtin_tool_authorization_error(
                &state,
                "create_goal",
                &remote_group_delegate_session,
                "assistant-department",
            )
            .as_deref(),
            Some("远程群聊的应答委托禁止使用 Goal 工具")
        );
        assert_attached_sets_equal(&disabled_channel_assembly);

        let delegate_assembly = assemble_for(&delegate_conversation.id);
        assert!(!has_attached_schema(&delegate_assembly, "timer"));
        assert!(!has_executor(&delegate_assembly, "timer"));
        assert!(!has_definition(&delegate_assembly, "timer"));
        assert!(!has_attached_schema(&delegate_assembly, "plan"));
        assert!(!has_executor(&delegate_assembly, "plan"));
        assert!(!has_definition(&delegate_assembly, "plan"));
        assert_attached_sets_equal(&delegate_assembly);

        let system_assembly = assemble_for(&system_conversation.id);
        assert!(!has_attached_schema(&system_assembly, "plan"));
        assert!(!has_executor(&system_assembly, "plan"));
        assert!(!has_definition(&system_assembly, "plan"));
        assert_attached_sets_equal(&system_assembly);
    }

    #[test]
    fn builtin_timer_should_reject_delegate_conversation() {
        let state = test_chat_runtime_state();
        let mut agent = default_agent();
        agent.id = "delegate-agent".to_string();
        let now = now_iso();

        let mut delegate_conversation = build_conversation_record(
            "api-a",
            &agent.id,
            "委托会话",
            CONVERSATION_KIND_DELEGATE,
            Some("conversation-root".to_string()),
            Some("delegate-task-loop".to_string()),
        );
        delegate_conversation.id = "conversation-delegate-task".to_string();
        state_schedule_conversation_persist(&state, &delegate_conversation)
            .expect("persist delegate conversation");

        let session_id = format!("{}::{}", agent.id, delegate_conversation.id);
        let err = test_runtime()
            .block_on(builtin_timer(
                &state,
                &session_id,
                TimerToolArgs {
                    action: "create".to_string(),
                    timer_id: None,
                    message: Some("递归定时器".to_string()),
                    conversation_id: Some(String::new()),
                    dispatch_mode: None,
                    enabled: None,
                    run_at: Some(now),
                    cron: None,
                    end_at: None,
                },
            ))
            .expect_err("delegate conversation should reject timer tool");

        assert!(err.contains("委托线程中禁止增删定时器"));
    }

    #[test]
    fn common_delegate_preflight_should_resolve_source_agent_from_delegate_thread() {
        let state = test_chat_runtime_state();
        let mut shared_agent = default_agent();
        shared_agent.id = "shared-agent".to_string();
        shared_agent.name = "共享人格".to_string();

        let mut target_agent = default_agent();
        target_agent.id = "target-agent".to_string();
        target_agent.name = "目标人格".to_string();
        target_agent.is_subagent = true;
        shared_agent.child_agent_ids = vec![target_agent.id.clone()];

        state_write_agents_cached(
            &state,
            &[
                shared_agent.clone(),
                target_agent.clone(),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let mut delegate_conversation = build_conversation_record(
            "api-a",
            &shared_agent.id,
            "委托线程",
            CONVERSATION_KIND_DELEGATE,
            Some("conversation-root".to_string()),
            Some("delegate-child".to_string()),
        );
        delegate_conversation.id = "delegate-child".to_string();
        let thread = DelegateRuntimeThread {
            delegate_id: "delegate-child".to_string(),
            root_conversation_id: "conversation-root".to_string(),
            target_agent_id: shared_agent.id.clone(),
            title: "委托线程".to_string(),
                call_stack: vec![shared_agent.id.clone()],
            parent_chat_session_key: Some(format!("{}::conversation-root", shared_agent.id)),
            archived_at: None,
            conversation: delegate_conversation,
        };
        state
            .delegate_runtime_threads
            .lock()
            .expect("delegate runtime threads")
            .insert(thread.delegate_id.clone(), thread);

        let preflight = common_delegate_preflight(
            &state,
            &shared_agent.id,
            Some("delegate-child"),
            &target_agent.id,
        )
        .expect("resolve nested sync delegate preflight");
        let call_stack = resolve_delegate_call_stack(
            preflight.current_thread.as_ref(),
            &preflight.source_agent,
            &preflight.target_agent,
        )
        .expect("resolve call stack");

        assert_eq!(preflight.source_agent.id, "shared-agent");
        assert_eq!(preflight.target_agent.id, "target-agent");
        assert_eq!(preflight.root_conversation_id, "conversation-root");
        assert_eq!(
            call_stack,
            vec!["shared-agent".to_string(), "target-agent".to_string()]
        );
    }

    #[test]
    fn common_delegate_preflight_should_resolve_source_agent_from_source_conversation() {
        let state = test_chat_runtime_state();
        let mut shared_agent = default_agent();
        shared_agent.id = "shared-agent-explicit-source".to_string();
        shared_agent.name = "共享人格".to_string();

        let mut other_agent = default_agent();
        other_agent.id = "other-agent".to_string();
        other_agent.name = "传入但非来源人格".to_string();

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                shared_agent.clone(),
                other_agent.clone(),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let conversation = build_conversation_record(
            "api-a",
            &shared_agent.id,
            "来源会话人格优先",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        // 传入的 source_agent_id 与来源会话不一致时，以来源会话上的人格为准。
        let preflight = common_delegate_preflight(
            &state,
            &other_agent.id,
            Some(&conversation.id),
            &shared_agent.id,
        )
        .expect("resolve delegate preflight");

        assert_eq!(preflight.source_agent.id, shared_agent.id);
        assert_eq!(preflight.target_agent.id, shared_agent.id);
        assert_eq!(preflight.root_conversation_id, conversation.id);
    }

    #[test]
    fn common_delegate_preflight_should_reject_unknown_target_agent() {
        let state = test_chat_runtime_state();
        let mut source_agent = default_agent();
        source_agent.id = "source-agent".to_string();
        source_agent.name = "源人格".to_string();

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[source_agent.clone(), default_user_persona()])
            .expect("write agents");

        let conversation = build_conversation_record(
            "api-a",
            &source_agent.id,
            "源人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let result = common_delegate_preflight(
            &state,
            &source_agent.id,
            Some(&conversation.id),
            "missing-agent",
        );

        assert!(result.is_err());
    }

    #[test]
    fn subagent_target_should_be_delegable_without_organization_relation() {
        // 测的是「资格与组织关系无关」：目标是子智能体但不在任何父子边上，仍应可委托。
        // 「任何人都能被委托」的旧不变量已被新需求覆盖（只有子智能体），不在此测。
        let state = test_chat_runtime_state();
        let mut source_agent = default_agent();
        source_agent.id = "source-agent".to_string();
        source_agent.name = "源人格".to_string();
        source_agent.child_agent_ids = Vec::new();

        let mut target_agent = default_deputy_agent();
        target_agent.id = "target-agent".to_string();
        target_agent.name = "目标人格".to_string();

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                source_agent.clone(),
                target_agent.clone(),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let conversation = build_conversation_record(
            "api-a",
            &source_agent.id,
            "源人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let preflight = common_delegate_preflight(
            &state,
            &source_agent.id,
            Some(&conversation.id),
            &target_agent.id,
        )
        .expect("子智能体即使不在父子边上也应可调度");

        assert_eq!(preflight.source_agent.id, source_agent.id);
        assert_eq!(preflight.target_agent.id, target_agent.id);
        assert_eq!(preflight.root_conversation_id, conversation.id);
        assert!(validate_delegate_target_is_teammate(&preflight).is_ok());

        // 反向：同一位置换成普通人格，无组织关系不能放行——「可委托」只看子智能体标记。
        let mut plain_preflight = preflight.clone();
        plain_preflight.target_agent.is_subagent = false;
        plain_preflight
            .agents
            .iter_mut()
            .find(|agent| agent.id == target_agent.id)
            .expect("plain fixture agent")
            .is_subagent = false;
        let err = validate_delegate_target_is_teammate(&plain_preflight)
            .expect_err("普通人格无组织关系也不能委托");
        assert!(err.contains("只能委托子智能体（worker / reviewer / explore）"), "{err}");
    }

    fn delegate_preflight_for(
        agents: Vec<AgentProfile>,
        source_agent_id: &str,
        target_agent_id: &str,
    ) -> DelegatePreflight {
        let source_agent = agents
            .iter()
            .find(|agent| agent.id == source_agent_id)
            .cloned()
            .expect("source agent");
        let target_agent = agents
            .iter()
            .find(|agent| agent.id == target_agent_id)
            .cloned()
            .expect("target agent");
        DelegatePreflight {
            config: AppConfig::default(),
            agents,
            source_agent,
            target_agent,
            root_conversation_id: "conversation-delegate-preflight".to_string(),
            current_thread: None,
        }
    }

    #[test]
    fn delegate_target_should_reject_plain_leader_persona() {
        // 新口径：只有子智能体可被委托，普通队长人格也不放行（不再看组织关系）。
        let mut leader = default_agent();
        leader.id = "leader-agent".to_string();
        leader.name = "队长".to_string();
        let mut member = default_agent();
        member.id = "member-agent".to_string();
        member.name = "队员".to_string();
        leader.child_agent_ids = vec![member.id.clone()];

        let preflight = delegate_preflight_for(
            vec![leader, member, default_user_persona()],
            "member-agent",
            "leader-agent",
        );

        let err = validate_delegate_target_is_teammate(&preflight).expect_err("普通队长不可委托");
        assert!(err.contains("只能委托子智能体（worker / reviewer / explore）"), "{err}");
    }

    #[test]
    fn delegate_target_should_reject_external_agent() {
        // 外部智能体只能经 team_recruit 招募为队友，不能作为委托目标。
        let mut source = default_agent();
        source.id = "source-agent".to_string();
        source.name = "源人格".to_string();
        let mut external = default_agent();
        external.id = "ext-codex".to_string();
        external.name = "小码".to_string();
        external.external = Some(ExternalAgentSpec {
            backend: "codex".to_string(),
            ..ExternalAgentSpec::default()
        });

        let preflight = delegate_preflight_for(
            vec![source, external, default_user_persona()],
            "source-agent",
            "ext-codex",
        );

        let err = validate_delegate_target_is_teammate(&preflight)
            .expect_err("外部智能体不能被委托");
        assert!(err.contains("外部智能体不能作为委托目标"), "{err}");
    }

    #[test]
    fn delegate_target_should_reject_user_system_and_self() {
        let mut teammate = default_agent();
        teammate.id = "teammate-agent".to_string();
        teammate.name = "队友".to_string();
        let mut source = default_agent();
        source.id = "source-agent".to_string();
        source.name = "源人格".to_string();

        let agents = vec![
            source.clone(),
            teammate,
            default_user_persona(),
            default_system_persona(),
        ];
        let user_persona = default_user_persona();
        let system_persona = default_system_persona();

        let user_preflight =
            delegate_preflight_for(agents.clone(), &source.id, &user_persona.id);
        assert!(validate_delegate_target_is_teammate(&user_preflight).is_err());

        let system_preflight =
            delegate_preflight_for(agents.clone(), &source.id, &system_persona.id);
        assert!(validate_delegate_target_is_teammate(&system_preflight).is_err());

        let self_preflight = delegate_preflight_for(agents, &source.id, &source.id);
        assert!(validate_delegate_target_is_teammate(&self_preflight).is_err());
    }

    #[test]
    fn common_delegate_preflight_should_accept_child_agent() {
        let state = test_chat_runtime_state();
        let mut parent_agent = default_agent();
        parent_agent.id = "parent-agent".to_string();
        parent_agent.name = "主负责人格".to_string();

        let mut private_agent = default_agent();
        private_agent.id = "private-agent".to_string();
        private_agent.name = "私域人格".to_string();
        private_agent.is_subagent = true;

        parent_agent.child_agent_ids = vec![private_agent.id.clone()];

        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                parent_agent.clone(),
                private_agent.clone(),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let conversation = build_conversation_record(
            "api-a",
            &parent_agent.id,
            "主负责人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let preflight = common_delegate_preflight(
            &state,
            &parent_agent.id,
            Some(&conversation.id),
            &private_agent.id,
        )
        .expect("resolve private child delegate preflight");

        assert_eq!(preflight.source_agent.id, parent_agent.id);
        assert_eq!(preflight.target_agent.id, private_agent.id);
        assert_eq!(preflight.root_conversation_id, conversation.id);
        assert!(validate_delegate_target_is_teammate(&preflight).is_ok());
    }

    #[test]
    fn resolve_user_async_delegate_plan_should_accept_builtin_subagent_and_reject_others() {
        let state = test_chat_runtime_state();
        let mut selected_api = ApiConfig::default();
        // 模型 id 用 `provider::model` 形式：`resolve_chat_api_config_id` 不做 endpoint 拆分，
        // 要求人格绑定的 id 与 api_configs 条目完全同名。
        selected_api.id = api_endpoint_id("api-a", "api-a-model-default", &default_reasoning_effort());
        selected_api.name = "测试模型".to_string();
        selected_api.request_format = RequestFormat::OpenAI;
        selected_api.enable_text = true;
        selected_api.enable_tools = true;
        selected_api.base_url = "https://api.openai.com/v1".to_string();
        selected_api.api_key = "k".to_string();
        selected_api.model = "gpt-4o-mini".to_string();

        let mut parent_agent = default_agent();
        parent_agent.id = "parent-agent".to_string();
        parent_agent.name = "主负责人格".to_string();

        let mut private_agent = default_agent();
        private_agent.id = "private-agent".to_string();
        private_agent.name = "私域人格".to_string();
        private_agent.is_subagent = true;
        private_agent.api_config_ids =
            vec![api_endpoint_id("api-a", "api-a-model-default", &default_reasoning_effort())];
        private_agent.api_config_id = api_endpoint_id("api-a", "api-a-model-default", &default_reasoning_effort());

        // 用户侧只能发起三种内置子智能体委托（worker / reviewer / explore）。
        let mut builtin_worker = default_deputy_agent();
        builtin_worker.api_config_ids = private_agent.api_config_ids.clone();
        builtin_worker.api_config_id = private_agent.api_config_id.clone();

        let config = AppConfig {
            api_configs: vec![selected_api.clone()],
            api_providers: Vec::new(),
            expert_api_config_id: selected_api.id.clone(),
            ..AppConfig::default()
        };
        // 直接写缓存：走 `write_config` 会被 `normalize_app_config` 的 legacy 迁移搬进 provider
        // 并重建 api_configs，人格绑定的 endpoint id 就对不上了。
        state_write_config_cached(&state, &config).expect("write config");
        let mut plain_agent = default_agent();
        plain_agent.id = "plain-agent".to_string();
        plain_agent.name = "普通人格".to_string();
        plain_agent.api_config_ids = private_agent.api_config_ids.clone();
        plain_agent.api_config_id = private_agent.api_config_id.clone();

        state_write_agents_cached(
            &state,
            &[
                parent_agent.clone(),
                private_agent.clone(),
                builtin_worker.clone(),
                plain_agent.clone(),
                default_user_persona(),
            ],
        )
        .expect("write agents");

        let conversation = build_conversation_record(
            &selected_api.id,
            &parent_agent.id,
            "主负责人格会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let (plan, selected_count) = resolve_user_async_delegate_plan(
            &state,
            &SubmitUserAsyncDelegateInput {
                conversation_id: conversation.id.clone(),
                target_agent_id: Some(builtin_worker.id.clone()),
                preset_id: None,
                why: None,
                goal: Some("请调查这个问题".to_string()),
                todo: None,
                api_config_id: None,
                background: None,
                question: None,
                focus: None,
                selected_message_ids: Vec::new(),
            },
        )
        .expect("resolve async delegate plan");

        assert_eq!(selected_count, 0);
        assert_eq!(plan.root_conversation_id, conversation.id);
        assert_eq!(plan.source_agent_id, parent_agent.id);
        assert_eq!(plan.target_agent_id, builtin_worker.id);
        assert_eq!(plan.target_agent_name, "worker");
        assert_eq!(
            plan.target_api_config_ids,
            vec![api_endpoint_id("api-a", "api-a-model-default", &default_reasoning_effort())]
        );

        // 自定义子智能体与普通人格一样被拒，用户侧只能委托三种内置子智能体。
        for rejected_target in [&private_agent, &plain_agent] {
            let rejected = resolve_user_async_delegate_plan(
                &state,
                &SubmitUserAsyncDelegateInput {
                    conversation_id: conversation.id.clone(),
                    target_agent_id: Some(rejected_target.id.clone()),
                    preset_id: None,
                    why: None,
                    goal: Some("请调查这个问题".to_string()),
                    todo: None,
                    api_config_id: None,
                    background: None,
                    question: None,
                    focus: None,
                    selected_message_ids: Vec::new(),
                },
            )
            .expect_err("非三种内置子智能体必须被拒");
            assert!(
                rejected.contains("用户侧只能委托三种内置子智能体（worker / reviewer / explore）"),
                "拒绝文案必须说清口径: {rejected}"
            );
        }
    }

    /// 护航委托：正文是算出来的审查词，不是 `goal` 里那句泛化目标。
    #[test]
    fn wheelchair_delegate_should_put_review_prompt_into_prompt() {
        let state = test_chat_runtime_state();
        let review_prompt = wheelchair_review_prompt(
            "红豆",
            "助理",
            "人格摘要",
            "[用户]: 这段对话正文要进审查词",
            "zh-CN",
        );

        let delegate = delegate_store_create_delegate(
            &state.data_path,
            &wheelchair_delegate_input("conversation-1", "agent-a", review_prompt.clone()),
        )
        .expect("create wheelchair delegate");
        let stored = delegate_store_get_delegate(&state.data_path, &delegate.delegate_id)
            .expect("read delegate record");

        assert_eq!(stored.prompt, review_prompt.trim());
        assert!(stored.prompt.contains("这段对话正文要进审查词"));
        assert_ne!(stored.prompt, stored.goal, "正文不能退化成泛化目标");
    }

    /// 快捷委托：正文要带上用户选中的消息正文，不只是补充背景。
    #[test]
    fn user_async_delegate_should_put_selected_context_into_prompt() {
        let state = test_chat_runtime_state();
        let plan = UserAsyncDelegatePlan {
            root_conversation_id: "conversation-root".to_string(),
            source_agent_id: "agent-root".to_string(),
            target_agent_id: "agent-child".to_string(),
            target_agent_name: "子人格".to_string(),
            title: "审查委托：看看这段日志".to_string(),
            goal: "看一下这段日志为什么报警".to_string(),
            why: "用户补充背景：\n先确认影响范围\n\n选中的对话：\n[用户]: 这段是选中消息原文"
                .to_string(),
            todo: "给出结论".to_string(),
            target_api_config_ids: vec!["api-a".to_string()],
        };

        let delegate = delegate_store_create_delegate(
            &state.data_path,
            &user_async_delegate_input(&plan),
        )
        .expect("create user async delegate");
        let stored = delegate_store_get_delegate(&state.data_path, &delegate.delegate_id)
            .expect("read delegate record");

        assert!(
            stored.prompt.contains("这段是选中消息原文"),
            "正文要含选中消息内容：{}",
            stored.prompt
        );
        assert!(stored.prompt.contains("看一下这段日志为什么报警"));
        assert_ne!(stored.prompt, stored.goal, "正文不能退化成回填出来的 goal");
    }

    #[test]
    fn delegate_target_chat_api_config_ids_should_only_keep_current_department_models() {
        let app_config = AppConfig {
            api_configs: vec![ApiConfig {
                id: "provider-a::model-a".to_string(),
                name: "provider-a/model-a".to_string(),
                allow_concurrent_requests: false,
                api_key: "k".to_string(),
                failure_retry_count: 0,
                ..Default::default()
            }],
            api_providers: Vec::new(),
            ..AppConfig::default()
        };
        let mut agent = default_agent();
        agent.id = "agent-a".to_string();
        agent.name = "人格 A".to_string();
        agent.is_subagent = true;
        agent.api_config_ids = vec!["provider-a::model-a".to_string(), "provider-a".to_string()];
        agent.api_config_id = "provider-a::model-a".to_string();
        agent.model_failure_fallback_enabled = true;

        let resolved = delegate_target_chat_api_config_ids(&app_config, &agent);

        assert_eq!(resolved, vec!["provider-a::model-a".to_string()]);
    }

    #[test]
    fn delegate_target_chat_api_config_ids_should_keep_only_primary_when_fallback_disabled() {
        let expert_id = "provider-a::expert";
        let quick_id = "provider-a::quick";
        let app_config = AppConfig {
            api_configs: vec![
                ApiConfig {
                    id: expert_id.to_string(),
                    name: "provider-a/expert".to_string(),
                    allow_concurrent_requests: false,
                    api_key: "k".to_string(),
                    model: "expert".to_string(),
                    failure_retry_count: 0,
                    ..Default::default()
                },
                ApiConfig {
                    id: quick_id.to_string(),
                    name: "provider-a/quick".to_string(),
                    allow_concurrent_requests: false,
                    api_key: "k".to_string(),
                    model: "quick".to_string(),
                    failure_retry_count: 0,
                    ..Default::default()
                },
            ],
            api_providers: Vec::new(),
            expert_api_config_id: expert_id.to_string(),
            tool_review_api_config_id: Some(quick_id.to_string()),
            ..AppConfig::default()
        };
        let mut agent = default_agent();
        agent.id = "agent-a".to_string();
        agent.name = "人格 A".to_string();
        agent.is_subagent = true;
        agent.api_config_ids = vec![
            MODEL_ROLE_EXPERT_API_CONFIG_ID.to_string(),
            MODEL_ROLE_QUICK_API_CONFIG_ID.to_string(),
        ];
        agent.api_config_id = MODEL_ROLE_EXPERT_API_CONFIG_ID.to_string();
        agent.model_failure_fallback_enabled = false;

        let resolved = delegate_target_chat_api_config_ids(&app_config, &agent);

        assert_eq!(resolved, vec![expert_id.to_string()]);
    }

    fn tool_rule_text(tool_id: &str, options: ToolRuleOptions) -> String {
        build_builtin_tool_rule_block(tool_id, options).join("\n")
    }

    #[test]
    fn exec_tool_rule_should_hint_rg_as_its_own_line_when_rg_installed() {
        let lines = build_builtin_tool_rule_block("exec", ToolRuleOptions { rg_installed: true });

        // rg 提示单独成条，不并进别的句子。
        assert!(lines
            .iter()
            .any(|line| line == "当前环境装了 rg，搜字符串时优先用 rg。"));
        let joined = lines.join("\n");
        // 只留一句提示，不再追加 rg 参数说明。
        assert!(!joined.contains("rg --files"));
        assert!(!joined.contains("-rn"));
    }

    #[test]
    fn exec_tool_rule_should_omit_rg_hint_when_rg_unavailable() {
        let joined = tool_rule_text("exec", ToolRuleOptions { rg_installed: false });

        assert!(!joined.contains("rg"));
    }

    #[test]
    fn exec_tool_rule_should_tell_model_to_wait_for_background_notification() {
        let joined = tool_rule_text("exec", ToolRuleOptions { rg_installed: false });

        // 后台任务靠 job id 与推送通知收口，轮询和 sleep 都不该出现。
        assert!(joined.contains("mode: background"));
        assert!(joined.contains("job id"));
        assert!(joined.contains("不要轮询"));
        assert!(joined.contains("sleep"));
    }

    #[test]
    fn browser_tool_rule_should_cover_selection_and_uid_lifetime() {
        let joined = tool_rule_text("browser", ToolRuleOptions::default());

        assert!(
            joined.contains("fetch"),
            "选型要写清 fetch 与 browser_* 的分界：{joined}"
        );
        assert!(joined.contains("uid"), "要写 uid 的生命周期：{joined}");
        assert!(joined.contains("串行"), "要写串行不变量：{joined}");
        assert!(
            joined.contains("截图"),
            "要写截图的用户可见面：{joined}"
        );
    }

    #[test]
    fn empty_tool_rule_file_should_produce_no_line() {
        // 内容文件留空，就代表这个工具不注入任何陈列。
        for tool_id in ["get_session", "inform_session"] {
            assert!(
                build_builtin_tool_rule_block(tool_id, ToolRuleOptions::default()).is_empty(),
                "{tool_id} 不该产出陈列"
            );
        }
        // 对照组：file-edit.md 已有内容，且 write / update / delete / move 四个工具
        // 共用这一份规则文件，必须都产出陈列——否则上面那条「空文件」断言可能只是
        // 因为装载路径断了，而不是文件真的空。
        for tool_id in ["file_edit", "write", "update", "delete", "move"] {
            assert!(
                !build_builtin_tool_rule_block(tool_id, ToolRuleOptions::default()).is_empty(),
                "{tool_id} 共用已有内容的 file-edit.md，不该是空陈列"
            );
        }
    }

    #[test]
    fn tools_container_should_group_rules_under_tool_headings() {
        let mut entries = build_builtin_tool_rule_block("exec", ToolRuleOptions { rg_installed: true })
            .into_iter()
            .map(|line| ("exec".to_string(), line))
            .collect::<Vec<_>>();
        entries.extend(
            build_builtin_tool_rule_block("update_todo", ToolRuleOptions::default())
                .into_iter()
                .map(|line| ("update_todo".to_string(), line)),
        );
        let container = build_tools_container_block(&entries).expect("tools container");

        assert!(container.starts_with("<tools>\n"));
        assert!(container.ends_with("\n</tools>"));
        assert!(container.contains("## exec\n"));
        assert!(container.contains("\n\n## update_todo\n"));

        // 整个容器里不存在第二层 XML 标签。
        for tag in ["<exec>", "<todo>", "<when>", "<instead>", "<pitfall>", "<principle>", "<must>"] {
            assert!(!container.contains(tag), "容器里不该出现 {tag}：{container}");
        }
    }

    #[test]
    fn tool_rule_lines_should_split_each_non_empty_line_into_one_rule() {
        // 内容文件里一行就是一条陈列，空行不产出陈列。
        let lines = tool_rule_lines(" 第一句\n\n  第二句  ");
        assert_eq!(lines, vec!["第一句".to_string(), "第二句".to_string()]);
    }

    #[test]
    fn delegate_target_chat_api_config_ids_should_not_fallback_when_department_binding_invalid() {
        let app_config = AppConfig {
            api_configs: vec![ApiConfig {
                id: "provider-a::model-a".to_string(),
                name: "provider-a/model-a".to_string(),
                allow_concurrent_requests: false,
                api_key: "k".to_string(),
                failure_retry_count: 0,
                ..Default::default()
            }],
            api_providers: Vec::new(),
            ..AppConfig::default()
        };
        let mut agent = default_agent();
        agent.id = "agent-a".to_string();
        agent.name = "人格 A".to_string();
        agent.is_subagent = true;
        agent.api_config_ids = vec!["provider-a".to_string()];
        agent.api_config_id = "provider-a".to_string();
        agent.model_failure_fallback_enabled = false;

        let resolved = delegate_target_chat_api_config_ids(&app_config, &agent);

        assert!(resolved.is_empty());
    }

    #[test]
    fn agent_delegate_model_should_only_read_subagent_api_config_ids() {
        let mut normal = default_agent();
        normal.api_config_ids = vec!["provider-a::delegate".to_string()];
        normal.api_config_id = "provider-a::legacy".to_string();
        assert!(agent_delegate_api_config_ids(&normal).is_empty());
        assert!(agent_follows_session_delegate_model(&normal));

        let mut subagent = default_agent();
        subagent.is_subagent = true;
        subagent.api_config_id = "provider-a::legacy".to_string();
        assert!(agent_delegate_api_config_ids(&subagent).is_empty());
        assert_eq!(
            agent_api_config_ids(&subagent),
            vec![MODEL_ROLE_EXPERT_API_CONFIG_ID.to_string()]
        );

        subagent.api_config_ids = vec!["provider-a::delegate".to_string()];
        assert_eq!(
            agent_delegate_api_config_ids(&subagent),
            vec!["provider-a::delegate".to_string()]
        );
    }

    #[test]
    fn deep_recall_model_should_use_source_conversation_not_agent_delegate_model() {
        let state = test_chat_runtime_state();
        let config = test_model_config(
            vec![
                test_model_api_config("provider-a::source"),
                test_model_api_config("provider-a::delegate"),
            ],
            "",
        );
        state_write_config_cached(&state, &config).expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-deep-recall-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::source",
        );

        let ids = resolve_deep_recall_source_api_config_ids(
            &state,
            &config,
            Some(&conversation.id),
        )
        .expect("initiator conversation model");
        assert_eq!(ids, vec!["provider-a::source".to_string()]);
    }

    #[test]
    fn conversation_meta_is_unarchived_meta_view_should_follow_archived_at() {
        let state = test_chat_runtime_state();
        let now = now_utc_rfc3339();
        let mut data = AppData::default();
        let mut conversation = Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-summary-only".to_string(),
            title: "摘要会话".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now.clone(),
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
        let conversation_id = conversation.id.clone();
        data.conversations.push(conversation.clone());
        state_write_app_data_cached(&state, &data).expect("write app data");
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("get conversation meta");

        assert!(conversation_service_v2().conversation_meta_is_unarchived_meta_view(&meta));

        conversation.archived_at = Some(now_utc_rfc3339());
        let archived_meta = ConversationMetaView {
            archived_at: conversation.archived_at.clone(),
            ..meta
        };
        assert!(!conversation_service_v2().conversation_meta_is_unarchived_meta_view(&archived_meta));
    }

    #[test]
    fn update_conversation_todos_and_emit_should_persist_conversation_todos() {
        let state = test_chat_runtime_state();
        write_config(&state.config_path, &AppConfig::default()).expect("write config");
        let now = now_utc_rfc3339();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-main".to_string(),
            title: "主会话".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now.clone(),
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
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        update_conversation_todos_and_emit(
            &state,
            "conversation-main",
            vec![
                ConversationTodoItem {
                    content: "第一步".to_string(),
                    status: "completed".to_string(),
                },
                ConversationTodoItem {
                    content: "第二步".to_string(),
                    status: "in_progress".to_string(),
                },
            ],
        )
        .expect("update conversation todos");

        let runtime_todos = get_conversation_runtime_todos(&state, "conversation-main")
            .expect("read runtime todos");
        assert_eq!(runtime_todos.len(), 2);
        assert_eq!(runtime_todos[0].content, "第一步");
        assert_eq!(runtime_todos[0].status, "completed");
        assert_eq!(runtime_todos[1].content, "第二步");
        assert_eq!(runtime_todos[1].status, "in_progress");
        assert_eq!(
            conversation_current_todo_text_from_items(&runtime_todos).as_deref(),
            Some("第二步")
        );
        // 确认不再落盘写入持久化会话元数据
        let conversation = state_read_conversation_cached(&state, "conversation-main")
            .expect("read conversation");
        assert!(conversation.current_todos.is_empty());
    }

    #[test]
    fn update_conversation_todos_and_emit_should_clear_todos_when_all_completed() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-main".to_string(),
            title: "主会话".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now,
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
            current_todos: vec![ConversationTodoItem {
                content: "旧步骤".to_string(),
                status: "in_progress".to_string(),
            }],
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        set_conversation_runtime_todos(
            &state,
            "conversation-main",
            vec![ConversationTodoItem {
                content: "旧步骤".to_string(),
                status: "in_progress".to_string(),
            }],
        )
        .expect("seed runtime todos");

        update_conversation_todos_and_emit(
            &state,
            "conversation-main",
            vec![
                ConversationTodoItem {
                    content: "第一步".to_string(),
                    status: "completed".to_string(),
                },
                ConversationTodoItem {
                    content: "第二步".to_string(),
                    status: "completed".to_string(),
                },
            ],
        )
        .expect("update completed conversation todos");

        let runtime_todos = get_conversation_runtime_todos(&state, "conversation-main")
            .expect("read runtime todos");
        assert!(runtime_todos.is_empty());
        assert_eq!(conversation_current_todo_text_from_items(&runtime_todos), None);
    }

    #[test]
    fn handle_conversation_stopped_should_clear_residual_runtime_todos_when_idle() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-main".to_string(),
            title: "主会话".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now,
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
            active_goal: None,
            team: TeamState::default(),
            last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        set_conversation_runtime_todos(
            &state,
            "conversation-main",
            vec![
                ConversationTodoItem {
                    content: "步骤一".to_string(),
                    status: "completed".to_string(),
                },
                ConversationTodoItem {
                    content: "步骤二".to_string(),
                    status: "in_progress".to_string(),
                },
            ],
        )
        .expect("seed runtime todos");

        handle_conversation_stopped(
            &state,
            "conversation-main",
            true,
            true,
            Some(DEFAULT_AGENT_ID.to_string()),
        );

        let runtime_todos = get_conversation_runtime_todos(&state, "conversation-main")
            .expect("read runtime todos after stopped");
        assert!(runtime_todos.is_empty());
        assert_eq!(conversation_current_todo_text_from_items(&runtime_todos), None);
    }

    #[test]
    fn runtime_context_request_id_or_new_should_prefer_runtime_context() {
        let runtime_context = RuntimeContext {
            request_id: Some("request-from-context".to_string()),
            ..RuntimeContext::default()
        };

        let request_id = runtime_context_request_id_or_new(
            Some(&runtime_context),
            Some("trace-from-input"),
            "chat",
        );

        assert_eq!(request_id, "request-from-context");
    }

    #[test]
    fn runtime_context_new_should_seed_event_source_and_dispatch_reason() {
        let runtime_context = runtime_context_new("task_trigger", "task_due");

        assert_eq!(runtime_context.event_source.as_deref(), Some("task_trigger"));
        assert_eq!(runtime_context.dispatch_reason.as_deref(), Some("task_due"));
    }

    #[test]
    fn resolve_unarchived_conversation_index_with_fallback_should_use_requested_conversation_when_available() {
        let state = test_chat_runtime_state();
        let mut data = test_user_switched_to_sub_conversation_data();
        let idx = resolve_unarchived_conversation_index_with_fallback(
            &mut data,
            &state,
            &AppConfig::default(),
            DEFAULT_AGENT_ID,
            Some("conversation-main"),
        )
        .expect("resolve requested conversation");

        assert_eq!(data.conversations[idx].id, "conversation-main");
    }

    #[test]
    fn resolve_unarchived_conversation_index_with_fallback_should_error_when_requested_missing() {
        let state = test_chat_runtime_state();
        let mut data = test_user_switched_to_sub_conversation_data();
        let err = resolve_unarchived_conversation_index_with_fallback(
            &mut data,
            &state,
            &AppConfig::default(),
            DEFAULT_AGENT_ID,
            Some("conversation-missing"),
        )
        .expect_err("missing requested conversation should fail");

        assert!(err.contains("Requested conversation not found"));
    }

    #[test]
    fn set_active_conversation_should_error_when_requested_missing() {
        let state = test_chat_runtime_state();
        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        let data = test_user_switched_to_sub_conversation_data();
        state_write_app_data_cached(&state, &data).expect("write app data");

        let err = conversation_service_v2()
            .set_active_conversation(
                &state,
                &SetActiveUnarchivedConversationInput {
                    conversation_id: Some("conversation-missing".to_string()),
                    agent_id: None,
                },
            )
            .expect_err("missing requested conversation should fail");

        assert!(err.contains("Requested conversation not found"));
    }

    #[test]
    fn delete_main_conversation_should_promote_existing_sub_conversation() {
        let state = test_chat_runtime_state();
        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        let selected_api = resolve_selected_api_config(&config, None)
            .expect("selected api")
            .clone();

        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut source = test_chat_conversation("conversation-main", "active", &now);
        source.status = "archived".to_string();
        source.archived_at = Some(now.clone());
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");
        let mut data = AppData::default();
        data.conversations = vec![
            source.clone(),
            test_chat_conversation("conversation-sub", "inactive", &later),
        ];
        state_write_app_data_cached(&state, &data).expect("write app data");

        let next_id = delete_main_conversation_and_activate_latest(&state, &selected_api, &source)
            .expect("delete main conversation");
        let system_notification = state_read_conversation_cached(
            &state,
            SYSTEM_NOTIFICATION_CONVERSATION_ID,
        )
        .expect("read system notification conversation");
        let promoted = state_read_conversation_cached(&state, &next_id)
            .expect("read promoted conversation");

        assert_eq!(next_id, "conversation-sub");
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID)
        );
        assert!(conversation_is_system_notification(&system_notification));
        assert_eq!(promoted.status, "inactive");
    }

    #[test]
    fn delete_last_main_conversation_should_create_replacement_main_conversation() {
        let state = test_chat_runtime_state();
        let config = AppConfig::default();
        write_config(&state.config_path, &config).expect("write config");
        let selected_api = resolve_selected_api_config(&config, None)
            .expect("selected api")
            .clone();

        let now = now_iso();
        let mut source = test_chat_conversation("conversation-main", "active", &now);
        source.status = "archived".to_string();
        source.archived_at = Some(now.clone());
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");
        let mut data = AppData::default();
        data.conversations = vec![source.clone()];
        state_write_app_data_cached(&state, &data).expect("write app data");

        let next_id = delete_main_conversation_and_activate_latest(&state, &selected_api, &source)
            .expect("delete last main conversation");
        let system_notification = state_read_conversation_cached(
            &state,
            SYSTEM_NOTIFICATION_CONVERSATION_ID,
        )
        .expect("read system notification conversation");
        let replacement = state_read_conversation_cached(&state, &next_id)
            .expect("read replacement conversation");

        assert_ne!(next_id, "conversation-main");
        assert_ne!(next_id, SYSTEM_NOTIFICATION_CONVERSATION_ID);
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID)
        );
        assert!(conversation_is_system_notification(&system_notification));
        assert_eq!(replacement.status, "active");
    }

    #[test]
    fn archiving_main_conversation_should_promote_existing_sub_conversation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let later = (now_utc() + time::Duration::minutes(1))
            .format(&Rfc3339)
            .expect("format later");
        let mut data = AppData::default();
        data.conversations = vec![
            test_chat_conversation("conversation-main", "active", &now),
            test_chat_conversation("conversation-sub", "inactive", &later),
        ];
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");

        archive_conversation_now(&mut data, "conversation-main", "test")
            .expect("archive current main");
        let idx = ensure_main_conversation_index(&mut data, &state, "", DEFAULT_AGENT_ID).expect("ensure main conversation index");

        assert_eq!(data.conversations[idx].id, SYSTEM_NOTIFICATION_CONVERSATION_ID);
        assert_eq!(
            data.conversations[idx].conversation_kind,
            CONVERSATION_KIND_SYSTEM_NOTIFICATION
        );
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID)
        );
    }

    #[test]
    fn archiving_last_main_conversation_should_create_replacement_main_conversation() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations = vec![test_chat_conversation("conversation-main", "active", &now)];
        state_service_set_main_conversation_id(&state, Some("conversation-main"))
            .expect("write main conversation id");

        archive_conversation_now(&mut data, "conversation-main", "test")
            .expect("archive last main");
        let idx = ensure_main_conversation_index(&mut data, &state, "api-default", DEFAULT_AGENT_ID).expect("ensure main conversation index");

        assert_eq!(data.conversations[idx].id, SYSTEM_NOTIFICATION_CONVERSATION_ID);
        assert_eq!(
            state_service_get_main_conversation_id(&state)
                .expect("read main conversation id")
                .as_deref(),
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID)
        );
        assert_eq!(data.conversations[idx].status, "active");
    }

    #[test]
    #[ignore = "压测探针：本地按需运行 cargo test prepared_prompt_to_messages_json_large_context_probe -- --ignored --nocapture"]
    fn prepared_prompt_to_messages_json_large_context_probe() {
        let large_text = "上下文片段。".repeat(220_000);
        let prepared = PreparedPrompt {
            preamble: "系统提示词".to_string(),
            history_messages: vec![PreparedHistoryMessage {
                role: "user".to_string(),
                text: large_text.clone(),
                extra_text_blocks: Vec::new(),
                user_time_text: None,
                images: Vec::new(),
                audios: Vec::new(),
                tool_calls: None,
                tool_call_id: None,
                reasoning_content: None,
            }],
            latest_user_text: large_text,
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        let started = std::time::Instant::now();
        let messages = prepared_prompt_to_messages_json(&prepared);
        let json_bytes = serde_json::to_vec(&messages).expect("serialize large prepared messages");
        let elapsed_ms = started.elapsed().as_millis();

        runtime_log_info(format!(
            "[压测] prepared_prompt_to_messages_json 大上下文结果 messages={} bytes={} elapsed={}ms",
            messages.len(),
            json_bytes.len(),
            elapsed_ms
        ));

        assert!(json_bytes.len() > 1_500_000);
    }

    #[test]
    #[ignore = "压测探针：本地按需运行 cargo test llm_round_log_large_response_probe -- --ignored --nocapture"]
    fn llm_round_log_large_response_probe() {
        // 已切换至调度事件：通过真实调度事件路径写入大响应并校验序列化后体积
        let state = test_chat_runtime_state();
        let large_response = "响应片段。".repeat(220_000);
        let conversation_id = Uuid::new_v4().to_string();
        let run_id = Uuid::new_v4().to_string();
        let runtime_context = RuntimeContext::default();
        let started_at = now_iso();
        let dispatch_detail = serde_json::json!({
            "traceId": run_id,
            "provider": "probe",
            "model": "probe-model",
            "baseUrl": "https://example.test",
            "headers": [],
            "tools": []
        });
        schedule_event_run_start(&state, &runtime_context, &conversation_id, &run_id, &started_at, 0, dispatch_detail)
            .expect("schedule run start");
        let large_detail = serde_json::json!({
            "textPreview": large_response,
            "assistantTextLength": large_response.chars().count(),
            "usage": { "promptTokens": 1, "completionTokens": 1 }
        });
        schedule_event_push_inner(&state, &conversation_id, &run_id, "model_round_end", 1, Some(true), large_detail)
            .expect("push large scheduling event");
        let store = state.schedule_events.lock().expect("lock schedule events");
        let run = store
            .runs_by_conversation
            .get(&conversation_id)
            .and_then(|deque| deque.iter().find(|item| item.run_id == run_id))
            .expect("probe run should exist");
        let serialized = serde_json::to_vec(run).expect("serialize probe run");
        // 也可通过整库估算校验
        let estimated = schedule_event_estimated_json_bytes(&store);
        runtime_log_info(format!(
            "[压测] llm_round_log_large_response 调度事件序列化结果 run_bytes={}，store_estimated_bytes={} events={}",
            serialized.len(),
            estimated,
            run.events.len()
        ));
        assert!(serialized.len() > 1_500_000, "serialized scheduling event should exceed threshold, got {}", serialized.len());
        assert!(estimated > 1_500_000, "estimated store bytes should exceed threshold, got {}", estimated);
    }

    #[test]
    fn model_reply_log_value_should_keep_activity_reasoning_text() {
        let reply = ModelReply {
            assistant_text: "最终答复".to_string(),
            final_response_text: "最终答复".to_string(),
            activity_reasoning_text: "完整思维链".to_string(),
            assistant_provider_meta: None,
            tool_history_events: Vec::new(),
            suppress_assistant_message: false,
            usage: None,
            trusted_input_tokens: None,
        };

        let value = model_reply_to_log_value(&reply);

        assert_eq!(value["assistantText"].as_str(), Some("最终答复"));
        assert_eq!(
            value["activityReasoningText"].as_str(),
            Some("完整思维链")
        );
    }

    #[test]
    #[ignore = "性能探针：本地按需运行 cargo test build_prepared_prompt_for_mode_perf_probe -- --ignored --nocapture"]
    fn build_prepared_prompt_for_mode_perf_probe() {
        let state = test_chat_runtime_state();
        let agent = default_agent();
        let user = default_user_persona();
        let drafts = (0..12)
            .map(|idx| MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: format!("用户偏好样本{}", idx),
                reasoning: format!("这是第{}条用于提示词性能探针的记忆。", idx),
                tags: vec!["性能".to_string(), format!("tag{}", idx)],
                owner_agent_id: None,
            })
            .collect::<Vec<_>>();
        let (saved, _) =
            memory_store_upsert_drafts(&state.data_path, &drafts).expect("seed perf probe memories");
        let memory_ids = saved
            .iter()
            .filter_map(|item| item.id.clone())
            .collect::<Vec<_>>();

        let base_time = now_utc();
        let mut messages = Vec::<ChatMessage>::new();
        for idx in 0..80 {
            let created_at = (base_time + time::Duration::seconds(idx as i64))
                .format(&Rfc3339)
                .expect("format probe message time");
            let is_user = idx % 2 == 0;
            let role = if is_user { "user" } else { "assistant" };
            let speaker_agent_id = if is_user {
                Some(USER_PERSONA_ID.to_string())
            } else {
                Some(agent.id.clone())
            };
            let mut provider_meta = None;
            let mut extra_text_blocks = Vec::<String>::new();
            if is_user && idx >= 60 {
                let picked = memory_ids
                    .iter()
                    .skip((idx / 2) % 4)
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>();
                provider_meta = Some(serde_json::json!({
                    "retrieved_memory_ids": picked
                }));
                extra_text_blocks.push(format!("补充上下文块{}", idx));
            }
            messages.push(ChatMessage {
                id: Uuid::new_v4().to_string(),
                role: role.to_string(),
                created_at,
                speaker_agent_id,
                parts: vec![MessagePart::Text {
                    text: format!("这是第{}条{}消息，用于测量提示词主结构构建速度。", idx, role),
                    reasoning_content: None,
                }],
                extra_text_blocks,
                provider_meta,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            });
        }

        let last_user_at = messages
            .iter()
            .rev()
            .find(|message| message.role == "user")
            .map(|message| message.created_at.clone());
        let conversation = test_active_conversation_with_messages(messages, last_user_at);
        let overrides = ChatPromptOverrides {
            latest_user_intent: Some(LatestUserPayloadIntent::Explicit {
                text: String::new(),
                meta_text: String::new(),
                extra_blocks: vec![
                    "这是一个额外的任务板块。".to_string(),
                    "这是一个额外的前台工具提示块。".to_string(),
                ],
            }),
            ..Default::default()
        };

        let runs = 20u32;
        let started = std::time::Instant::now();
        let mut latest_extra_len = 0usize;
        let mut history_len = 0usize;
        for _ in 0..runs {
            let prepared = build_prepared_prompt_for_mode(
                PromptBuildMode::Chat,
                &conversation,
                &agent,
                &[agent.clone(), user.clone()],
                "用户",
                "我是性能探针里的用户。",
                "zh-CN",
                Some(&state.data_path),
                None,
                None,
                Some(overrides.clone()),
                Some(&state),
                Some(&ApiConfig::default()),
                None,
            )
            .expect("build perf probe prepared prompt");
            latest_extra_len = prepared.latest_user_extra_text.len();
            history_len = prepared.history_messages.len();
            assert!(!prepared.preamble.trim().is_empty());
        }
        let total_ms = started.elapsed().as_millis() as u64;
        let avg_ms = total_ms / u64::from(runs);
        runtime_log_info(format!(
            "[提示词性能探针] build_prepared_prompt_for_mode 平均耗时={}ms total={}ms runs={} history_len={}, latest_extra_len={}",
            avg_ms,
            total_ms,
            runs,
            history_len,
            latest_extra_len
        ));
    }

    #[test]
    fn normalize_image_for_chat_upload_should_resize_large_png_and_encode_webp() {
        let source = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            4000,
            2000,
            image::Rgb([12, 34, 56]),
        ));
        let mut cursor = std::io::Cursor::new(Vec::<u8>::new());
        source
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode png");

        let normalized =
            normalize_image_for_chat_upload(&cursor.into_inner()).expect("normalize image");

        assert_eq!(
            image::guess_format(&normalized.bytes).expect("guess format"),
            image::ImageFormat::WebP
        );

        let decoded = image::load_from_memory(&normalized.bytes).expect("decode webp");
        assert_eq!(decoded.width(), normalized.output_width);
        assert_eq!(decoded.height(), normalized.output_height);
        assert!(
            u64::from(decoded.width()) * u64::from(decoded.height())
                <= IMAGE_NORMALIZE_FOR_LLM_REQUEST_DEFAULT_PIXEL_BUDGET
        );
    }

    #[test]
    fn build_user_parts_should_prefer_saved_path_and_ignore_duplicate_bad_base64() {
        let state = test_chat_runtime_state();
        let payload = ChatInputPayload {
            text: None,
            display_text: None,
            parts: None,
            images: Some(vec![BinaryPart {
                mime: "image/png".to_string(),
                bytes_base64: "%%%bad-base64%%%".to_string(),
                saved_path: Some("downloads/bad-image.png".to_string()),
            }]),
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: None,
        };

        let api = ApiConfig {
            enable_image: true,
            ..ApiConfig::default()
        };
        let parts = build_user_parts(&state, &payload, &api).expect("build parts");

        assert_eq!(parts.len(), 1);
        match &parts[0] {
            MessagePart::Attachment { path, mime, name } => {
                assert!(std::path::Path::new(path).is_absolute());
                assert!(path.replace('\\', "/").ends_with("downloads/bad-image.png"));
                assert_eq!(mime, "image/png");
                assert_eq!(name, "bad-image.png");
            }
            other => panic!("expected canonical attachment, got {other:?}"),
        }
    }

    #[test]
    fn build_user_parts_should_keep_visible_notice_when_one_attachment_fails() {
        let state = test_chat_runtime_state();
        let payload = ChatInputPayload {
            text: None,
            display_text: None,
            parts: Some(vec![
                ChatIngressPart::Text {
                    text: "正常文字".to_string(),
                },
                ChatIngressPart::Attachment {
                    path: None,
                    bytes_base64: Some("%%%bad-base64%%%".to_string()),
                    mime: "image/png".to_string(),
                    name: "broken.png".to_string(),
                },
            ]),
            images: None,
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: None,
        };
        let api = ApiConfig {
            enable_image: true,
            ..ApiConfig::default()
        };

        let parts = build_user_parts(&state, &payload, &api).expect("build parts");

        assert_eq!(parts.len(), 2);
        assert!(matches!(&parts[0], MessagePart::Text { text, .. } if text == "正常文字"));
        assert!(matches!(&parts[1], MessagePart::Text { text, .. }
            if text.contains("broken.png") && text.contains("已跳过该附件并继续")));
    }

    // 这条测的代码已经不存在：remote_im_wake_compaction_should_skip_for_low_frequency 随远程唤醒压缩一起下线。

    fn collect_rs_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(root) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(collect_rs_files(&path));
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
        out
    }

    #[test]
    fn assistant_message_mutations_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("assistant_message_mutations.rs");
        let content = std::fs::read_to_string(&file).expect("read assistant message mutations");

        assert!(
            !content.contains("conversation_mutation_gate("),
            "assistant message 写入链必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            content.contains("with_conversation_mutation"),
            "assistant message 写入链应保留统一会话 mutation 入口"
        );
    }

    #[test]
    fn metadata_short_mutations_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("metadata_mutations.rs");
        let content = std::fs::read_to_string(&file).expect("read metadata mutations");
        let rename_start = content
            .find("fn rename_conversation")
            .expect("rename_conversation exists");
        let rename_end = content
            .find("fn update_latest_summary_title")
            .expect("update_latest_summary_title exists");
        let usage_start = content
            .find("fn add_conversation_cumulative_usage_delta")
            .expect("add_conversation_cumulative_usage_delta exists");
        let usage_section = &content[usage_start..];

        assert!(
            !content[rename_start..rename_end].contains("conversation_mutation_gate("),
            "rename_conversation 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            usage_section.contains("with_conversation_mutation"),
            "add_conversation_cumulative_usage_delta 应保留统一会话 mutation 入口"
        );
        assert!(
            !usage_section.contains("conversation_mutation_gate("),
            "add_conversation_cumulative_usage_delta 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn scheduler_history_flush_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("scheduler_history_flush.rs");
        let content = std::fs::read_to_string(&file).expect("read scheduler history flush");

        assert!(
            !content.contains("conversation_mutation_gate("),
            "commit_scheduler_history_flush 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            content.contains("with_conversation_mutation"),
            "commit_scheduler_history_flush 应保留统一会话 mutation 入口"
        );
    }

    #[test]
    fn rewind_conversation_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("history_mutations.rs");
        let content = std::fs::read_to_string(&file).expect("read history mutations");
        let rewind_start = content
            .find("fn rewind_conversation")
            .expect("rewind_conversation exists");
        let rewind_end = content
            .find("fn is_first_context_compaction_message_in_store")
            .expect("rewind helper exists");

        assert!(
            content[rewind_start..rewind_end].contains("with_conversation_mutation"),
            "rewind_conversation 应保留统一会话 mutation 入口"
        );
        assert!(
            !content[rewind_start..rewind_end].contains("conversation_mutation_gate("),
            "rewind_conversation 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn active_plan_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("message_store")
            .join("active_plan.rs");
        let content = std::fs::read_to_string(&file).expect("read active plan");

        assert!(
            !content.contains("conversation_mutation_gate("),
            "active_plan 写入链必须走 with_conversation_mutation_for_data_path，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            content.contains("with_conversation_mutation_for_data_path"),
            "active_plan 写入链应保留统一会话 mutation 入口"
        );
    }

    #[test]
    fn remote_im_management_writes_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("remote_im_sessions.rs");
        let content = std::fs::read_to_string(&file).expect("read remote im sessions");
        let prune_start = content
            .find("fn prune_expired_remote_im_fast_request_turns")
            .expect("prune_expired_remote_im_fast_request_turns exists");
        let prune_end = content
            .find("fn get_active_goal")
            .expect("get_active_goal exists");
        let goal_start = content
            .find("fn update_goal_conversation")
            .expect("update_goal_conversation exists");
        let goal_end = content
            .find("fn remote_im_runtime_state_should_cache_blocks")
            .expect("remote_im_runtime_state_should_cache_blocks exists");
        let prune_section = &content[prune_start..prune_end];
        let goal_section = &content[goal_start..goal_end];

        assert!(
            prune_section.contains("with_conversation_mutation"),
            "prune_expired_remote_im_fast_request_turns 应保留统一会话 mutation 入口"
        );
        assert!(
            !prune_section.contains("conversation_mutation_gate("),
            "prune_expired_remote_im_fast_request_turns 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            goal_section.contains("with_conversation_mutation"),
            "update_goal_conversation 应保留统一会话 mutation 入口"
        );
        assert!(
            goal_section.contains("lock_conversation_with_metrics"),
            "update_goal_conversation 的 delegate 兜底分支应继续保留带指标的会话锁"
        );
        assert!(
            !goal_section.contains("conversation_mutation_gate("),
            "update_goal_conversation 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn remote_im_short_writes_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("remote_im_sessions.rs");
        let content = std::fs::read_to_string(&file).expect("read remote im sessions");
        let update_start = content
            .find("fn update_unarchived_conversation_by_id")
            .expect("update_unarchived_conversation_by_id exists");
        let update_end = content
            .find("fn append_fast_request_turn_if_unarchived_exists")
            .expect("append_fast_request_turn_if_unarchived_exists exists");
        let fast_turn_start = update_end;
        let fast_turn_end = content
            .find("fn get_conversation_fast_request_turns")
            .expect("get_conversation_fast_request_turns exists");
        let update_section = &content[update_start..update_end];
        let fast_turn_section = &content[fast_turn_start..fast_turn_end];

        for (name, section) in [
            ("update_unarchived_conversation_by_id", update_section),
            ("append_fast_request_turn_if_unarchived_exists", fast_turn_section),
        ] {
            assert!(
                section.contains("with_conversation_mutation"),
                "{name} 应保留统一会话 mutation 入口"
            );
            assert!(
                !section.contains("conversation_mutation_gate("),
                "{name} 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
            );
        }
    }

    #[test]
    fn mark_conversation_read_entries_should_be_async_spawn_blocking() {
        // Tauri command：unarchived_conversations.rs 中 mark_conversation_read 必须是 async fn + spawn_blocking
        let command_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("config_and_persona")
            .join("unarchived_conversations.rs");
        let command_content = std::fs::read_to_string(&command_file).expect("read unarchived conversations");
        let command_start = command_content
            .find("async fn mark_conversation_read")
            .expect("mark_conversation_read command should be async fn");
        let command_end = command_content[command_start..]
            .find("\n}\n\n#[tauri::command]")
            .map(|offset| command_start + offset + 3)
            .or_else(|| {
                command_content[command_start..]
                    .find("\n}\n\nasync fn ")
                    .map(|offset| command_start + offset + 3)
            })
            .unwrap_or((command_start + 600).min(command_content.len()));
        let mut end = command_end.min(command_content.len());
        while end > command_start && !command_content.is_char_boundary(end) {
            end -= 1;
        }
        let command_section = &command_content[command_start..end];
        assert!(
            command_section.contains("spawn_blocking"),
            "mark_conversation_read Tauri command 必须使用 spawn_blocking 移出主线程"
        );

        // IDE JSON-RPC：jsonrpc_dispatch.rs 两个分支都必须 .await
        let dispatch_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("ide_context")
            .join("jsonrpc_dispatch.rs");
        let dispatch_content = std::fs::read_to_string(&dispatch_file).expect("read jsonrpc dispatch");
        assert!(
            dispatch_content.contains("conversation.markRead\" => ide_chat_mark_conversation_read(state, request.params).await"),
            "IDE conversation.markRead 分支必须 .await"
        );
        assert!(
            dispatch_content.contains("\"mark_conversation_read\" => ide_chat_mark_conversation_read_command(state, request.params).await"),
            "IDE mark_conversation_read 分支必须 .await"
        );

        // IDE handler 本体：chat_methods.rs 中 ide_chat_mark_conversation_read 必须是 async fn + spawn_blocking，
        // 防止回退为同步服务调用
        let methods_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("ide_context")
            .join("chat_methods.rs");
        let methods_content = std::fs::read_to_string(&methods_file).expect("read IDE chat methods");
        let mark_read_start = methods_content
            .find("async fn ide_chat_mark_conversation_read(")
            .expect("IDE mark conversation read should be async fn");
        // 截取到下一个函数定义边界，避免硬截断落在多字节字符中间
        let next_fn_offset = methods_content[mark_read_start..]
            .find("\n}\n\nasync fn ")
            .map(|offset| mark_read_start + offset + 3)
            .unwrap_or(methods_content.len());
        let mark_read_section = &methods_content[mark_read_start..next_fn_offset];
        assert!(
            mark_read_section.contains("spawn_blocking"),
            "IDE mark conversation read 必须使用 spawn_blocking 移出主线程"
        );
    }

    #[test]
    fn switch_active_conversation_snapshot_should_be_async_spawn_blocking() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("config_and_persona")
            .join("unarchived_conversations.rs");
        let content = std::fs::read_to_string(&file).expect("read unarchived conversations");
        let start = content
            .find("async fn switch_active_conversation_snapshot(")
            .expect("switch_active_conversation_snapshot should be async fn");
        let next_fn_offset = content[start..]
            .find("\n}\n\n#[tauri::command]")
            .map(|offset| start + offset + 3)
            .unwrap_or(content.len());
        let section = &content[start..next_fn_offset];
        assert!(
            section.contains("spawn_blocking"),
            "switch_active_conversation_snapshot 必须使用 spawn_blocking 移出主线程"
        );
    }

    #[test]
    fn message_read_command_family_should_be_async_spawn_blocking() {
        // 会话消息读取命令族（主会话 + 委托 + 归档 + 远程 IM）：unarchived_conversations.rs 11 个命令
        let unarchived_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("config_and_persona")
            .join("unarchived_conversations.rs");
        let unarchived_content =
            std::fs::read_to_string(&unarchived_file).expect("read unarchived conversations");
        for name in [
            "get_unarchived_conversation_messages",
            "get_unarchived_conversation_recent_block_messages",
            "get_unarchived_conversation_block_page",
            "get_unarchived_conversation_recent_messages",
            "get_unarchived_conversation_message_by_id",
            "get_tool_result_content",
            "get_delegate_conversation_messages",
            "get_delegate_conversation_block_page",
            "get_active_conversation_messages",
            "get_active_conversation_messages_before",
            "get_active_conversation_messages_after",
        ] {
            let start = unarchived_content
                .find(&format!("async fn {name}("))
                .unwrap_or_else(|| panic!("{name} 应为 async fn"));
            let next_fn_offset = unarchived_content[start..]
                .find("\n}\n\n#[tauri::command]")
                .map(|offset| start + offset + 3)
                .unwrap_or(unarchived_content.len());
            let section = &unarchived_content[start..next_fn_offset];
            // 允许两种写法：迁移期保留裸 spawn_blocking，新命令统一走 offload_blocking。
            assert!(
                section.contains("spawn_blocking") || section.contains("offload_blocking"),
                "{name} 必须移出主线程（spawn_blocking 或 offload_blocking）"
            );
        }

        // 归档消息读取：archive_commands.rs 3 个命令
        let archive_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("system")
            .join("commands")
            .join("archive_commands.rs");
        let archive_content = std::fs::read_to_string(&archive_file).expect("read archive commands");
        for name in ["get_archive_messages", "get_archive_block_page"] {
            let start = archive_content
                .find(&format!("async fn {name}("))
                .unwrap_or_else(|| panic!("{name} 应为 async fn"));
            let next_fn_offset = archive_content[start..]
                .find("\n}\n\n#[tauri::command]")
                .map(|offset| start + offset + 3)
                .unwrap_or(archive_content.len());
            let section = &archive_content[start..next_fn_offset];
            assert!(
                section.contains("spawn_blocking"),
                "{name} 必须使用 spawn_blocking 移出主线程"
            );
        }

        // 远程 IM 联系人会话消息读取：contact_commands.rs 2 个命令
        let contact_file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("remote_im")
            .join("contact_commands.rs");
        let contact_content = std::fs::read_to_string(&contact_file).expect("read contact commands");
        for name in [
            "remote_im_get_contact_conversation_messages",
            "remote_im_get_contact_conversation_block_page",
        ] {
            let contact_start = contact_content
                .find(&format!("async fn {name}("))
                .unwrap_or_else(|| panic!("{name} 应为 async fn"));
            let contact_next_fn = contact_content[contact_start..]
                .find("\n}\n\n#[tauri::command]")
                .map(|offset| contact_start + offset + 3)
                .unwrap_or(contact_content.len());
            let contact_section = &contact_content[contact_start..contact_next_fn];
            assert!(
                contact_section.contains("spawn_blocking"),
                "{name} 必须使用 spawn_blocking 移出主线程"
            );
        }
    }

    #[test]
    fn foreground_mark_read_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("foreground_lifecycle.rs");
        let content = std::fs::read_to_string(&file).expect("read foreground lifecycle");
        let mark_read_start = content
            .find("fn mark_conversation_read")
            .expect("mark_conversation_read exists");
        let mark_read_end = content
            .rfind("}\n\n}")
            .expect("foreground lifecycle impl end exists");
        let mark_read_section = &content[mark_read_start..mark_read_end];

        assert!(
            mark_read_section.contains("with_conversation_mutation"),
            "mark_conversation_read 应保留统一会话 mutation 入口"
        );
        assert!(
            !mark_read_section.contains("conversation_mutation_gate("),
            "mark_conversation_read 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn conversation_service_v2_append_writes_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("conversation_service_v2.rs");
        let content = std::fs::read_to_string(&file).expect("read conversation service v2");
        let scopes = [
            (
                "append_message",
                "fn append_message",
                "fn append_message_locked",
            ),
            (
                "append_message_locked",
                "fn append_message_locked",
                "fn append_messages",
            ),
            (
                "append_messages",
                "fn append_messages",
                "fn append_user_message",
            ),
            (
                "append_user_message",
                "fn append_user_message",
                "fn append_remote_im_user_message",
            ),
            (
                "append_remote_im_user_message",
                "fn append_remote_im_user_message",
                "fn increment_unread_count_if_background",
            ),
        ];

        for (name, start_marker, end_marker) in scopes {
            let start = content.find(start_marker).expect("append scope start exists");
            let end = content.find(end_marker).expect("append scope end exists");
            let section = &content[start..end];
            assert!(
                !section.contains("conversation_mutation_gate("),
                "{name} 必须走统一会话 mutation 入口，禁止重新裸用 conversation_mutation_gate"
            );
            if name != "append_message_locked" {
                assert!(
                    section.contains("with_conversation_mutation"),
                    "{name} 应保留统一会话 mutation 入口"
                );
            }
        }
    }

    #[test]
    fn conversation_service_v2_core_metadata_writes_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("conversation_service_v2.rs");
        let content = std::fs::read_to_string(&file).expect("read conversation service v2");
        let overwrite_start = content
            .find("fn apply_privileged_snapshot_overwrite")
            .expect("apply_privileged_snapshot_overwrite exists");
        let overwrite_end = content
            .find("fn apply_privileged_snapshot_overwrite_inner")
            .expect("apply_privileged_snapshot_overwrite_inner exists");
        let metadata_start = content
            .find("fn apply_external_metadata_patch")
            .expect("apply_external_metadata_patch exists");
        let metadata_end = content
            .find("fn get_conversation_meta")
            .expect("get_conversation_meta exists");
        let overwrite_section = &content[overwrite_start..overwrite_end];
        let metadata_section = &content[metadata_start..metadata_end];

        assert!(
            overwrite_section.contains("with_conversation_mutation"),
            "apply_privileged_snapshot_overwrite 应保留统一会话 mutation 入口"
        );
        assert!(
            !overwrite_section.contains("conversation_mutation_gate("),
            "apply_privileged_snapshot_overwrite 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            metadata_section.contains("with_conversation_mutation"),
            "apply_external_metadata_patch 应保留统一会话 mutation 入口"
        );
        assert!(
            !metadata_section.contains("conversation_mutation_gate("),
            "apply_external_metadata_patch 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn history_delete_and_preview_should_not_use_legacy_direct_locks() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("history_mutations.rs");
        let content = std::fs::read_to_string(&file).expect("read history mutations");
        let delete_start = content
            .find("fn delete_conversation")
            .expect("delete_conversation exists");
        let delete_end = content
            .find("fn rewind_conversation")
            .expect("rewind_conversation exists");
        let preview_start = content
            .find("fn preview_rewind_conversation")
            .expect("preview_rewind_conversation exists");
        let preview_end = content
            .find("fn branch_conversation_from_selection")
            .expect("branch_conversation_from_selection exists");
        let delete_section = &content[delete_start..delete_end];
        let preview_section = &content[preview_start..preview_end];

        assert!(
            delete_section.contains("with_conversation_mutation"),
            "delete_conversation 应保留统一会话 mutation 入口"
        );
        assert!(
            !delete_section.contains("conversation_mutation_gate("),
            "delete_conversation 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            preview_section.contains("lock_conversation_with_metrics"),
            "preview_rewind_conversation 应使用带指标的 conversation lock 入口"
        );
        assert!(
            !preview_section.contains(".conversation_lock\n"),
            "preview_rewind_conversation 禁止直接访问 conversation_lock"
        );
    }

    #[test]
    fn archive_mutations_should_use_unified_conversation_mutation_entry() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("archive_lifecycle.rs");
        let content = std::fs::read_to_string(&file).expect("read archive lifecycle");
        let delete_start = content
            .find("fn delete_archive")
            .expect("delete_archive exists");
        let delete_end = content
            .find("fn unarchive_archive")
            .expect("unarchive_archive exists");
        let unarchive_start = delete_end;
        let unarchive_end = content
            .find("fn resolve_archive_request_conversation_by_id")
            .expect("resolve_archive_request_conversation_by_id exists");
        let delete_section = &content[delete_start..delete_end];
        let unarchive_section = &content[unarchive_start..unarchive_end];

        assert!(
            delete_section.contains("with_conversation_mutation"),
            "delete_archive 应保留统一会话 mutation 入口"
        );
        assert!(
            !delete_section.contains("conversation_mutation_gate("),
            "delete_archive 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        assert!(
            unarchive_section.contains("with_conversation_mutation"),
            "unarchive_archive 应保留统一会话 mutation 入口"
        );
        assert!(
            !unarchive_section.contains("conversation_mutation_gate("),
            "unarchive_archive 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        let compaction_start = content
            .find("fn persist_compaction_message")
            .expect("persist_compaction_message exists");
        let compaction_end = content
            .find("fn import_archives")
            .expect("import_archives exists");
        let compaction_section = &content[compaction_start..compaction_end];

        assert!(
            compaction_section.contains("with_conversation_mutation"),
            "persist_compaction_message 应保留统一会话 mutation 入口"
        );
        assert!(
            !compaction_section.contains("conversation_mutation_gate("),
            "persist_compaction_message 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
        let archive_start = content
            .find("fn archive_conversation")
            .expect("archive_conversation exists");
        let archive_end = content
            .rfind("}\n\n}")
            .expect("archive lifecycle impl end exists");
        let archive_section = &content[archive_start..archive_end];

        assert!(
            archive_section.contains("with_conversation_mutation"),
            "archive_conversation 应保留统一会话 mutation 入口"
        );
        assert!(
            !archive_section.contains("conversation_mutation_gate("),
            "archive_conversation 必须走 with_conversation_mutation，禁止重新裸用 conversation_mutation_gate"
        );
    }

    #[test]
    fn archive_lifecycle_should_not_use_direct_conversation_lock() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("archive_lifecycle.rs");
        let content = std::fs::read_to_string(&file).expect("read archive lifecycle");

        assert!(
            content.contains("lock_conversation_with_metrics"),
            "archive_lifecycle legacy 只读/多会话路径应使用带指标的 conversation lock 入口"
        );
        assert!(
            !content.contains("conversation_lock.lock()"),
            "archive_lifecycle 禁止直接访问 conversation_lock.lock()"
        );
    }

    #[test]
    fn conversation_reads_snapshot_should_use_metric_lock() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("chat")
            .join("conversation_service")
            .join("conversation_reads.rs");
        let content = std::fs::read_to_string(&file).expect("read conversation reads");
        let snapshot_start = content
            .find("fn get_chat_snapshot")
            .expect("get_chat_snapshot exists");
        let snapshot_end = content
            .find("fn get_conversation_recent_messages")
            .expect("get_conversation_recent_messages exists");
        let snapshot_section = &content[snapshot_start..snapshot_end];

        assert!(
            snapshot_section.contains("lock_conversation_with_metrics"),
            "get_chat_snapshot 应使用带指标的 conversation lock 入口"
        );
        assert!(
            !snapshot_section.contains("conversation_lock.lock()"),
            "get_chat_snapshot 禁止直接访问 conversation_lock.lock()"
        );
    }

    #[test]
    fn conversation_mutation_gate_should_wait_without_hard_timeout() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features")
            .join("core")
            .join("domain")
            .join("runtime_lock.rs");
        let content = std::fs::read_to_string(&file).expect("read runtime lock");
        let mutation_gate_start = content
            .find("impl ConversationMutationGate")
            .expect("ConversationMutationGate impl exists");
        let mutation_gate_end = content
            .find("struct TimedConversationMutationGuard")
            .expect("TimedConversationMutationGuard exists");
        let mutation_gate_section = &content[mutation_gate_start..mutation_gate_end];

        assert!(
            !mutation_gate_section.contains("CONVERSATION_LOCK_MAX_WAIT_MS"),
            "conversation mutation gate 必须保持串行等待语义，禁止固定等待超时失败"
        );
        assert!(
            !mutation_gate_section.contains("会话写入门等待超时"),
            "conversation mutation gate 禁止把等待变成用户可见超时错误"
        );
    }

    #[test]
    fn conversation_lock_should_only_be_used_by_service_or_explicit_legacy_exception() {
        let features_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("features");
        let allowed_main = features_root
            .join("chat")
            .join("conversation_service")
            .join("conversation_service_v2.rs");
        let allowed_remote_im_sessions = features_root
            .join("chat")
            .join("conversation_service")
            .join("remote_im_sessions.rs");
        let allowed_archive_lifecycle = features_root
            .join("chat")
            .join("conversation_service")
            .join("archive_lifecycle.rs");
        let allowed_history_mutations = features_root
            .join("chat")
            .join("conversation_service")
            .join("history_mutations.rs");
        let allowed_delegate_resolution = features_root
            .join("chat")
            .join("conversation_service")
            .join("delegate_resolution.rs");
        let allowed_conversation_reads = features_root
            .join("chat")
            .join("conversation_service")
            .join("conversation_reads.rs");
        let allowed_context_reads = features_root
            .join("chat")
            .join("conversation_service")
            .join("context_reads.rs");
        let allowed_foreground_lifecycle = features_root
            .join("chat")
            .join("conversation_service")
            .join("foreground_lifecycle.rs");
        let allowed_metadata_mutations = features_root
            .join("chat")
            .join("conversation_service")
            .join("metadata_mutations.rs");
        // 既有归档命令仍持有两处全局锁；保留精确例外，禁止扩散到其他命令文件。
        let allowed_legacy_conversation_archive = features_root
            .join("system")
            .join("commands")
            .join("conversation_archive.rs");
        let self_test_file = features_root.join("chat").join("tests.rs");
        let mut violations = Vec::<String>::new();

        for path in collect_rs_files(&features_root) {
            if path == allowed_main
                || path == allowed_remote_im_sessions
                || path == allowed_archive_lifecycle
                || path == allowed_history_mutations
                || path == allowed_delegate_resolution
                || path == allowed_conversation_reads
                || path == allowed_context_reads
                || path == allowed_foreground_lifecycle
                || path == allowed_metadata_mutations
                || path == allowed_legacy_conversation_archive
                || path == self_test_file
            {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if content.contains("conversation_lock.lock(")
                || content.contains("conversation_lock\r\n            .lock(")
                || content.contains("conversation_lock\n            .lock(")
            {
                let relative = path
                    .strip_prefix(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
                    .unwrap_or(path.as_path());
                violations.push(relative.display().to_string());
            }
        }

        assert!(
            violations.is_empty(),
            "只有 conversation service 实现文件或显式遗留例外允许直接拿 conversation_lock，违规文件: {:?}",
            violations
        );
    }

    // ========== 计划模式内存态 ==========

    #[test]
    fn plan_mode_set_should_only_write_runtime_slot() {
        let state = test_chat_runtime_state();

        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-a").unwrap());
        switch_conversation_mode_to(&state, "conversation-plan-a", Some(ConversationMode::Plan)).unwrap();
        assert!(get_conversation_plan_mode_enabled(&state, "conversation-plan-a").unwrap());
        switch_conversation_mode_to(&state, "conversation-plan-a", None).unwrap();
        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-a").unwrap());
    }

    #[test]
    fn plan_mode_without_slot_should_default_false_even_if_meta_has_old_value() {
        let state = test_chat_runtime_state();

        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-b").unwrap());
        switch_conversation_mode_to(&state, "conversation-plan-b", Some(ConversationMode::Plan)).unwrap();
        assert!(get_conversation_plan_mode_enabled(&state, "conversation-plan-b").unwrap());

        // 模拟无 slot（新会话）时不再回退 meta，直接 false
        let other = "conversation-plan-c";
        assert!(!get_conversation_plan_mode_enabled(&state, other).unwrap());
        let slots = lock_conversation_runtime_slots(&state).unwrap();
        assert!(slots.get(other).is_none());
    }

    #[test]
    fn plan_mode_slot_is_independent_per_conversation() {
        let state = test_chat_runtime_state();

        switch_conversation_mode_to(&state, "conversation-plan-d", Some(ConversationMode::Plan)).unwrap();
        switch_conversation_mode_to(&state, "conversation-plan-e", None).unwrap();

        assert!(get_conversation_plan_mode_enabled(&state, "conversation-plan-d").unwrap());
        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-e").unwrap());
        // 设置一个会话不影响其他会话
        switch_conversation_mode_to(&state, "conversation-plan-d", None).unwrap();
        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-d").unwrap());
        assert!(!get_conversation_plan_mode_enabled(&state, "conversation-plan-e").unwrap());
    }

    #[test]
    fn schedule_run_from_persisted_conversation_should_fold_tool_history_into_structural_run() {
        let mut conversation = test_chat_conversation("delegate-fold-test", "archived", "2026-08-28T13:00:00Z");
        conversation.conversation_kind = CONVERSATION_KIND_DELEGATE.to_string();
        conversation.root_conversation_id = Some("root-conversation".to_string());
        conversation.delegate_id = Some("delegate-fold-test".to_string());
        conversation.messages.push(test_text_message("user", "执行委托任务", "2026-08-28T13:00:00Z"));
        let mut assistant = test_text_message("assistant", "委托完成。", "2026-08-28T13:29:37Z");
        assistant.tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "content": null,
                "reasoning_content": "先看目录",
                "tool_calls": [
                    { "id": "call-a", "call_id": "call-a", "type": "function", "function": { "name": "exec", "arguments": "{\"command\":\"ls\"}" } },
                    { "id": "call-b", "call_id": "call-b", "type": "function", "function": { "name": "read_file", "arguments": "{\"path\":\"a.rs\"}" } }
                ]
            }),
            serde_json::json!({ "role": "tool", "tool_call_id": "call-a", "content": "file-a" }),
            serde_json::json!({ "role": "tool", "tool_call_id": "call-b", "content": "file-b" }),
        ]);
        assistant.provider_meta = Some(serde_json::json!({ "providerPromptTokens": 1234_u64 }));
        conversation.messages.push(assistant);

        let run = schedule_run_from_persisted_conversation(&conversation).expect("structural run");

        assert_eq!(run.run_id, "persisted-delegate-fold-test");
        assert_eq!(run.delegate_id.as_deref(), Some("delegate-fold-test"));
        assert_eq!(run.status, "success");
        assert_eq!(run.request_count, 1);
        assert_eq!(run.tool_call_count, 2);
        assert_eq!(run.last_tool_name.as_deref(), Some("read_file"));
        // 消息级锚点差：13:00:00Z → 13:29:37Z = 1777 秒
        assert_eq!(run.elapsed_ms, 1_777_000);

        let phases: Vec<&str> = run.events.iter().map(|event| event.phase.as_str()).collect();
        assert_eq!(phases, vec!["dispatch_start", "model_round_start", "model_round_end", "tool_call", "tool_call", "tool_result", "tool_result", "dispatch_end"]);
        assert!(run.events.iter().all(|event| event.elapsed_ms == 0));
        assert_eq!(run.events[0].detail["textPreview"], "执行委托任务");
        assert_eq!(run.events[2].detail["toolCallCount"], 2);
        assert_eq!(run.events[2].detail["reasoningPreview"], "先看目录");
        assert_eq!(run.events[3].detail["toolName"], "exec");
        assert_eq!(run.events[3].detail["argPreview"], "{\"command\":\"ls\"}");
        // tool_result 按 tool_call_id 配对回工具名
        assert_eq!(run.events[5].detail["toolName"], "exec");
        assert_eq!(run.events[6].detail["toolName"], "read_file");
        assert_eq!(run.events[7].detail["textPreview"], "委托完成。");
        assert_eq!(run.events[7].detail["usage"]["providerPromptTokens"], 1234);
    }

    #[test]
    fn schedule_run_from_persisted_conversation_should_return_none_without_events() {
        let conversation = test_chat_conversation("delegate-empty-test", "archived", "2026-08-28T13:29:37Z");
        assert!(schedule_run_from_persisted_conversation(&conversation).is_none());
    }

    // 这条测的代码已经不存在：remote_im_reply_delegate_id 字段随应答委托下线，run 的 delegate_id 改由委托运行时线程会话判定。

    #[test]
    fn list_schedule_runs_should_stay_empty_when_memory_and_disk_have_no_delegate_events() {
        let state = test_chat_runtime_state();
        // delegate- 键：内存与磁盘皆无事件，返回空且不报错
        let runs =
            schedule_event_list_runs_inner(&state, "delegate-not-exist", None).expect("list runs");
        assert!(runs.is_empty());
        // 非 delegate- 前缀键不触发读盘回退
        let plain =
            schedule_event_list_runs_inner(&state, "plain-conversation", None).expect("list plain runs");
        assert!(plain.is_empty());
    }
    fn test_skill_summary(name: &str, description: &str, content: &str) -> SkillSummaryItem {
        SkillSummaryItem {
            name: name.to_string(),
            description: description.to_string(),
            content: content.to_string(),
            path: format!("/skills/{name}/SKILL.md"),
            additional_files: Vec::new(),
            is_builtin: true,
            managed: false,
            enabled: true,
        }
    }

    /// 托管技能摘要：不进启用表，`enabled` 对它没有意义，这里给 true 表示「没被关掉」。
    fn test_managed_skill_summary(name: &str, description: &str) -> SkillSummaryItem {
        SkillSummaryItem {
            managed: true,
            ..test_skill_summary(name, description, "托管正文")
        }
    }

    fn test_agent_with_skill_lists(
        resident: Vec<&str>,
        optional: Vec<&str>,
        permission_mode: Option<&str>,
        permission_skills: Vec<&str>,
    ) -> AgentProfile {
        let mut agent = default_agent();
        agent.resident_skill_names = resident.into_iter().map(|value| value.to_string()).collect();
        agent.optional_skill_names = optional.into_iter().map(|value| value.to_string()).collect();
        if let Some(mode) = permission_mode {
            agent.permission_control = AgentPermissionControl {
                enabled: true,
                mode: mode.to_string(),
                builtin_tool_names: Vec::new(),
                skill_names: permission_skills
                    .into_iter()
                    .map(|value| value.to_string())
                    .collect(),
                mcp_tool_names: Vec::new(),
            };
        }
        agent
    }

    #[test]
    fn resident_skill_should_inject_fulltext_and_skip_unavailable() {
        let state = test_chat_runtime_state();
        let scope_key = hidden_skill_cache_scope_key(&state);
        hidden_skill_summaries_cache()
            .lock()
            .expect("lock skill cache")
            .insert(
                scope_key,
                vec![
                    test_skill_summary("leader", "统筹", "正文：先给结论，再给依据。"),
                    test_skill_summary(
                        "assistant-space-guide",
                        "助理空间",
                        "空间正文",
                    ),
                ],
            );

        // 会话无项目工作目录绑定，项目 Skill 为空，仅合并助理空间 Skill。
        let conversation =
            test_chat_conversation("conversation-skill-injection", "active", "2026-01-01T00:00:00Z");

        // 常驻 skill 正文全文注入；清单里没有的名字直接跳过，不报错。
        let agent = test_agent_with_skill_lists(vec!["leader", "not-installed"], vec![], None, vec![]);
        let block = build_resident_skill_fulltext_block(&state, &conversation, &agent);
        assert!(block.contains("正文：先给结论，再给依据。"), "got: {block}");
        assert!(block.contains("你的常驻技能"), "got: {block}");
        assert!(!block.contains("not-installed"), "got: {block}");

        // 可选 skill 只给引用：名字 + 描述 + 路径，不注入正文。
        let agent =
            test_agent_with_skill_lists(vec![], vec!["assistant-space-guide"], None, vec![]);
        let block = build_optional_skill_reference_block(&state, &conversation, &agent);
        assert!(block.contains("/skills/assistant-space-guide/SKILL.md"), "got: {block}");
        assert!(!block.contains("空间正文"), "got: {block}");

        // 权限白名单未放行的 skill 不注入。
        let agent = test_agent_with_skill_lists(
            vec!["leader"],
            vec![],
            Some("whitelist"),
            vec!["other-skill"],
        );
        assert!(build_resident_skill_fulltext_block(&state, &conversation, &agent).is_empty());
    }

    #[test]
    fn project_skills_should_merge_and_override_assistant_skills() {
        let state = test_chat_runtime_state();
        // 助理空间全局 skill：为同名覆盖准备旧条目。
        hidden_skill_summaries_cache()
            .lock()
            .expect("lock skill cache")
            .insert(
                hidden_skill_cache_scope_key(&state),
                vec![test_skill_summary(
                    "assistant-space-guide",
                    "助理空间旧描述",
                    "空间正文",
                )],
            );
        // 项目 `.pai/skills`：新增 demo，并同名覆盖 assistant-space-guide。
        let project_root = state
            .llm_workspace_path
            .parent()
            .expect("workspace parent")
            .join(format!("project-{}", Uuid::new_v4()));
        let skills_dir = project_root.join(".pai").join("skills");
        for (dir, name, description) in [
            ("demo", "demo", "项目专用能力"),
            ("assistant-space-guide", "assistant-space-guide", "项目覆盖描述"),
        ] {
            let skill_dir = skills_dir.join(dir);
            std::fs::create_dir_all(&skill_dir).expect("create project skill dir");
            std::fs::write(
                skill_dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {description}\n---\n\n正文\n"),
            )
            .expect("write project skill");
        }
        let mut conversation = test_chat_conversation(
            "conversation-project-skills",
            "active",
            "2026-01-01T00:00:00Z",
        );
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "project".to_string(),
            name: "project".to_string(),
            path: project_root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }];
        let agent = test_agent_with_skill_lists(vec![], vec![], None, vec![]);
        let block =
            build_hidden_skill_snapshot_block_for_agent(&state, &conversation, Some(&agent));
        assert!(block.contains("demo"), "应包含项目 Skill，got: {block}");
        assert!(
            block.contains("项目覆盖描述"),
            "项目同名 Skill 应覆盖助理空间同名 Skill，got: {block}"
        );
        assert!(
            !block.contains("助理空间旧描述"),
            "被覆盖的助理空间同名 Skill 不应出现，got: {block}"
        );

        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn project_skills_should_bypass_agent_permission_whitelist() {
        let state = test_chat_runtime_state();
        hidden_skill_summaries_cache()
            .lock()
            .expect("lock skill cache")
            .insert(
                hidden_skill_cache_scope_key(&state),
                vec![test_skill_summary(
                    "assistant-space-guide",
                    "助理空间旧描述",
                    "空间正文",
                )],
            );
        let project_root = state
            .llm_workspace_path
            .parent()
            .expect("workspace parent")
            .join(format!("project-{}", Uuid::new_v4()));
        let skills_dir = project_root.join(".pai").join("skills");
        let skill_dir = skills_dir.join("demo");
        std::fs::create_dir_all(&skill_dir).expect("create project skill dir");
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: demo\ndescription: 项目专用能力\n---\n\n正文\n",
        )
        .expect("write project skill");
        let mut conversation = test_chat_conversation(
            "conversation-project-skills-bypass",
            "active",
            "2026-01-01T00:00:00Z",
        );
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "project".to_string(),
            name: "project".to_string(),
            path: project_root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }];
        // 白名单只放行全局 skill，项目 skill 仍应出现。
        let agent = test_agent_with_skill_lists(
            vec![],
            vec![],
            Some("whitelist"),
            vec!["assistant-space-guide"],
        );
        let block =
            build_hidden_skill_snapshot_block_for_agent(&state, &conversation, Some(&agent));
        assert!(block.contains("demo"), "项目 Skill 不吃权限控制，got: {block}");

        let _ = std::fs::remove_dir_all(&project_root);
    }

    // ==================== 系统托管技能 ====================

    #[test]
    fn managed_skill_presets_should_declare_leader_injection() {
        for dir_name in ["pai-guide", "assistant-interaction-guide", "persona-craft"] {
            let preset = workspace_preset_skill(dir_name)
                .unwrap_or_else(|| panic!("缺少预设技能：{dir_name}"));
            assert_eq!(
                preset.managed,
                Some(ManagedSkillInjection::TeamLeader),
                "{dir_name} 应登记为队长会话托管"
            );
            assert!(
                is_managed_skill_name(dir_name),
                "{dir_name} 应被认定为托管技能名"
            );
        }
        // 其余内置技能保持可开关、可勾选。
        for dir_name in ["code-review", "memory-generation", "user-browser"] {
            let preset = workspace_preset_skill(dir_name).expect("预设技能存在");
            assert_eq!(preset.managed, None, "{dir_name} 不应被托管");
            assert!(
                !is_managed_skill_name(dir_name),
                "{dir_name} 不应被认定为托管技能名"
            );
        }
        // persona-craft 的正文要能被解析出名字与说明，否则装配出的是个空技能。
        let body = workspace_preset_skill("persona-craft")
            .expect("persona-craft 已登记")
            .skill_md;
        assert!(body.starts_with("---"), "SKILL.md 应以 frontmatter 开头");
        assert!(body.contains("name: persona-craft"), "frontmatter 名字应可用于启停判定");
        assert!(body.contains("description:"), "frontmatter 缺说明");
        assert!(body.contains("给这项工作造一个人"), "正文缺展示标题");
    }

    #[test]
    fn managed_skill_should_reject_manual_toggle() {
        let state = test_chat_runtime_state();
        let err = test_runtime()
            .block_on(crate::commands::skill_set_enabled_inner(&state, "pai-guide", false))
            .expect_err("托管技能必须拒绝启停");
        assert!(err.contains("托管"), "报错要说清是托管技能，got: {err}");
        // 拒绝落在写启用表之前：状态目录里不该留下这条记录。
        let map = load_skill_enabled_map_at_root(&configured_workspace_root_path(&state).expect("workspace root")).expect("读取启用表");
        assert!(
            !map.contains_key("pai-guide"),
            "托管技能不应写入启用表，got: {map:?}"
        );
    }

    #[test]
    fn managed_skills_should_inject_only_for_leader_sessions() {
        let state = team_test_state();
        let mut disabled = test_skill_summary("code-review-old", "已关闭技能描述", "普通正文");
        disabled.enabled = false;
        update_hidden_skill_snapshot_cache(
            &state,
            &[
                test_skill_summary("code-review", "普通技能描述", "普通正文"),
                disabled,
                test_managed_skill_summary("pai-guide", "托管技能描述"),
            ],
            None,
        )
        .expect("刷新技能快照");

        // 两份清单分开存：托管技能只进队长那份。
        {
            let guard = hidden_skill_summaries_cache().lock().expect("lock skill cache");
            let non_leader = guard
                .get(&hidden_skill_cache_scope_key(&state))
                .expect("非队长清单");
            assert_eq!(
                non_leader.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(),
                vec!["code-review"],
                "非队长清单应只含已启用且非托管的技能"
            );
            let leader = guard
                .get(&hidden_skill_leader_cache_key(&state))
                .expect("队长清单");
            assert_eq!(
                leader.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(),
                vec!["code-review", "pai-guide"],
                "队长清单应额外带上托管技能，且已关闭技能仍不注入"
            );
        }

        let agent = test_agent_with_skill_lists(vec![], vec![], None, vec![]);

        // 队长会话：普通技能 + 托管技能都在。
        let leader = persist_team_leader(&state, "conversation-managed-leader");
        let block = build_hidden_skill_snapshot_block_for_agent(&state, &leader, Some(&agent));
        assert!(block.contains("普通技能描述"), "got: {block}");
        assert!(block.contains("托管技能描述"), "队长会话应带上托管技能，got: {block}");
        assert!(!block.contains("已关闭技能描述"), "已关闭技能不该注入，got: {block}");

        // 队员会话（招募出来的追问会话，挂着成员身份）：托管技能不注入。
        let member_id = recruit_member(&state, &leader.id, "李工")["conversationId"]
            .as_str()
            .expect("member conversation id")
            .to_string();
        let member = test_chat_conversation(&member_id, "active", &now_iso());
        let block = build_hidden_skill_snapshot_block_for_agent(&state, &member, Some(&agent));
        assert!(block.contains("普通技能描述"), "got: {block}");
        assert!(!block.contains("托管技能描述"), "队员会话不该带托管技能，got: {block}");

        // 归档会话：判据与队伍工具一致，不算队长，托管技能同样不注入。
        let mut archived = test_chat_conversation("conversation-managed-archived", "active", &now_iso());
        archived.archived_at = Some(now_iso());
        state_schedule_conversation_persist(&state, &archived).expect("persist archived");
        flush_pending_persists_blocking(&state).expect("flush archived");
        let block = build_hidden_skill_snapshot_block_for_agent(&state, &archived, Some(&agent));
        assert!(!block.contains("托管技能描述"), "归档会话不该带托管技能，got: {block}");
    }

    #[test]
    fn managed_skill_should_stay_out_of_persona_skill_lists() {
        let state = test_chat_runtime_state();
        update_hidden_skill_snapshot_cache(
            &state,
            &[
                test_skill_summary("code-review", "普通技能描述", "普通正文"),
                test_managed_skill_summary("pai-guide", "托管技能描述"),
            ],
            None,
        )
        .expect("刷新技能快照");
        let conversation =
            test_chat_conversation("conversation-managed-persona", "active", &now_iso());

        // 人格里挂着托管技能也拿不到：它不在人格可选的那份清单里，配置残留直接失效。
        let agent = test_agent_with_skill_lists(vec!["pai-guide"], vec!["pai-guide"], None, vec![]);
        let resident = build_resident_skill_fulltext_block(&state, &conversation, &agent);
        assert!(!resident.contains("托管技能描述"), "got: {resident}");
        let optional = build_optional_skill_reference_block(&state, &conversation, &agent);
        assert!(!optional.contains("pai-guide"), "got: {optional}");
        assert!(!optional.contains("托管技能描述"), "got: {optional}");
        // 同一个人格挂普通技能仍然照常注入。
        let agent = test_agent_with_skill_lists(vec!["code-review"], vec![], None, vec![]);
        let resident = build_resident_skill_fulltext_block(&state, &conversation, &agent);
        assert!(resident.contains("普通正文"), "got: {resident}");
    }

    #[test]
    fn managed_skill_frontmatter_name_should_match_dir_name() {
        let root = std::env::temp_dir().join(format!("eca-managed-skill-fm-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp root");
        let managed = workspace_preset_skills()
            .iter()
            .filter(|preset| preset.managed.is_some())
            .collect::<Vec<_>>();
        assert!(!managed.is_empty(), "至少应登记一个托管技能");
        for preset in managed {
            // 列表按目录名认托管，启停与人格候选按 frontmatter 名认；两边不一致就会静默脱钩，
            // 面板上还标着托管，接口却拦不住启停。所以每个托管技能都要真的解析一遍。
            let dir = root.join(preset.dir_name);
            std::fs::create_dir_all(&dir).expect("create preset dir");
            let skill_md = dir.join("SKILL.md");
            std::fs::write(&skill_md, preset.skill_md).expect("write preset skill");
            let (name, description, body) = parse_skill_file(&skill_md).expect("解析预设技能");
            assert_eq!(
                name, preset.dir_name,
                "托管技能的 frontmatter 名字必须与目录名一致"
            );
            assert!(is_managed_skill_name(&name), "按技能名也要认得出托管：{name}");
            assert!(!description.trim().is_empty(), "{name} 缺少 description");
            assert!(!body.trim().is_empty(), "{name} 缺少正文");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn managed_skill_should_inject_even_when_user_turned_it_off() {
        let state = test_chat_runtime_state();
        // 用户以前把托管技能关过：启用表里是 false，队长会话仍然要拿到它。
        let mut turned_off = test_managed_skill_summary("pai-guide", "托管技能描述");
        turned_off.enabled = false;
        update_hidden_skill_snapshot_cache(
            &state,
            &[
                test_skill_summary("code-review", "普通技能描述", "普通正文"),
                turned_off,
            ],
            None,
        )
        .expect("刷新技能快照");

        {
            let guard = hidden_skill_summaries_cache().lock().expect("lock skill cache");
            let non_leader = guard
                .get(&hidden_skill_cache_scope_key(&state))
                .expect("非队长清单");
            assert!(
                non_leader.iter().all(|item| !item.managed),
                "托管技能不该进非队长清单"
            );
            let leader = guard
                .get(&hidden_skill_leader_cache_key(&state))
                .expect("队长清单");
            assert!(
                leader
                    .iter()
                    .any(|item| item.managed && item.name == "pai-guide"),
                "队长清单不看启用表，托管技能即使在启用表里是 false 也要在：{:?}",
                leader.iter().map(|item| item.name.as_str()).collect::<Vec<_>>()
            );
        }

        let agent = test_agent_with_skill_lists(vec![], vec![], None, vec![]);
        let leader = persist_team_leader(&state, "conversation-managed-turned-off");
        let block = build_hidden_skill_snapshot_block_for_agent(&state, &leader, Some(&agent));
        assert!(
            block.contains("托管技能描述"),
            "队长会话不该因为用户关过它而少一个技能，got: {block}"
        );

        // 非队长会话仍然拿不到它。
        let mut archived =
            test_chat_conversation("conversation-managed-turned-off-archived", "active", &now_iso());
        archived.archived_at = Some(now_iso());
        state_schedule_conversation_persist(&state, &archived).expect("persist archived");
        flush_pending_persists_blocking(&state).expect("flush archived");
        let block = build_hidden_skill_snapshot_block_for_agent(&state, &archived, Some(&agent));
        assert!(!block.contains("托管技能描述"), "非队长会话仍不该带托管技能，got: {block}");
    }

    #[test]
    fn clearing_skill_cache_should_drop_both_role_lists() {
        let state = test_chat_runtime_state();
        update_hidden_skill_snapshot_cache(
            &state,
            &[
                test_skill_summary("code-review", "普通技能描述", "普通正文"),
                test_managed_skill_summary("pai-guide", "托管技能描述"),
            ],
            None,
        )
        .expect("刷新技能快照");
        let non_leader_key = hidden_skill_cache_scope_key(&state);
        let leader_key = hidden_skill_leader_cache_key(&state);
        {
            let guard = hidden_skill_summaries_cache().lock().expect("lock skill cache");
            assert!(guard.get(&non_leader_key).is_some(), "刷新后非队长清单应在");
            assert!(guard.get(&leader_key).is_some(), "刷新后队长清单应在");
        }

        clear_hidden_skill_snapshot_cache(&state).expect("清技能缓存");

        // 以后再加第三份清单时，收口必须同样清掉；漏清比清错更难发现。
        {
            let guard = hidden_skill_summaries_cache().lock().expect("lock skill cache");
            assert!(guard.get(&non_leader_key).is_none(), "非队长清单应被清掉");
            assert!(guard.get(&leader_key).is_none(), "队长清单也应被清掉");
        }
        assert!(
            build_hidden_skill_snapshot_block(&state).is_empty(),
            "字符串快照也应一并清空"
        );
    }

    #[test]
    fn global_string_snapshot_should_exclude_managed_skills() {
        let state = test_chat_runtime_state();
        update_hidden_skill_snapshot_cache(
            &state,
            &[
                test_skill_summary("code-review", "普通技能描述", "普通正文"),
                test_managed_skill_summary("pai-guide", "托管技能描述"),
            ],
            None,
        )
        .expect("刷新技能快照");

        // 结构化缓存未命中时走这份字符串兜底，它对所有会话生效：
        // 只要它含托管技能，队员会话就会在降级那一刻把托管技能拿到手。
        let snapshot = build_hidden_skill_snapshot_block(&state);
        assert!(snapshot.contains("普通技能描述"), "got: {snapshot}");
        assert!(
            !snapshot.contains("托管技能描述"),
            "兜底字符串快照不得含托管技能，got: {snapshot}"
        );
        assert!(!snapshot.contains("pai-guide"), "got: {snapshot}");
    }

    #[test]
    fn agent_follows_session_delegate_model_should_recognize_role_session_sentinel_and_empty() {
        let mut agent = default_agent();
        agent.id = "agent-a".to_string();
        agent.name = "人格 A".to_string();
        agent.is_subagent = true;
        agent.api_config_ids = vec!["role:session".to_string()];
        assert!(agent_follows_session_delegate_model(&agent));

        // 存量 role:expert 按「跟随会话」解释：专家模型已改为隐形兜底，
        // 委托再直接指向它，等于把任务交给一个用户已经看不见的模型。
        let mut agent_expert = default_agent();
        agent_expert.is_subagent = true;
        agent_expert.api_config_ids = vec!["role:expert".to_string()];
        assert!(agent_follows_session_delegate_model(&agent_expert));

        let mut agent_custom = default_agent();
        agent_custom.is_subagent = true;
        agent_custom.api_config_ids = vec!["provider-a::model-a".to_string()];
        assert!(!agent_follows_session_delegate_model(&agent_custom));

        // 未配置委托模型时默认跟随会话
        let agent_empty = default_agent();
        assert!(agent_follows_session_delegate_model(&agent_empty));
    }

    #[test]
    fn resolve_follow_session_delegate_api_config_should_prefer_source_conversation_then_expert() {
        let mut app_config = AppConfig::default();
        app_config.expert_api_config_id = "provider-a::expert".to_string();
        app_config.api_configs = vec![ApiConfig {
            id: "provider-a::expert".to_string(),
            name: "provider-a/expert".to_string(),
            allow_concurrent_requests: false,
            api_key: "k".to_string(),
            model: "expert".to_string(),
            failure_retry_count: 0,
            ..Default::default()
        }];

        // 源会话有首选模型时优先用它
        let resolved = resolve_follow_session_delegate_api_config(&app_config, Some("provider-a::expert"));
        assert_eq!(resolved.as_deref(), Some("provider-a::expert"));

        // 源会话无首选时回退全局专家
        let resolved = resolve_follow_session_delegate_api_config(&app_config, None);
        assert_eq!(resolved.as_deref(), Some("provider-a::expert"));

        // 空字符串视为无首选
        let resolved = resolve_follow_session_delegate_api_config(&app_config, Some("  "));
        assert_eq!(resolved.as_deref(), Some("provider-a::expert"));
    }

    // ==================== 会话队伍工具 ====================

    fn team_test_persona(agent_id: &str, name: &str) -> AgentProfile {
        let mut agent = default_agent();
        agent.id = agent_id.to_string();
        agent.name = name.to_string();
        agent
    }

    /// 外部智能体：执行交给外部智能体。同 agent 多实例只对外部智能体开放。
    fn team_test_external_persona(agent_id: &str, name: &str) -> AgentProfile {
        let mut agent = team_test_persona(agent_id, name);
        agent.external = Some(ExternalAgentSpec {
            backend: "codex".to_string(),
            ..Default::default()
        });
        agent
    }

    fn team_test_state() -> AppState {
        let state = test_chat_runtime_state();
        // 队长是默认人格 Pai；队员必须是别的人格，因此测试基座预置两个可选角色。
        // 另加一个外部智能体：只有它能被同一支队伍招成多名队员。
        state_write_agents_cached(
            &state,
            &[
                default_agent(),
                team_test_persona("agent-li", "李工"),
                team_test_persona("agent-wang", "王工"),
                team_test_external_persona("agent-ext", "worker"),
                default_user_persona(),
            ],
        )
        .expect("write agents");
        state
    }

    /// 队伍工具短号：名册条目带 shortId，用短号能定位到队员。
    #[test]
    fn team_tools_should_accept_numeric_short_id() {
        let state = team_test_state();
        persist_team_leader(&state, "team-leader-short-id");
        recruit_member(&state, "team-leader-short-id", "李工");
        flush_pending_persists_blocking(&state).expect("flush team conversations");
        run_global_short_id_bootstrap(&state).expect("bootstrap short ids");

        let leader = team_leader_meta_for_roster(&state, &team_session_id("team-leader-short-id"))
            .expect("leader roster");
        let member = leader
            .team
            .members
            .iter()
            .find(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
            .cloned()
            .expect("有在队队员");
        let member_conversation_id = member.conversation_id.trim().to_string();
        let short_id =
            team_conversation_short_id(&state, &member_conversation_id).expect("队员会话要有短号");

        let persona_names = TeamPersonaNames::load(&state);
        let entry = team_member_entry_json(&state, &persona_names, &member, &AppConfig::default(), None);
        assert_eq!(
            entry["shortId"],
            serde_json::json!(short_id),
            "名册条目要带出可寻址的短号"
        );

        let located = team_find_active_member_by_role(
            &state,
            &leader.team,
            &persona_names,
            "",
            Some(&short_id.to_string()),
        )
        .expect("按短号定位队员");
        assert_eq!(located.conversation_id.trim(), member_conversation_id);

        // 不存在的短号要按原文报错，不能误配到别的队员。
        let err = team_find_active_member_by_role(
            &state,
            &leader.team,
            &persona_names,
            "",
            Some("987654"),
        )
        .expect_err("不存在的短号必须失败");
        assert!(err.contains("987654"), "错误文案要回显用户给的原文：{err}");
    }

    fn team_session_id(conversation_id: &str) -> String {
        format!("{}::{}", DEFAULT_AGENT_ID, conversation_id)
    }

    fn persist_team_leader(state: &AppState, conversation_id: &str) -> Conversation {
        let now = now_iso();
        let mut leader = test_chat_conversation(conversation_id, "active", &now);
        leader.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        state_schedule_conversation_persist(state, &leader).expect("persist leader");
        flush_pending_persists_blocking(state).expect("flush leader");
        leader
    }

    fn recruit_member(
        state: &AppState,
        leader_id: &str,
        role: &str,
    ) -> Value {
        test_runtime()
            .block_on(builtin_team_recruit(
                state,
                &team_session_id(leader_id),
                TeamRecruitToolArgs {
                    role: role.to_string(),
                    duty: Some("查资料".to_string()),
                    persona: None,
                },
            ))
            .expect("recruit member")
    }

    /// `team_send` 是 async；同步测试统一从这里驱动，避免每处各起一个运行时。
    fn builtin_team_send_sync(
        state: &AppState,
        session_id: &str,
        args: TeamSendToolArgs,
    ) -> Result<Value, String> {
        test_runtime().block_on(builtin_team_send(state, session_id, args))
    }

    // ==================== 队伍议题看板 ====================

    fn kanban_upsert_request(
        title: Option<&str>,
        issue_number: Option<u32>,
        status: Option<&str>,
    ) -> kanban::KanbanUpsertRequest {
        kanban::KanbanUpsertRequest {
            issues: vec![kanban::KanbanIssueUpsertItem {
                issue_number,
                title: title.map(str::to_string),
                status: status.map(str::to_string),
                assignee: None,
                // 新建与改状态都要求带理由；测试里统一给一句，要测「缺理由」的用例自己覆盖。
                note: Some("用户提过这件事".to_string()),
                parent_number: None,
                worktree: None,
                write_scopes: None,
            }],
        }
    }

    fn kanban_list_request(status: &str) -> kanban::KanbanListRequest {
        kanban::KanbanListRequest {
            status: vec![status.to_string()],
            assignee: None,
        }
    }

    /// 给队长会话建一条真实议题并返回编号。
    ///
    /// 本地 chat 会话的 `team_session_allows_kanban` 为真，派活必须带存在的议题编号，
    /// 所以需要过校验的用例先建议题，而不是把校验绕空。
    fn seed_kanban_issue(state: &AppState, leader_id: &str, title: &str) -> u32 {
        let output = kanban::builtin_kanban_upsert(
            state,
            &team_session_id(leader_id),
            kanban_upsert_request(Some(title), None, None),
        )
        .expect("seed kanban issue");
        let marker = "created #";
        let start = output.find(marker).expect("新建议题应返回编号") + marker.len();
        let digits: String = output[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse().expect("议题编号应为数字")
    }

    #[test]
    fn kanban_should_accept_leader_session_and_reject_member_session() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-leader");
        let output = kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&leader.id),
            kanban_upsert_request(Some("接看板磁贴"), None, None),
        )
        .expect("leader should write the board");
        assert!(output.contains("created #1"), "{output}");

        let member = recruit_member(&state, &leader.id, "李工");
        let member_id = member["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let err = kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&member_id),
            kanban_upsert_request(Some("队员偷偷建一条"), None, None),
        )
        .expect_err("member session must be rejected");
        assert!(
            err.contains("主会话"),
            "报错应说清只能在主会话使用：{err}"
        );
    }

    #[test]
    fn kanban_list_should_require_status() {
        // status 是必填：空着查会得到一个「全板」的假象，模型分不清是没数据还是没过滤。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-list-status");
        let err = kanban::builtin_kanban_list(
            &state,
            &team_session_id(&leader.id),
            kanban::KanbanListRequest {
                status: vec!["   ".to_string()],
                assignee: None,
            },
        )
        .expect_err("缺 status 必须报错");
        assert!(err.contains("必填"), "报错要点明 status 必填：{err}");
    }

    #[test]
    fn kanban_list_should_reject_unknown_status() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-list-bad-status");
        let err = kanban::builtin_kanban_list(
            &state,
            &team_session_id(&leader.id),
            kanban_list_request("不存在"),
        )
        .expect_err("非法状态必须报错");
        assert!(err.contains("非法"), "{err}");
        assert!(err.contains("discussing"), "报错要列出可选状态：{err}");
    }

    /// 多选状态：一次查两类，两边都要回来；单选仍然只回一类。
    #[test]
    fn kanban_list_should_accept_multiple_statuses() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-list-multi-status");
        let session = team_session_id(&leader.id);
        let first = seed_kanban_issue(&state, &leader.id, "待议的一条");
        let second = seed_kanban_issue(&state, &leader.id, "解决中的一条");
        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(None, Some(second), Some("in_progress")),
        )
        .expect("把第二条推到解决中");

        let multi = kanban::builtin_kanban_list(
            &state,
            &session,
            kanban::KanbanListRequest {
                status: vec!["discussing".to_string(), "in_progress".to_string()],
                assignee: None,
            },
        )
        .expect("多选查询");
        assert!(multi.contains(&format!("#{first}")), "待议那条要在：{multi}");
        assert!(
            multi.contains(&format!("#{second}")),
            "解决中那条也要在：{multi}"
        );

        let single =
            kanban::builtin_kanban_list(&state, &session, kanban_list_request("in_progress"))
                .expect("单选查询");
        assert!(single.contains(&format!("#{second}")), "{single}");
        assert!(
            !single.contains(&format!("#{first}")),
            "单选不该带出别的状态：{single}"
        );
    }

    #[test]
    fn kanban_set_plan_should_only_mount_on_leader_session() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-plan-mount");
        let has = |tools: &[String], name: &str| tools.iter().any(|item| item == name);

        let leader_tools = mounted_all_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        assert!(
            has(&leader_tools, "kanban_list"),
            "队长会话应挂 kanban_list：{leader_tools:?}"
        );
        assert!(
            has(&leader_tools, "kanban_upsert"),
            "队长会话应挂 kanban_upsert：{leader_tools:?}"
        );
        assert!(
            has(&leader_tools, "kanban_set_plan"),
            "队长会话应挂 kanban_set_plan：{leader_tools:?}"
        );

        let member = recruit_member(&state, &leader.id, "李工");
        let member_id = member["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let member_tools = mounted_all_tools(&team_assembly(&state, &team_session_id(&member_id)));
        assert!(
            !has(&member_tools, "kanban_list"),
            "队员会话不该挂 kanban_list：{member_tools:?}"
        );
        assert!(
            !has(&member_tools, "kanban_upsert"),
            "队员会话不该挂 kanban_upsert：{member_tools:?}"
        );
        assert!(
            !has(&member_tools, "kanban_set_plan"),
            "队员会话不该挂 kanban_set_plan：{member_tools:?}"
        );
    }

    #[test]
    fn kanban_set_plan_tool_should_set_and_overwrite() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-plan-tool");
        let session = team_session_id(&leader.id);
        kanban::builtin_kanban_upsert(&state, &session, kanban_upsert_request(Some("设计划"), None, None))
            .expect("create issue");

        let first = std::env::temp_dir().join("kanban-set-plan-tool-first.md");
        let second = std::env::temp_dir().join("kanban-set-plan-tool-second.md");
        let first_raw = first.to_string_lossy().to_string();
        let second_raw = second.to_string_lossy().to_string();

        let set = kanban::builtin_kanban_set_plan(
            &state,
            &session,
            kanban::KanbanSetPlanToolRequest {
                number: Some(1),
                plan_path: Some(first_raw),
            },
        )
        .expect("set plan");
        assert!(
            set.contains("kanban-set-plan-tool-first.md"),
            "返回值要带上设置后的路径：{set}"
        );

        // 没有卸载动作，已挂再设就是覆盖成新路径，不该报错。
        let overwritten = kanban::builtin_kanban_set_plan(
            &state,
            &session,
            kanban::KanbanSetPlanToolRequest {
                number: Some(1),
                plan_path: Some(second_raw),
            },
        )
        .expect("覆盖更新不该报错");
        assert!(
            overwritten.contains("kanban-set-plan-tool-second.md"),
            "要返回新路径：{overwritten}"
        );
        assert!(
            !overwritten.contains("kanban-set-plan-tool-first.md"),
            "不能还回显旧路径：{overwritten}"
        );
    }

    /// 负责人必须是名册里的在队队员：名册外的人一律拒绝，报错要带上可选角色。
    #[test]
    fn kanban_assignee_should_reject_role_outside_roster() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-roster-guard");
        recruit_member(&state, &leader.id, "李工");
        let session = team_session_id(&leader.id);

        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(Some("派给不存在的人"), None, None),
        )
        .expect("create issue");

        let mut request = kanban_upsert_request(Some("派给不存在的人"), Some(1), Some("todo"));
        request.issues[0].assignee = Some("member:不存在的人".to_string());
        let err = kanban::builtin_kanban_upsert(&state, &session, request)
            .expect_err("名册外的角色必须被拒绝");
        assert!(err.contains("不存在的人"), "报错要点明是哪个角色：{err}");
        // 模型只看「不存在」会继续猜名字：必须把可选角色列给它。
        assert!(err.contains("李工"), "报错要列出当前在队角色：{err}");

        // 被拒绝的写入不能落库，更不能建出一条挂着无效负责人的议题。
        let listed = kanban::builtin_kanban_list(&state, &session, kanban_list_request("discussing"))
            .expect("list after rejection");
        assert!(
            !listed.contains("· 不存在的人"),
            "被拒绝的指派不得落库：{listed}"
        );
    }

    /// 名册为空时，任何 `member:` 都不成立——没有队员可派。
    #[test]
    fn kanban_assignee_should_reject_any_member_role_when_roster_empty() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-empty-roster");
        let session = team_session_id(&leader.id);

        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(Some("空名册派活"), None, None),
        )
        .expect("create issue");

        let mut request = kanban_upsert_request(Some("空名册派活"), Some(1), Some("todo"));
        request.issues[0].assignee = Some("member:李工".to_string());
        let err = kanban::builtin_kanban_upsert(&state, &session, request)
            .expect_err("名册为空时不该接受任何队员指派");
        assert!(err.contains("没有在队队员"), "报错要说明名册为空：{err}");
    }

    /// `leader` 与 `none` 不引用任何人，没有名册也必须能写。
    /// 新建不能顺手挂负责人，所以都是两步：先建，再带编号把状态和负责人一起改。
    #[test]
    fn kanban_assignee_should_allow_leader_and_none_without_roster() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-leader-none");
        let session = team_session_id(&leader.id);

        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(Some("派给队长自己"), None, None),
        )
        .expect("create leader issue");
        let mut leader_request = kanban_upsert_request(Some("派给队长自己"), Some(1), Some("in_progress"));
        leader_request.issues[0].assignee = Some("leader".to_string());
        let output = kanban::builtin_kanban_upsert(&state, &session, leader_request).expect("leader 不受名册影响");
        assert!(output.contains("· leader"), "{output}");

        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(Some("不分配"), None, None),
        )
        .expect("create unassigned issue");
        let mut none_request = kanban_upsert_request(Some("不分配"), Some(2), Some("todo"));
        none_request.issues[0].assignee = Some("none".to_string());
        let output = kanban::builtin_kanban_upsert(&state, &session, none_request).expect("none 不受名册影响");
        assert!(output.contains("· none"), "{output}");
    }

    #[test]
    fn kanban_should_keep_numbers_scoped_per_leader_conversation() {
        let state = team_test_state();
        let a = persist_team_leader(&state, "conversation-kanban-a");
        let b = persist_team_leader(&state, "conversation-kanban-b");
        let out_a = kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&a.id),
            kanban_upsert_request(Some("A 的议题"), None, None),
        )
        .expect("a upsert");
        let out_b = kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&b.id),
            kanban_upsert_request(Some("B 的议题"), None, None),
        )
        .expect("b upsert");
        assert!(out_a.contains("#1 "), "{out_a}");
        assert!(out_b.contains("#1 "), "两块看板各自从 1 开始：{out_b}");
    }

    #[test]
    fn kanban_should_reject_unknown_number_without_creating_issue() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-unknown");
        kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&leader.id),
            kanban_upsert_request(Some("一"), None, None),
        )
        .expect("create #1");

        let err = kanban::builtin_kanban_upsert(
            &state,
            &team_session_id(&leader.id),
            kanban_upsert_request(Some("改一个不存在的号"), Some(9), None),
        )
        .expect_err("unknown number must fail");
        assert!(err.contains("不存在"), "{err}");

        // 关键：报错之后看板上不能多出一条。悄悄新建比报错严重得多。
        let listed = kanban::builtin_kanban_list(&state, &team_session_id(&leader.id), kanban_list_request("discussing"))
            .expect("list");
        assert!(listed.contains("#1 "), "{listed}");
        assert!(!listed.contains("#9 "), "不能凭空建出 9 号：{listed}");
        assert_eq!(listed.matches("- #").count(), 1, "{listed}");
    }

    fn member_message_kinds(state: &AppState, conversation_id: &str) -> Vec<String> {
        conversation_service_v2()
            .get_conversation_prompt_context(state, conversation_id)
            .expect("read conversation")
            .messages
            .iter()
            .filter_map(|message| summary_context_message_kind(message).map(str::to_string))
            .collect()
    }

    #[test]
    fn team_dismiss_member_should_delete_member_conversation_and_return_ok() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let recruited = recruit_member(&state, &leader.id, "李工");
        let display_name = recruited["displayName"].as_str().expect("displayName").to_string();
        let member_id = recruited["conversationId"].as_str().expect("member id").to_string();

        let leader_session_id = format!("{}::{}", leader.agent_id, leader.id);
        let result = test_runtime()
            .block_on(builtin_team_dismiss_member(
                &state,
                &leader_session_id,
                TeamDismissMemberToolArgs {
                    display_name,
                    conversation_id: None,
                },
            ))
            .expect("dismiss member");
        assert_eq!(result["ok"].as_bool(), Some(true));
        assert!(
            conversation_service_v2()
                .get_conversation_meta(&state, &member_id)
                .is_err(),
            "请离后队员会话应已不可读"
        );
    }

    #[test]
    fn team_recruit_should_register_member_without_activation() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        assert_eq!(output["role"].as_str(), Some("李工"));
        assert_eq!(output["displayName"].as_str(), Some("李工-1"));
        assert_eq!(output["agentId"].as_str(), Some("agent-li"));
        let member_id = output["conversationId"].as_str().expect("member id").to_string();

        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert_eq!(leader_meta.team.members.len(), 1);
        assert_eq!(leader_meta.team.next_number, 2);
        let entry = &leader_meta.team.members[0];
        assert_eq!(entry.number, 1, "全队编号从 1 起");
        assert_eq!(entry.display_name, "李工-1");
        assert_eq!(entry.agent_id, "agent-li");
        assert_eq!(entry.name, "李工");
        assert_eq!(entry.status, TEAM_MEMBER_STATUS_ACTIVE);
        assert_eq!(entry.conversation_id, member_id);

        let member_meta = conversation_service_v2()
            .get_conversation_meta(&state, &member_id)
            .expect("member meta");
        assert_eq!(member_meta.conversation_kind.trim(), CONVERSATION_KIND_SIDE_CHAT);
        // 队员会话的标题留给自动标题生成，和主会话同一套：
        // 预填角色名会让可见标题永远非空，自动标题一次都不会跑。
        assert!(
            member_meta.title.trim().is_empty(),
            "队员会话标题应留空交给自动标题：{}",
            member_meta.title
        );
        assert!(
            member_meta.latest_summary_title.is_none(),
            "招募不写任何消息，不该有摘要标题：{:?}",
            member_meta.latest_summary_title
        );
        let membership = member_meta.team.membership.as_ref().expect("membership");
        assert_eq!(membership.number, 1);
        assert_eq!(membership.name, "李工");
        assert_eq!(membership.leader_conversation_id, leader.id);

        // 招募不激活队员：目标会话没有排队事件，也没有助理回复。
        assert!(
            !conversation_has_pending_queue_events(&state, &member_id).expect("member queue"),
            "招募不应给队员排队任何事件"
        );
        // 招募不再往会话里写身份消息：队员身份改为每轮注入的系统提示块。
        assert!(
            member_message_kinds(&state, &member_id).is_empty(),
            "队员会话开局不应有任何摘要 seed 消息：{:?}",
            member_message_kinds(&state, &member_id)
        );
        // 队长行事指引改为每轮注入的规则块，招募回执不再附带第二份文案。
        assert!(
            team_leader_prompt_rule_block(&state, &leader).is_some(),
            "队长应拿到行事规则块"
        );
    }

    #[test]
    fn team_member_display_should_not_double_number_legacy_entry() {
        // 存量的按智能体编号（seq）留下的 display_name 后缀不会和全队 number 相符；
        // 读时必须剥掉再按 number 重拼，不能渲染成「worker #1 #2」双编号。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-legacy-double");
        // 先按新口径招两名，拿到真号 1、2。
        recruit_member(&state, &leader.id, "agent-ext");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        let second_id = second["conversationId"].as_str().expect("second id").to_string();

        // 把第二名落库改回存量形态：display_name 带旧 seq 写法的「 #1」，
        // number=2（全队编号）。渲染时只能出现一次编号，且是 2。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            let member = conversation
                .team
                .members
                .iter_mut()
                .find(|m| m.conversation_id.trim() == second_id.as_str())
                .expect("second entry");
            member.display_name = "worker #1".to_string();
            Ok(())
        })
        .expect("rewrite legacy display_name");

        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        let members = info["members"].as_array().expect("members");
        assert_eq!(members.len(), 2);
        let rendered = members
            .iter()
            .map(|m| m["displayName"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            rendered,
            vec!["worker-1", "worker-2"],
            "存量条目按全队 number 重拼，不再留旧后缀"
        );
        // 库里原值不动，不回写。
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let stored = leader_meta
            .team
            .members
            .iter()
            .find(|member| member.conversation_id.trim() == second_id.as_str())
            .expect("second entry stored");
        assert_eq!(stored.display_name, "worker #1");
    }

    #[test]
    fn team_recruit_should_number_duplicate_persona() {
        // worker是外部智能体：同一支队伍可以招多名，按 seq 编号区分。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-duplicate");

        let first = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(first["displayName"].as_str(), Some("worker-1"), "外部智能体首个也带编号");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(second["displayName"].as_str(), Some("worker-2"));
        let third = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(third["displayName"].as_str(), Some("worker-3"));

        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let entries = leader_meta
            .team
            .members
            .iter()
            .filter(|member| member.name == "worker")
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries.iter().map(|member| member.number).collect::<Vec<_>>(),
            vec![1, 2, 3],
            "全队编号从 1 起递增"
        );
        assert_eq!(
            entries
                .iter()
                .map(|member| member.display_name.as_str())
                .collect::<Vec<_>>(),
            vec!["worker-1", "worker-2", "worker-3"]
        );
        assert_eq!(
            entries.iter().map(|member| member.number).collect::<Vec<_>>(),
            vec![1, 2, 3],
            "内部全队流水号仍各占一个"
        );

        // 改用人格 id 指同一智能体，同样允许再招一名。
        let by_id = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "agent-ext".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect("按人格 id 再招一名");
        assert_eq!(by_id["displayName"].as_str(), Some("worker-4"));
    }

    #[test]
    fn team_recruit_should_allow_duplicate_builtin_persona() {
        // 内置人格也可多名在队：靠全队编号区分，不再一人一席。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-builtin-dup");
        let first = recruit_member(&state, &leader.id, "李工");
        assert_eq!(first["displayName"].as_str(), Some("李工-1"));
        let first_id = first["conversationId"].as_str().expect("first id").to_string();

        let second = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "李工".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect("内置人格招第二名应放行");
        assert_eq!(second["displayName"].as_str(), Some("李工-2"));

        // 改成按人格 id 指同一个内置人格，同样放行。
        let by_id = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "agent-li".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect("按人格 id 招内置人格第三名应放行");
        assert_eq!(by_id["displayName"].as_str(), Some("李工-3"));

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert_eq!(meta.team.members.len(), 3, "三次招募留三条");
        let numbers: Vec<u32> = meta.team.members.iter().map(|m| m.number).collect();
        assert_eq!(numbers, vec![1, 2, 3], "全队编号各占一个、不重复");
        let active_first = meta
            .team
            .members
            .iter()
            .find(|m| m.conversation_id.trim() == first_id.as_str())
            .expect("first entry");
        assert_eq!(active_first.number, 1, "第一名就是 1 号");
    }

    #[test]
    fn team_candidates_should_group_candidates_and_skip_in_roster_names() {
        use serde_json::json;

        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-candidates");
        let mut li = team_test_persona("agent-li", "李工");
        li.summary = "负责接口联调".to_string();
        let mut wang = team_test_persona("agent-wang", "王工");
        wang.summary = "负责界面还原".to_string();
        let mut external = team_test_external_persona("agent-ext", "小码");
        external.summary = "外部执行器".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), li, wang, external, default_user_persona()],
        )
        .expect("write agents");

        let view =
            builtin_team_candidates(&state, &team_session_id(&leader.id)).expect("candidates");
        let internal = view["internal"].as_array().expect("internal group");
        assert!(internal
            .iter()
            .any(|item| item["name"] == json!("李工") && item["duty"] == json!("负责接口联调")));
        assert!(internal
            .iter()
            .any(|item| item["name"] == json!("王工") && item["duty"] == json!("负责界面还原")));
        let external_group = view["external"].as_array().expect("external group");
        assert_eq!(external_group.len(), 1, "外部执行者单独成组：{view}");
        assert_eq!(external_group[0]["name"], json!("小码"));
        assert_eq!(external_group[0]["duty"], json!("外部执行器"));
        // 子智能体（reviewer / explore / worker）只能委托、不能招募，不进可见候选分组。
        for hidden in ["reviewer", "explore", "worker"] {
            assert!(
                !view.to_string().contains(&format!("\"{hidden}\"")),
                "子智能体不应出现在候选分组：{view}"
            );
        }
        assert!(view["inRoster"].as_array().expect("roster").is_empty());

        // 招一名李工后显示名是「李工-1」：与候选名不同，同人格仍可再招，不能按人格名误删。
        recruit_member(&state, &leader.id, "李工");
        let view =
            builtin_team_candidates(&state, &team_session_id(&leader.id)).expect("candidates");
        assert!(
            view["internal"]
                .as_array()
                .expect("internal group")
                .iter()
                .any(|item| item["name"] == json!("李工")),
            "同人格可招多名，显示名对照不应把它判成已入队：{view}"
        );
        assert_eq!(view["inRoster"], json!(["李工-1"]));

        // 无编号的占位显示名与候选同名时，才说明它已在队，候选列表不再重复列出。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            let member = conversation
                .team
                .members
                .iter_mut()
                .find(|member| member.name == "李工")
                .expect("李工名册条目");
            member.number = 0;
            member.display_name = "李工".to_string();
            Ok(())
        })
        .expect("rewrite roster display name");
        let view =
            builtin_team_candidates(&state, &team_session_id(&leader.id)).expect("candidates");
        assert!(
            !view["internal"]
                .as_array()
                .expect("internal group")
                .iter()
                .any(|item| item["name"] == json!("李工")),
            "已在队的显示名不应重复出现在候选列表：{view}"
        );
        assert_eq!(view["inRoster"], json!(["李工"]));

        // 打印真实调用的完整回执，供队长审阅（--nocapture）。
        let receipt = provider_tool_result_from_value("team_candidates", view);
        println!("===== team_candidates =====\n{}", receipt.output);
    }

    #[test]
    fn team_recruit_should_allow_duplicate_external_agent() {
        // 外部智能体不受一人一席限制：同名已有实例时继续招，seq 继续编号。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-ext-dup");
        let first = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(first["displayName"].as_str(), Some("worker-1"));

        let second = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(second["displayName"].as_str(), Some("worker-2"));
        assert_eq!(second["agentId"].as_str(), Some("agent-ext"));
        let second_id = second["conversationId"]
            .as_str()
            .expect("second conversation id")
            .to_string();

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let entry = meta
            .team
            .members
            .iter()
            .find(|member| member.conversation_id.trim() == second_id)
            .expect("第二名外部智能体名册条目");
        assert_eq!(entry.number, 2, "全队编号继续递增");
        assert_eq!(entry.display_name, "worker-2");
        assert_eq!(entry.status.trim(), TEAM_MEMBER_STATUS_ACTIVE);
    }

    #[test]
    fn team_recruit_should_not_reuse_number_after_dismiss() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-number-gap");
        let first = recruit_member(&state, &leader.id, "agent-ext");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(first["displayName"].as_str(), Some("worker-1"));
        assert_eq!(second["displayName"].as_str(), Some("worker-2"));
        let second_id = second["conversationId"].as_str().expect("second id").to_string();

        // 请离中间的 2 号：下一个不补空号，继续往上排。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            let member = conversation
                .team
                .members
                .iter_mut()
                .find(|member| member.number == 2)
                .expect("number 2 member");
            member.status = TEAM_MEMBER_STATUS_DISMISSED.to_string();
            member.dismissed_at = Some(now_iso());
            Ok(())
        })
        .expect("dismiss number 2");
        let next = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(next["displayName"].as_str(), Some("worker-4"), "不补空号");
        let next_number: u32 = next["displayName"]
            .as_str()
            .expect("displayName")
            .rsplit('-')
            .next()
            .expect("suffix")
            .parse()
            .expect("parse number");
        assert_ne!(next_number, 2, "2 号永不复用");

        // 全部离队后重新招募，编号继续往上排，不回 1。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            for member in conversation.team.members.iter_mut() {
                member.status = TEAM_MEMBER_STATUS_DISMISSED.to_string();
                if member.dismissed_at.is_none() {
                    member.dismissed_at = Some(now_iso());
                }
            }
            Ok(())
        })
        .expect("dismiss all");
        let after_all = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(
            after_all["displayName"].as_str(),
            Some("worker-5"),
            "全离队后重新招募继续往上排"
        );

        // 被请离的人留一条带原编号的墓碑，新的人不会冒用它的号。
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let tombstone = leader_meta
            .team
            .members
            .iter()
            .find(|member| member.conversation_id.trim() == second_id.as_str())
            .expect("被请离条目必须留在名册里");
        assert_eq!(tombstone.number, 2);
        assert_eq!(tombstone.status, TEAM_MEMBER_STATUS_DISMISSED);
        // 全部编号唯一，不重复。
        let mut seen = std::collections::HashSet::new();
        for member in &leader_meta.team.members {
            assert!(seen.insert(member.number), "编号重复：{}", member.number);
        }
        assert_eq!(seen, std::collections::HashSet::from([1, 2, 3, 4, 5]));
    }

    #[test]
    fn team_recruit_should_treat_legacy_entry_as_seq_one() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-legacy-entry");
        recruit_member(&state, &leader.id, "agent-ext");
        // 模拟旧数据：名字写成「3 号 · worker」，没有 display_name/agent_id。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            let member = conversation.team.members.first_mut().expect("member entry");
            member.name = "3 号 · worker".to_string();
            member.display_name = String::new();
            member.agent_id = String::new();
            Ok(())
        })
        .expect("rewrite legacy name");

        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info legacy entry");
        assert_eq!(
            info["members"][0]["displayName"].as_str(),
            Some("worker-1"),
            "存量条目按全队编号显示"
        );
        assert_eq!(info["members"][0]["number"].as_u64(), Some(1));
        assert_eq!(info["members"][0]["role"].as_str(), Some("worker"));

        // 旧条目按第 1 个算：再招同一智能体，新的是 #2，而不是和它撞成两个裸名。
        let second = recruit_member(&state, &leader.id, "agent-ext");
        assert_eq!(second["displayName"].as_str(), Some("worker-2"));
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert_eq!(
            leader_meta.team.members[0].name, "3 号 · worker",
            "库里的历史名字保持原样，不做数据迁移"
        );
    }

    #[test]
    fn team_tools_should_disambiguate_duplicate_persona() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-dup-addr");
        let first = recruit_member(&state, &leader.id, "agent-ext");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        let first_id = first["conversationId"].as_str().expect("first id").to_string();
        let second_id = second["conversationId"].as_str().expect("second id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "去查 A");

        // 完整显示名精确投递到第 2 个。
        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                role: "worker-2".to_string(),
                title: "去查 A".to_string(),
                content: "去查 A".to_string(),
                issue,
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("send to numbered member");
        assert_eq!(sent["conversationId"].as_str(), Some(second_id.as_str()));
        assert_eq!(sent["displayName"].as_str(), Some("worker-2"));
        assert_eq!(sent["agentId"].as_str(), Some("agent-ext"));

        // 裸人格名有两名在队队员：判歧义并回候选，不投递。
        let ambiguous = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                role: "worker".to_string(),
                title: "去查 A".to_string(),
                content: "去查 A".to_string(),
                issue,
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect_err("裸人格名遇到两名队员必须判歧义");
        assert!(
            ambiguous.contains(&first_id) && ambiguous.contains(&second_id),
            "歧义要回候选会话：{ambiguous}"
        );

        // 裸编号是全队编号的简写：`#2`/`2` 直接定位 number=2 的在队队员。
        let bare = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                role: "#2".to_string(),
                title: "去查 A".to_string(),
                content: "去查 A".to_string(),
                issue,
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("裸编号应定位到 2 号队员");
        assert_eq!(bare["conversationId"].as_str(), Some(second_id.as_str()));
        assert_eq!(bare["displayName"].as_str(), Some("worker-2"));

        // 编号不在队里时必须拒绝，不静默挑人、不退回按名字猜。
        let missing_number = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                role: "#99".to_string(),
                title: "去查 A".to_string(),
                content: "去查 A".to_string(),
                issue,
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect_err("不存在的编号必须拒绝");
        assert!(missing_number.contains("99 号队员不在当前在队名册中"), "{missing_number}");

        // team_read 走同一个解析器。
        let read = team_read_output(&state, &leader.id, Some("worker-2"), None, None)
            .expect("team read numbered member");
        assert_eq!(read["conversationId"].as_str(), Some(second_id.as_str()));
        let read_err = team_read_output(&state, &leader.id, Some("worker"), None, None)
            .expect_err("team read bare name must be ambiguous");
        assert!(read_err.contains(&second_id), "{read_err}");

        // team_model 也走同一个解析器：歧义在模型解析之前就返回。
        let model_err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("worker".to_string()),
                model_short_id: None,
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect_err("team model bare name must be ambiguous");
        assert!(model_err.contains(&second_id), "{model_err}");

        // team_info 回执带 displayName / agentId / number。
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        let members = info["members"].as_array().expect("members");
        assert_eq!(members[0]["displayName"].as_str(), Some("worker-1"));
        assert_eq!(members[1]["displayName"].as_str(), Some("worker-2"));
        assert_eq!(members[1]["agentId"].as_str(), Some("agent-ext"));
        assert_eq!(members[1]["number"].as_u64(), Some(2));
    }

    #[test]
    fn team_member_display_should_keep_number_after_external_persona_removed() {
        // 外部人格从配置里删掉后，全队编号本来就在条目里，不因此退回裸名。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-ext-removed");
        recruit_member(&state, &leader.id, "agent-ext");
        recruit_member(&state, &leader.id, "agent-ext");
        state_write_agents_cached(
            &state,
            &[
                default_agent(),
                team_test_persona("agent-li", "李工"),
                team_test_persona("agent-wang", "王工"),
                default_user_persona(),
            ],
        )
        .expect("remove external persona");

        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info after persona removal");
        let members = info["members"].as_array().expect("members");
        assert_eq!(
            members[1]["displayName"].as_str(),
            Some("worker-2"),
            "已发出的多实例编号不因人格删除退回裸名"
        );
        assert_eq!(members[0]["displayName"].as_str(), Some("worker-1"));
    }

    #[test]
    fn kanban_roster_should_key_members_by_instance_display_name() {
        // 看板名册以 `team_member_number_roles` 回传的名字做 key：
        // 同 agent 多实例必须拿到各自的 `#N`，不能都叫裸名互相覆盖。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-roster-dup");
        recruit_member(&state, &leader.id, "agent-ext");
        recruit_member(&state, &leader.id, "agent-ext");

        let active = team_member_number_roles(&state, &leader.id, false).expect("kanban roster");
        assert_eq!(
            active,
            vec![(1, "worker-1".to_string()), (2, "worker-2".to_string())],
            "名册回传的必须是实例显示名，裸名在多个实例之间无法区分"
        );
    }

    #[test]
    fn team_report_should_sign_with_instance_display_name() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-instance");
        recruit_member(&state, &leader.id, "agent-ext");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        let member_id = second["conversationId"]
            .as_str()
            .expect("second member id")
            .to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "查完了".to_string(),
                content: "结论 A".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let meta = message.provider_meta.as_ref().expect("provider meta");
        assert_eq!(
            meta.get("teamName").and_then(Value::as_str),
            Some("worker-2"),
            "汇报署名要能分辨同一智能体的第几个实例"
        );
        assert!(
            message_text_content(message).contains("发件人：worker-2"),
            "折叠体正文也要带署名：{}",
            message_text_content(message)
        );
    }

    #[test]
    fn team_failure_notice_should_name_instance() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-failure-instance");
        recruit_member(&state, &leader.id, "agent-ext");
        let second = recruit_member(&state, &leader.id, "agent-ext");
        let member_id = second["conversationId"]
            .as_str()
            .expect("second member id")
            .to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        team_notify_leader_member_failed(&state, &member_id, "模型请求失败");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let title = message
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("teamMailTitle"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(
            title.starts_with("队员「worker-2」请求失败："),
            "失败通知也要能分辨实例：{title}"
        );
        assert!(
            message_text_content(message).contains("发件人：worker-2"),
            "失败通知的折叠体正文也要带署名：{}",
            message_text_content(message)
        );
        let hidden = message
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("失败通知也要挂队员汇报隐藏提醒");
        assert!(
            hidden.contains(&format!(
                "队员 worker-2（{member_id}）的请求已经失败，该队员已停止工作。标题是「{title}」"
            )),
            "失败通知的隐藏提醒首行要写清是谁、失败了、已停止工作：{hidden}"
        );
        assert!(
            hidden.contains("它不会再自己继续下去，下一步完全由你决定")
                && hidden.contains("`update_todo`")
                && hidden.contains("一条消息一项")
                && hidden.contains("不要再用 `team_read` 复读同一封")
                && hidden.contains("用户对这件事的直接指令优先于本提醒。"),
            "失败通知的隐藏提醒要包含已停止、建清单、别复读与优先级四句：{hidden}"
        );
        assert!(
            !hidden.contains("他在等你处理这一步"),
            "已停止的队员不能再写成还在等队长处理：{hidden}"
        );
        assert!(
            !hidden.contains("仍在队内"),
            "失败通知不能说队员还在队内：{hidden}"
        );
        assert!(
            !message_text_content(message).contains("他在等你处理这一步"),
            "提醒只进隐藏提示，不能漏进正文：{}",
            message_text_content(message)
        );
    }

    #[test]
    fn member_failure_notice_should_carry_bound_issue_reminder() {
        // #269：失败通知原来只写「成员已停止」，队长接住信却不知道看板上那个议题
        // 还挂着什么状态，于是忘了改。这条锁住议题编号、标题与当前状态都在提醒里。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-failure-issue");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let issue = seed_issue_assigned_to_first_member(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        team_notify_leader_member_failed(&state, &member_id, "模型请求失败");

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1, "失败通知要投一封给队长");
        let text = message_text_content(&mails[0]);
        assert!(
            !text.contains("请及时更新议题状态"),
            "议题提醒只进隐藏提示，不能漏进正文：{text}"
        );
        let hidden = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("失败通知也要挂队员汇报隐藏提醒");
        assert!(
            hidden.contains("该队员已停止工作"),
            "失败通知要写清队员已停止工作：{hidden}"
        );
        assert!(
            hidden.contains(&format!("#{issue}「改鉴权」"))
                && hidden.contains("`in_progress`")
                && hidden.contains("请及时更新议题状态"),
            "失败通知也要带出绑定议题的编号、标题与当前状态并催更新：{hidden}"
        );
    }

    #[test]
    fn team_recruit_should_reject_leader_own_role() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        // 队长自己就是 Pai：队伍里每个人都要是不同的智能体。
        let own = test_runtime().block_on(builtin_team_recruit(
            &state,
            &team_session_id(&leader.id),
            TeamRecruitToolArgs {
                role: "Pai".to_string(),
                duty: None,
                persona: None,
            },
        ));
        let err = own.expect_err("队长自己的人格不能再招成队员");
        assert!(
            err.contains("当前会话即为「Pai」") && err.contains("不能招募自己"),
            "报错要说明队长本人已经占了这个智能体：{err}"
        );
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert!(leader_meta.team.members.is_empty());
    }

    #[test]
    fn team_recruit_should_accept_persona_id_as_role() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "agent-wang".to_string(),
                    duty: Some("写代码".to_string()),
                    persona: None,
                },
            ))
            .expect("recruit by persona id");
        // 对外一律给角色名，不出现人格 id。
        assert_eq!(output["role"].as_str(), Some("王工"));
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let member_meta = conversation_service_v2()
            .get_conversation_meta(&state, &member_id)
            .expect("member meta");
        assert_eq!(member_meta.agent_id, "agent-wang", "指定人格时队员应使用该人格");
        // 标题不再承载队员名：名字由界面从会话绑定的 agent 取，标题留给自动标题生成。
        assert!(
            member_meta.title.trim().is_empty(),
            "队员会话标题应留空交给自动标题：{}",
            member_meta.title
        );
    }

    #[test]
    fn team_recruit_should_reject_persona_for_existing_agent() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-exists");
        let before = load_agents_inner(&state)
            .expect("agents before")
            .into_iter()
            .find(|agent| agent.name == "李工")
            .expect("李工");
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "李工".to_string(),
                    duty: None,
                    persona: Some("覆盖后的提示词".to_string()),
                },
            ))
            .expect_err("已存在的智能体不许用 persona 覆盖");
        assert!(
            err.contains("已存在") && err.contains("没有创建任何东西"),
            "报错要说明不会覆盖、也没有副作用：{err}"
        );
        let after = load_agents_inner(&state)
            .expect("agents after")
            .into_iter()
            .find(|agent| agent.id == before.id)
            .expect("李工仍在配置里");
        assert_eq!(after.system_prompt, before.system_prompt, "已有智能体一个字都不许改");
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        assert!(info["members"].as_array().expect("members").is_empty());
    }

    #[test]
    fn team_recruit_should_list_similar_candidates_without_creating() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-similar");
        let mut li = team_test_persona("agent-li", "李工");
        li.summary = "负责接口联调。这句不该出现。".to_string();
        let mut wang = team_test_persona("agent-wang", "王工");
        wang.summary = "负责界面还原".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), li, wang, default_user_persona()],
        )
        .expect("write agents");
        let agents_before = load_agents_inner(&state).expect("agents before");

        // 「李公」与「李工」只差一个字：有相近候选时只回名单，不新建、不招募。
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "李公".to_string(),
                    duty: None,
                    persona: Some("不许用来新建".to_string()),
                },
            ))
            .expect_err("相似候选存在时不许新建人格");
        assert!(err.contains("没有精确命中「李公」"), "要写清是哪个输入：{err}");
        assert!(
            err.contains("李工") && err.contains("名字近似"),
            "要标出相似的是谁、怎么个相似法：{err}"
        );
        assert!(err.contains("负责接口联调。"), "相似条目要附职责第一句：{err}");
        assert!(!err.contains("这句不该出现"), "职责只取第一句：{err}");
        assert!(
            err.contains("本次没有创建任何东西，也没有招募队员"),
            "回执要明说没有副作用：{err}"
        );
        let agents_after = load_agents_inner(&state).expect("agents after");
        assert_eq!(
            agents_after.len(),
            agents_before.len(),
            "相似分支不许创建任何人格：{err}"
        );
        assert!(!agents_after.iter().any(|agent| agent.name == "李公"));
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        assert!(info["members"].as_array().expect("members").is_empty());
        println!("===== team_recruit 相似候选回执 =====\n{err}");
    }

    #[test]
    fn team_recruit_similar_list_should_order_by_closeness_and_cap() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-order");
        let mut hong = team_test_persona("agent-hong", "小洪");
        hong.summary = "负责校对。第二句不显示。".to_string();
        let mut hat = team_test_persona("agent-hat", "小红帽工坊");
        hat.summary = "负责排版。第二句也不显示。".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), hong, hat, default_user_persona()],
        )
        .expect("write agents");

        // 差一个字比包含关系更近，必须排在前面。
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "小红".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect_err("相似候选存在时不许新建");
        let close_at = err.find("「小洪」（名字近似").expect("近名候选在前：{err}");
        let contains_at = err
            .find("「小红帽工坊」（包含关系")
            .expect("包含关系要单列：{err}");
        assert!(close_at < contains_at, "更近的候选必须排在前面：{err}");
        assert!(err.contains("负责校对。") && !err.contains("第二句不显示"), "{err}");

        // 超过 5 条时截断，并说明还有多少条没列。
        let mut names = Vec::new();
        for (index, suffix) in ["乙", "丙", "丁", "戊", "己", "庚"].iter().enumerate() {
            names.push(team_test_persona(
                &format!("agent-project-{index}"),
                &format!("项目{suffix}"),
            ));
        }
        let mut agents = vec![default_agent(), default_user_persona()];
        agents.extend(names);
        state_write_agents_cached(&state, &agents).expect("write cap agents");
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "项目甲".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect_err("相似候选存在时不许新建");
        assert_eq!(err.matches("（名字近似").count(), 5, "最多列 5 条：{err}");
        assert!(err.contains("另有 1 条相近候选未列出"), "{err}");
        assert!(!load_agents_inner(&state)
            .expect("agents")
            .iter()
            .any(|agent| agent.name == "项目甲"));
    }

    #[test]
    fn team_recruit_should_create_persona_with_given_prompt() {
        use serde_json::json;

        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-given");
        let output = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "文档整理员".to_string(),
                    duty: Some("需要整理文档时".to_string()),
                    persona: Some("负责整理文档并给出目录。".to_string()),
                },
            ))
            .expect("新建人格并招募");
        let agent_id = output["agentId"].as_str().expect("agent id").to_string();
        let created = load_agents_inner(&state)
            .expect("config agents")
            .into_iter()
            .find(|agent| agent.id == agent_id)
            .expect("配置里能看到新人格");
        assert_eq!(created.name, "文档整理员");
        assert_eq!(
            created.system_prompt,
            "You are 文档整理员, 负责整理文档并给出目录。"
        );
        assert!(
            !created.system_prompt.contains(TEAM_DEFAULT_PERSONA_MD.trim()),
            "给了 persona 就不许再拼默认提示词：{}",
            created.system_prompt
        );
        assert!(
            !created.is_subagent && created.external.is_none(),
            "新建出来必须是一份普通人格"
        );
        let snapshot = load_runtime_organization_snapshot(&state).expect("snapshot");
        let resolved = team_resolve_persona(&snapshot, "文档整理员").expect("新人格可独立解析");
        assert_eq!(resolved.id, agent_id);

        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        let members = info["members"].as_array().expect("members");
        assert!(
            members
                .iter()
                .any(|member| member["agentId"] == json!(agent_id)),
            "新人格要出现在名册里：{info}"
        );
        let receipt = provider_tool_result_from_value("team_info", info);
        println!("===== team_info（team_recruit 新建人格后）=====\n{}", receipt.output);
    }

    #[test]
    fn team_recruit_should_create_persona_with_default_teammate_prompt() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-default");
        let output = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "发布观察员".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect("未给 persona 时用默认通用队员提示词新建");
        let agent_id = output["agentId"].as_str().expect("agent id").to_string();
        let created = load_agents_inner(&state)
            .expect("config agents")
            .into_iter()
            .find(|agent| agent.id == agent_id)
            .expect("配置里能看到新人格");
        assert_eq!(created.name, "发布观察员");
        assert_eq!(
            created.system_prompt,
            format!("You are 发布观察员, {}", TEAM_DEFAULT_PERSONA_MD.trim()),
            "缺省提示词必须来自资源文件，并在落盘前拼上名字"
        );
        assert_eq!(output["displayName"].as_str(), Some("发布观察员-1"));
    }

    #[test]
    fn team_recruit_should_prefix_role_into_persona_prompt() {
        let state = team_test_state();

        let given_leader = persist_team_leader(&state, "conversation-team-persona-prefix-given");
        let given = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&given_leader.id),
                TeamRecruitToolArgs {
                    role: "数据校对员".to_string(),
                    duty: None,
                    persona: Some("擅长核对数据与表格。".to_string()),
                },
            ))
            .expect("给定 persona 应新建成功");
        let given_agent_id = given["agentId"].as_str().expect("agent id").to_string();
        let given_prompt = load_agents_inner(&state)
            .expect("agents")
            .into_iter()
            .find(|agent| agent.id == given_agent_id)
            .expect("给定 persona 的人格")
            .system_prompt;
        assert_eq!(given_prompt, "You are 数据校对员, 擅长核对数据与表格。");
        assert!(given_prompt.starts_with("You are 数据校对员, "), "{given_prompt}");

        let default_leader = persist_team_leader(&state, "conversation-team-persona-prefix-default");
        let default = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&default_leader.id),
                TeamRecruitToolArgs {
                    role: "夜间值守员".to_string(),
                    duty: None,
                    persona: None,
                },
            ))
            .expect("缺省 persona 应新建成功");
        let default_agent_id = default["agentId"].as_str().expect("agent id").to_string();
        let default_prompt = load_agents_inner(&state)
            .expect("agents")
            .into_iter()
            .find(|agent| agent.id == default_agent_id)
            .expect("缺省 persona 的人格")
            .system_prompt;
        assert_eq!(
            default_prompt,
            format!("You are 夜间值守员, {}", TEAM_DEFAULT_PERSONA_MD.trim())
        );
        assert!(default_prompt.starts_with("You are 夜间值守员, "), "{default_prompt}");

        println!(
            "===== 给定 persona 完整文本 =====\n{given_prompt}\n===== 默认 persona 完整文本 =====\n{default_prompt}"
        );
    }

    #[test]
    fn team_recruit_should_roll_back_new_persona_when_recruit_fails() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-persona-rollback");
        TEAM_CREATE_MEMBER_FAIL_ONCE.with(|flag| flag.set(true));
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &team_session_id(&leader.id),
                TeamRecruitToolArgs {
                    role: "回滚角色".to_string(),
                    duty: None,
                    persona: Some("用于验证回滚".to_string()),
                },
            ))
            .expect_err("注入的招募失败必须返回错误");
        assert!(err.contains("已回滚"), "{err}");
        assert!(
            !load_agents_inner(&state)
                .expect("agents")
                .iter()
                .any(|agent| agent.name == "回滚角色"),
            "招募失败后不许留下孤儿人格"
        );
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        assert!(
            info["members"].as_array().expect("members").is_empty(),
            "也不许留下名册条目：{info}"
        );
    }

    #[test]
    fn team_recruit_concurrent_new_personas_should_both_persist() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-recruit-concurrent");
        let session_id = team_session_id(&leader.id);
        let (first, second) = test_runtime().block_on(async {
            tokio::join!(
                builtin_team_recruit(
                    &state,
                    &session_id,
                    TeamRecruitToolArgs {
                        role: "排版校对员".to_string(),
                        duty: Some("并发招募甲".to_string()),
                        persona: Some("负责排版校对。".to_string()),
                    },
                ),
                builtin_team_recruit(
                    &state,
                    &session_id,
                    TeamRecruitToolArgs {
                        role: "安保巡检员".to_string(),
                        duty: Some("并发招募乙".to_string()),
                        persona: Some("负责安保巡检。".to_string()),
                    },
                )
            )
        });
        let first = first.expect("并发招募甲应成功");
        let second = second.expect("并发招募乙应成功");
        let first_id = first["agentId"].as_str().expect("agent id 甲").to_string();
        let second_id = second["agentId"].as_str().expect("agent id 乙").to_string();
        assert_ne!(first_id, second_id);

        let agents = load_agents_inner(&state).expect("agents");
        for (agent_id, name) in [(&first_id, "排版校对员"), (&second_id, "安保巡检员")] {
            assert!(
                agents
                    .iter()
                    .any(|agent| agent.id == *agent_id && agent.name == name),
                "并发新建的人格不能互相覆盖丢失：{agent_id} {name}"
            );
        }
        let info = builtin_team_info(
            &state,
            &session_id,
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        let members = info["members"].as_array().expect("members");
        assert_eq!(members.len(), 2, "两名队员都要在名册里：{info}");
        assert!(
            members
                .iter()
                .any(|member| member["agentId"] == serde_json::json!(first_id)),
            "甲队员要在名册里：{info}"
        );
        assert!(
            members
                .iter()
                .any(|member| member["agentId"] == serde_json::json!(second_id)),
            "乙队员要在名册里：{info}"
        );
    }

    #[test]
    fn team_recruit_rollback_should_only_remove_own_persona() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-recruit-rollback-owned");
        let session_id = team_session_id(&leader.id);
        let kept = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &session_id,
                TeamRecruitToolArgs {
                    role: "排版校对员".to_string(),
                    duty: None,
                    persona: Some("先建好并保留。".to_string()),
                },
            ))
            .expect("先建的人格应成功");
        let kept_id = kept["agentId"].as_str().expect("kept agent id").to_string();

        TEAM_CREATE_MEMBER_FAIL_ONCE.with(|flag| flag.set(true));
        let err = test_runtime()
            .block_on(builtin_team_recruit(
                &state,
                &session_id,
                TeamRecruitToolArgs {
                    role: "安保巡检员".to_string(),
                    duty: None,
                    persona: Some("建完招募失败。".to_string()),
                },
            ))
            .expect_err("注入的招募失败必须返回错误");
        assert!(err.contains("已回滚"), "{err}");

        let agents = load_agents_inner(&state).expect("agents");
        assert!(
            agents
                .iter()
                .any(|agent| agent.id == kept_id && agent.name == "排版校对员"),
            "回滚不许删掉别的人格：{agents:?}"
        );
        assert!(
            !agents.iter().any(|agent| agent.name == "安保巡检员"),
            "回滚要删掉自己新建的人格：{agents:?}"
        );
        let info = builtin_team_info(
            &state,
            &session_id,
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        let members = info["members"].as_array().expect("members");
        assert_eq!(members.len(), 1, "只保留先前成功招募的队员：{info}");
        assert!(
            members
                .iter()
                .any(|member| member["agentId"] == serde_json::json!(kept_id)),
            "先前的队员仍在名册里：{info}"
        );
    }

    #[test]
    fn team_send_should_list_roster_when_role_misspelled() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "team-leader-role-typo");
        recruit_member(&state, &leader.id, "李工");
        flush_pending_persists_blocking(&state).expect("flush team conversations");

        let roster =
            team_leader_meta_for_roster(&state, &team_session_id(&leader.id)).expect("roster");
        let persona_names = TeamPersonaNames::load(&state);
        let err = team_find_active_member_by_role(
            &state,
            &roster.team,
            &persona_names,
            "李公",
            None,
        )
        .expect_err("错名必须拒绝");
        // 队员就那么几个，直接列名册，不该叫调用方再查一次。
        assert!(err.contains("名册上只有"), "错名要把名册摆出来：{err}");
        assert!(err.contains("李工"), "{err}");
    }

    #[test]
    fn team_info_should_switch_between_active_and_history() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        recruit_member(&state, &leader.id, "李工");
        // 队长的请离入口已移除，这里直接落库把名册那一条置为已离队，
        // 只用来验证 team_info 的「当前 / 历史」切换。
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            let member = conversation.team.members.first_mut().expect("member entry");
            member.status = TEAM_MEMBER_STATUS_DISMISSED.to_string();
            member.dismissed_at = Some(now_iso());
            Ok(())
        })
        .expect("mark member dismissed");

        let active = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info active");
        assert_eq!(active["members"].as_array().map(Vec::len), Some(0));

        let history = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs {
                scope: Some("history".to_string()),
            },
        )
        .expect("team info history");
        let members = history["members"].as_array().expect("members");
        assert_eq!(members.len(), 1);
        assert_eq!(members[0]["role"].as_str(), Some("李工"));
        assert_eq!(members[0]["status"].as_str(), Some(TEAM_MEMBER_STATUS_DISMISSED));
        // 编号仍留在库里当主键且不回收：请离后下一个队员拿 2 号，但对外只给角色。
        let next = recruit_member(&state, &leader.id, "王工");
        assert_eq!(next["role"].as_str(), Some("王工"));
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let wang = leader_meta
            .team
            .members
            .iter()
            .find(|member| member.name == "王工")
            .expect("wang entry");
        assert_eq!(wang.number, 2, "内部编号照旧不回收");
    }

    #[test]
    fn team_info_should_report_member_state() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();

        let idle = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info idle");
        assert_eq!(idle["members"][0]["state"].as_str(), Some("idle"));

        // 上一轮失败：名册报 error，并带上失败原因。
        set_conversation_list_activity_mark(
            &state,
            &member_id,
            ConversationListActivityMark {
                activity: "failed".to_string(),
                failed_message: Some("模型请求失败".to_string()),
                completed_at: None,
            },
        );
        let failed = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info failed");
        assert_eq!(failed["members"][0]["state"].as_str(), Some("error"));
        assert_eq!(
            failed["members"][0]["stateDetail"].as_str(),
            Some("模型请求失败")
        );

        // 正在跑：忙碌压过报错，detail 说明在做什么。
        set_conversation_runtime_state(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("set runtime state");
        let busy = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info busy");
        assert_eq!(busy["members"][0]["state"].as_str(), Some("busy"));
        assert_eq!(
            busy["members"][0]["stateDetail"].as_str(),
            Some("正在生成回复")
        );
    }

    #[test]
    fn team_info_should_close_roster_entry_of_deleted_member_conversation() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();

        conversation_service_v2()
            .delete_conversation(&state, &member_id)
            .expect("delete member conversation");

        // 名册挂在队长会话上，删会话不会自己收口；查名册时核对一次并收口。
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info after delete");
        assert_eq!(info["members"].as_array().map(Vec::len), Some(0));
        let closed = info["closedMissingMembers"]
            .as_array()
            .expect("closed missing members");
        assert_eq!(closed.len(), 1, "失效队员要能被看见");
        assert_eq!(
            closed[0]["role"].as_str(),
            Some("李工-1"),
            "收口名单同样带全队编号，原来是几号还是几号"
        );

        // 历史名册里那条转成已请离，编号保留。
        let history = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs {
                scope: Some("history".to_string()),
            },
        )
        .expect("team info history");
        let member = history["members"]
            .as_array()
            .expect("members")
            .iter()
            .find(|member| member["role"].as_str() == Some("李工"))
            .expect("roster entry");
        assert_eq!(
            member["status"].as_str(),
            Some(TEAM_MEMBER_STATUS_DISMISSED),
            "会话已删的在队条目要收口成已请离"
        );
        // 请离时间不再进回执（人不关心），但收口时必须落库。
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let closed_member = leader_meta
            .team
            .members
            .iter()
            .find(|entry| entry.status.trim() == TEAM_MEMBER_STATUS_DISMISSED)
            .expect("closed member entry");
        assert!(closed_member.dismissed_at.is_some(), "收口时要记下请离时间");
    }

    #[test]
    fn team_info_should_strip_legacy_member_number_prefix() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-legacy-name");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();

        // 模拟旧数据：编号写进了名字，对应的队员人格后来也被删掉了。
        state_update_conversation_metadata_cached(&state, &member_id, |conversation| {
            conversation.agent_id = "agent-ghost".to_string();
            Ok(())
        })
        .expect("rewrite member persona");
        state_update_conversation_metadata_cached(&state, &leader.id, |conversation| {
            if let Some(member) = conversation.team.members.iter_mut().find(|member| member.number == 1) {
                member.name = "3 号 · 欧科塔维亚".to_string();
                member.display_name = String::new();
                member.agent_id = String::new();
            }
            Ok(())
        })
        .expect("rewrite legacy name");

        // 对外只给角色名：编号前缀在显示层剥掉，库里原值不动。
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info legacy name");
        assert_eq!(info["members"][0]["role"].as_str(), Some("欧科塔维亚"));
        assert_eq!(info["members"][0]["displayName"].as_str(), Some("欧科塔维亚-1"));
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert_eq!(
            leader_meta.team.members[0].name, "3 号 · 欧科塔维亚",
            "库里的历史名字保持原样，不做数据迁移"
        );
    }

    #[test]
    fn team_send_should_enqueue_team_message_with_chosen_mode() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "去查 A");
        // 队员正忙：消息应进队列而不是被直接投送，便于断言投递形态。
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "去查 A".to_string(),
                content: "去查 A".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("team send");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        let event = slot.pending_queue.back().expect("queued event");
        assert_eq!(event.queue_mode, ChatQueueMode::Guided);
        // 队伍消息的来源是队伍本身，不是系统事件：身份取发信的那个队友。
        assert!(matches!(event.source, ChatEventSource::Team));
        assert!(event.activate_assistant);
        let text = message_text_content(&event.messages[0]);
        assert!(text.contains("去查 A"), "消息正文应带上队长交代的内容：{text}");
        assert_eq!(
            event.messages[0]
                .provider_meta
                .as_ref()
                .and_then(|meta| meta.get("messageKind"))
                .and_then(Value::as_str),
            Some("team_message")
        );
    }

    #[test]
    fn team_report_should_enqueue_message_to_leader() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        // 队长正忙：汇报应进队列。
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "查完了".to_string(),
                content: "查完了".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let event = slot.pending_queue.back().expect("queued event");
        // 默认走引导：不指定 mode 时应立即插入改道，而不是排队等收口。
        assert_eq!(event.queue_mode, ChatQueueMode::Guided);
        let text = message_text_content(&event.messages[0]);
        // 发信人由 speaker_agent_id 与 provider_meta.teamName 承载，正文不再重复署名。
        assert!(!text.contains("说："), "正文不该再带署名前缀：{text}");
        assert!(text.contains("查完了"));
    }

    #[test]
    fn team_member_failure_should_enqueue_guided_message_to_leader() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        // 队长正忙：失败回执进队列，形态必须是引导。
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        team_notify_leader_member_failed(&state, &member_id, "HTTP 401：鉴权失败");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let event = slot.pending_queue.back().expect("queued event");
        // 队员这一轮已经挂了，队长此刻就该知道；排队会等到本轮收口之后才被消费。
        assert_eq!(event.queue_mode, ChatQueueMode::Guided);
        assert!(event.activate_assistant);
        let text = message_text_content(&event.messages[0]);
        assert!(text.contains("请求失败"), "标题应说清是队员失败：{text}");
        assert!(text.contains("HTTP 401"), "回执正文应保留原始报错：{text}");
    }

    #[test]
    fn team_send_mail_should_carry_title() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: " 改鉴权 ".to_string(),
                content: "改成 session 表".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("team send");

        {
            let slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = slots.get(&member_id).expect("member slot");
            let message = &slot.pending_queue.back().expect("queued event").messages[0];
            let meta = message.provider_meta.as_ref().expect("provider meta");
            assert_eq!(meta.get("teamMailTitle").and_then(Value::as_str), Some("改鉴权"));
            let text = message_text_content(message);
            assert!(
                text.starts_with("<details>\n<summary>改鉴权</summary>"),
                "标题要进折叠块的 summary，模型侧也读得到：{text}"
            );
        }
    }

    #[test]
    fn team_report_mail_should_carry_title() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-persona");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "查完了".to_string(),
                content: "结论 A".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");

        {
            let slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = slots.get(&leader.id).expect("leader slot");
            let message = &slot.pending_queue.back().expect("queued event").messages[0];
            let meta = message.provider_meta.as_ref().expect("provider meta");
            assert_eq!(meta.get("teamMailTitle").and_then(Value::as_str), Some("查完了"));
            let text = message_text_content(message);
            assert!(
                text.starts_with("<details>\n<summary>查完了</summary>"),
                "标题要进折叠块的 summary，模型侧也读得到：{text}"
            );
        }
    }

    #[test]
    fn team_report_should_put_member_report_reminder_into_hidden_prompt_only() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-reminder");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "查完了".to_string(),
                content: "结论 A".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");

        {
            let slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = slots.get(&leader.id).expect("leader slot");
            let message = &slot.pending_queue.back().expect("queued event").messages[0];
            let text = message_text_content(message);
            assert!(
                !text.contains("[系统提醒]"),
                "提醒只给模型看，不能进正文，前端展开就能读到：{text}"
            );
            assert!(text.contains("结论 A"), "队员原文要原样保留：{text}");
            let meta = message.provider_meta.as_ref().expect("provider meta");
            let expected_hidden = format!(
                "[系统提醒] 队员 李工-1（{member_id}）刚发来汇报，标题是「查完了」。这个队员已经完成工作 / 交回了阶段结论，但它仍在队内、没有退出，随时可以继续用 `team_send` 给它派活。\n\
                 他在等你处理这一步，不是给你参考。\n\
                 请先用 `update_todo` 把所有还没回应的队员消息建成清单，一条消息一项，逐个回应、回应完逐项勾掉，不要几条合并成一句概括就算回应完了；再看用户此刻的话，用户的问题若与清单里某条相关，合并协调处理。\n\
                 该队员未绑定议题，没有议题状态需要更新。\n\
                 内容就在这条消息里，不要再用 `team_read` 复读同一封。\n\
                 用户对这件事的直接指令优先于本提醒。"
            );
            assert_eq!(
                meta.get("hiddenPromptText").and_then(Value::as_str),
                Some(expected_hidden.as_str()),
                "主动汇报要明说队员仍在队内、可继续派活，且不能混进已停止的措辞"
            );
            assert!(
                !expected_hidden.contains("已停止工作"),
                "主动汇报来自还在队内的队员，不能写成已停止：{expected_hidden}"
            );
        }
    }

    #[test]
    fn team_member_reminder_should_diff_on_whether_member_is_still_working() {
        // 差分口径是「队员此刻还在不在工作」，不是「这封信算不算完成」：
        // 还在队内的明说可以继续 `team_send` 派活；已停止（自动转发 / 请求失败）
        // 必须先讲清它不会再自己继续，下一步由队长决定。
        let alive_report = team_member_report_hidden_prompt(
            "李工-1",
            "conv-member",
            "查完了",
            &TeamReportPromptKind::Completed(None, false),
            None,
        );
        let alive_question = team_member_report_hidden_prompt(
            "李工-1",
            "conv-member",
            "卡在这了",
            &TeamReportPromptKind::Question,
            None,
        );
        let forwarded = team_member_report_hidden_prompt(
            "李工-1",
            "conv-member",
            "查完了",
            &TeamReportPromptKind::ForwardedStop(None, false),
            None,
        );
        let failed = team_member_report_hidden_prompt(
            "李工-1",
            "conv-member",
            "请求失败",
            &TeamReportPromptKind::Failed(None, false),
            None,
        );

        for alive in [&alive_report, &alive_question] {
            assert!(alive.contains("仍在队内"), "还在工作的队员要明说仍在队内：{alive}");
            assert!(
                alive.contains("`team_send`"),
                "还在工作的队员要说明可以继续派活：{alive}"
            );
            assert!(
                alive.contains("他在等你处理这一步，不是给你参考。"),
                "还在工作的队员保留原有等待措辞：{alive}"
            );
            assert!(
                !alive.contains("已停止工作"),
                "还在工作的队员不能说成已停止：{alive}"
            );
        }
        assert!(
            forwarded.contains("本消息是队员 李工-1（conv-member）的自动转发，该队员已停止工作。"),
            "停下兜底转发首行必须显式写明自动转发与已停止工作：{forwarded}"
        );
        for stopped in [&forwarded, &failed] {
            assert!(
                stopped.contains("已停止工作"),
                "已停止的队员要点明已停止工作：{stopped}"
            );
            assert!(
                stopped.contains("它不会再自己继续下去，下一步完全由你决定"),
                "已停止的队员要说清不会自己继续、下一步由队长定：{stopped}"
            );
            assert!(
                !stopped.contains("他在等你处理这一步"),
                "已停止的队员不能再写成还在等队长处理：{stopped}"
            );
            assert!(
                !stopped.contains("仍在队内"),
                "已停止的队员不能说还在队内：{stopped}"
            );
        }
        assert!(
            failed.contains("队员 李工-1（conv-member）的请求已经失败，该队员已停止工作。"),
            "失败通知要写明请求失败且队员已停止工作：{failed}"
        );
        // 没绑议题时把话说全，不拼空编号：三档共用同一段格式化，这条对三档一起生效。
        for unbound in [&alive_report, &forwarded, &failed] {
            assert!(
                unbound.contains("该队员未绑定议题，没有议题状态需要更新。"),
                "没绑议题要直说没有议题要更新：{unbound}"
            );
            assert!(
                !unbound.contains("绑定的议题是 #"),
                "没绑议题不能拼出空编号：{unbound}"
            );
            assert!(
                !unbound.contains("请及时更新议题状态"),
                "没绑议题不该催更新议题：{unbound}"
            );
        }
    }

    /// 把一条议题指派给在队队员（`member:<显示名>`），返回议题编号。
    fn seed_issue_assigned_to_first_member(
        state: &AppState,
        leader_id: &str,
        title: &str,
    ) -> u32 {
        let issue = seed_kanban_issue(state, leader_id, title);
        let mut assign =
            kanban_upsert_request(Some(title), Some(issue), Some("in_progress"));
        assign.issues[0].assignee = Some("member:李工-1".to_string());
        kanban::builtin_kanban_upsert(state, &team_session_id(leader_id), assign)
            .expect("把议题指派给队员");
        issue
    }

    #[test]
    fn team_report_intent_question_should_not_carry_issue_reminder() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-question");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_issue_assigned_to_first_member(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "要你定个改法".to_string(),
                content: "卡在 A 和 B 之间".to_string(),
                intent: TeamReportIntent::Question,
            },
        )
        .expect("team question");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let text = message_text_content(message);
        assert!(text.contains("卡在 A 和 B 之间"), "提问原文要原样保留：{text}");
        assert!(
            !text.contains("[系统提醒]") && !text.contains("请及时更新议题状态"),
            "隐藏提醒不能进正文（界面渲染的就是正文）：{text}"
        );
        let hidden = message
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("提问也要挂处理提醒，只是不催议题");
        assert!(
            hidden.contains("刚发来提问") && hidden.contains("被卡住了，等你定夺"),
            "提问首行要说清是来问的、等定夺：{hidden}"
        );
        assert!(
            !hidden.contains("已经完成工作"),
            "提问没干完，不能谎报已完成：{hidden}"
        );
        assert!(
            !hidden.contains("请及时更新议题状态")
                && !hidden.contains("绑定的议题是")
                && !hidden.contains(&format!("#{issue}「")),
            "即使队员名下绑着议题，提问也不催更新议题：{hidden}"
        );
    }

    #[test]
    fn team_report_without_intent_should_default_to_report_with_bound_issue() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-default-intent");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_issue_assigned_to_first_member(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        // 不带 intent 的老调用：反序列化缺省成 report，行为与显式汇报一致。
        let args: TeamReportToolArgs = serde_json::from_value(serde_json::json!({
            "title": "改完了",
            "content": "结论 B"
        }))
        .expect("缺省 intent 应能反序列化");
        assert_eq!(args.intent, TeamReportIntent::Report, "缺省必须是汇报");

        builtin_team_report(&state, &team_session_id(&member_id), args).expect("team report");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let text = message_text_content(message);
        assert!(text.contains("结论 B"), "汇报原文要原样保留：{text}");
        assert!(
            !text.contains("[系统提醒]") && !text.contains("请及时更新议题状态"),
            "议题提醒只进隐藏提示、不能进界面正文：{text}"
        );
        let hidden = message
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("汇报要挂隐藏提醒");
        assert!(
            hidden.contains("刚发来汇报")
                && hidden.contains("已经完成工作 / 交回了阶段结论"),
            "汇报首行要说清已完成：{hidden}"
        );
        assert!(
            hidden.contains(&format!("#{issue}「改鉴权」"))
                && hidden.contains("`in_review`")
                && hidden.contains("已随这次汇报自动置为"),
            "汇报已把绑定议题推到待审，提醒要照实说并带上标题，不能再催队长去更新状态：{hidden}"
        );
    }

    /// 读某队员当前绑定在办议题的状态（看板同源口径）。
    fn read_bound_issue_status(state: &AppState, leader_id: &str, member_number: u32) -> Option<String> {
        crate::kanban::KanbanSession::new()
            .active_issue_for_member(state, leader_id, member_number)
            .map(|issue| issue.status)
    }

    #[test]
    fn team_report_should_move_bound_issue_status_by_intent() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-issue-status");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_issue_assigned_to_first_member(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        let reported = builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "改完了".to_string(),
                content: "结论 C".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");
        assert_eq!(
            read_bound_issue_status(&state, &leader.id, 1).as_deref(),
            Some("in_review"),
            "汇报要把绑定议题置为待审"
        );
        assert_eq!(
            reported["issueStatusText"],
            serde_json::json!(format!("议题 #{issue} 已置为「待审」")),
            "回执要说明议题变成了什么状态：{reported}"
        );

        let asked = builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "卡住了".to_string(),
                content: "缺一个口径".to_string(),
                intent: TeamReportIntent::Question,
            },
        )
        .expect("team question");
        assert_eq!(
            read_bound_issue_status(&state, &leader.id, 1).as_deref(),
            Some("discussing"),
            "提问要把绑定议题退回待议"
        );
        assert_eq!(
            asked["issueStatusText"],
            serde_json::json!(format!("议题 #{issue} 已置为「待议」")),
            "回执要说明议题变成了什么状态：{asked}"
        );
    }

    #[test]
    fn submit_discussion_should_deliver_conclusion_to_parent_with_issue_refs() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-parent");
        let discussion_id = persist_user_side_chat(&state, &leader.id, "discussion-main");
        let issue = seed_kanban_issue(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        let output = builtin_submit_discussion(
            &state,
            &team_session_id(&discussion_id),
            SubmitDiscussionToolArgs {
                conclusion: "建议保留普通队列：提醒只落历史不激活。未验证空闲会话解除后能否自启。"
                    .to_string(),
                issue_numbers: vec![issue],
            },
        )
        .expect("submit discussion");
        assert_eq!(
            output["parentConversationId"],
            serde_json::json!(leader.id),
            "结论必须落到父会话：{output}"
        );
        assert_eq!(
            output["issueNumbers"],
            serde_json::json!([issue]),
            "回执要带实际提交的议题编号：{output}"
        );
        assert!(
            output.get("conclusion").is_none(),
            "回执不回显结论正文：{output}"
        );

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let text = message_text_content(message);
        assert!(
            text.contains("建议保留普通队列"),
            "结论原文要送到主会话：{text}"
        );
        assert!(
            text.contains(&format!("#{issue}「改鉴权」")),
            "正文要标注涉及议题的编号与标题：{text}"
        );
        let meta = message.provider_meta.as_ref().expect("provider meta");
        assert_eq!(
            meta.get("discussionResult"),
            Some(&serde_json::json!(true)),
            "主会话侧要能认出这是讨论结论：{meta:?}"
        );
        let hidden = meta
            .get("hiddenPromptText")
            .and_then(Value::as_str)
            .expect("讨论结论要给主会话挂隐藏提醒");
        assert!(
            hidden.contains("由主会话决定"),
            "隐藏提醒要说清采纳与改议题由主会话定：{hidden}"
        );
    }

    #[test]
    fn submit_discussion_should_reject_non_discussion_unknown_issue_and_blank() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-reject");
        let discussion_id =
            persist_user_side_chat(&state, &leader.id, "discussion-reject-main");

        // 主会话自己不是讨论会话：没有可提交到的主会话。
        let err = builtin_submit_discussion(
            &state,
            &team_session_id(&leader.id),
            SubmitDiscussionToolArgs {
                conclusion: "结论".to_string(),
                issue_numbers: Vec::new(),
            },
        )
        .expect_err("主会话不该能提交讨论结论");
        assert!(
            err.contains("不是讨论会话") && err.contains("submit_discussion"),
            "拒绝要说清身份不对并给出路：{err}"
        );

        // 不存在的议题编号整单拒绝，不静默丢关联。
        let err = builtin_submit_discussion(
            &state,
            &team_session_id(&discussion_id),
            SubmitDiscussionToolArgs {
                conclusion: "结论".to_string(),
                issue_numbers: vec![999],
            },
        )
        .expect_err("不存在的议题编号不该放行");
        assert!(
            err.contains("#999") && err.contains("不存在") && err.contains("只提交结论"),
            "拒绝要带具体编号与恢复动作：{err}"
        );

        // 空结论拒绝。
        let err = builtin_submit_discussion(
            &state,
            &team_session_id(&discussion_id),
            SubmitDiscussionToolArgs {
                conclusion: "   ".to_string(),
                issue_numbers: Vec::new(),
            },
        )
        .expect_err("空结论不该放行");
        assert!(err.contains("不能为空"), "空结论要明说：{err}");
    }

    #[test]
    fn submit_discussion_should_mount_only_in_plain_discussion() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-mount-leader");
        let discussion_id =
            persist_user_side_chat(&state, &leader.id, "discussion-mount-main");

        let mounted_in_discussion =
            mounted_all_tools(&team_assembly(&state, &team_session_id(&discussion_id)));
        assert!(
            mounted_in_discussion
                .iter()
                .any(|name| name == "submit_discussion"),
            "普通讨论会话应挂 submit_discussion：{mounted_in_discussion:?}"
        );

        let mounted_in_leader =
            mounted_all_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        assert!(
            !mounted_in_leader
                .iter()
                .any(|name| name == "submit_discussion"),
            "主会话不该挂 submit_discussion：{mounted_in_leader:?}"
        );

        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let mounted_in_member =
            mounted_all_tools(&team_assembly(&state, &team_session_id(&member_id)));
        assert!(
            !mounted_in_member
                .iter()
                .any(|name| name == "submit_discussion"),
            "队员会话不该挂 submit_discussion（有 team_report）：{mounted_in_member:?}"
        );
    }

    #[test]
    fn discussion_prompt_should_match_leader_without_discussion_block() {
        // 红豆口径：讨论会话不许有独立系统提示词块（破坏共享前缀缓存）。
        // 证明方式：与主会话同口径构建快照，逐字比对——环境提示（interface 所在层）
        // 完全相等；核心提示在仅扣除主会话既有的队长身份块后完全相等，且不含任何
        // 讨论专属文案。讨论说明只写在既有本地 interface 文件里，两边共用同一份。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-prompt-leader");
        let discussion_id =
            persist_user_side_chat(&state, &leader.id, "discussion-prompt-main");
        let now = now_iso();
        let mut discussion = test_chat_conversation(&discussion_id, "active", &now);
        discussion.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        discussion.parent_conversation_id = Some(leader.id.clone());

        let agent = default_agent();
        let agents = vec![agent.clone()];
        let build = |conversation: &Conversation| {
            conversation_prompt_service().build_prompt_snapshot(
                Some(&state),
                "chat",
                conversation,
                &agent,
                &agents,
                "zh-CN",
                None,
                "固定系统提示词",
                None,
                None,
                &[],
                None,
            )
        };
        let leader_snapshot = build(&leader);
        let discussion_snapshot = build(&discussion);

        assert!(
            !discussion_snapshot.core_prompt.contains("discussion rule")
                && !discussion_snapshot.core_prompt.contains("你在讨论会话里的身份"),
            "讨论会话核心提示不许有独立讨论块：{}",
            discussion_snapshot.core_prompt
        );
        // 无新增证明：讨论会话核心提示的每一行都已在主会话核心提示中出现过——
        // 它没有引入任何主会话没有的独有文字（独立块会被这一条抓住）。
        // 反向差异只允许是主会话专属内容（队长身份块、仅主会话工具规则），
        // 那些是既有本地主会话的配置，不是讨论会话加的。
        let leader_lines = leader_snapshot
            .core_prompt
            .lines()
            .collect::<std::collections::HashSet<_>>();
        let extra_lines = discussion_snapshot
            .core_prompt
            .lines()
            .filter(|line| !line.trim().is_empty() && !leader_lines.contains(line))
            .collect::<Vec<_>>();
        assert!(
            extra_lines.is_empty(),
            "讨论会话核心提示不许有主会话没有的独有行：{extra_lines:?}"
        );
    }

    #[test]
    fn secretary_discussion_should_not_mount_submit_and_has_no_discussion_block() {
        let state = team_test_state();
        let now = now_iso();
        let mut remote_parent =
            test_chat_conversation("conversation-secretary-parent", "active", &now);
        remote_parent.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        state_schedule_conversation_persist(&state, &remote_parent).expect("persist remote parent");
        flush_pending_persists_blocking(&state).expect("flush remote parent");
        let discussion_id =
            persist_user_side_chat(&state, &remote_parent.id, "discussion-secretary-main");

        assert!(
            discussion_parent_for_session(&state, &team_session_id(&discussion_id)).is_none(),
            "父为远程联系人的秘书讨论不该有可提交的主会话"
        );
        let mounted = mounted_all_tools(&team_assembly(&state, &team_session_id(&discussion_id)));
        assert!(
            !mounted.iter().any(|name| name == "submit_discussion"),
            "秘书讨论不该挂 submit_discussion：{mounted:?}"
        );
        assert!(
            !mounted.iter().any(|name| name == "kanban_list"),
            "秘书讨论不该挂 kanban_list：{mounted:?}"
        );

        let mut discussion = test_chat_conversation(&discussion_id, "active", &now);
        discussion.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        discussion.parent_conversation_id = Some(remote_parent.id.clone());
        let agent = default_agent();
        let snapshot = conversation_prompt_service().build_prompt_snapshot(
            Some(&state),
            "chat",
            &discussion,
            &agent,
            &[agent.clone()],
            "zh-CN",
            None,
            "固定系统提示词",
            None,
            None,
            &[],
            None,
        );
        assert!(
            !snapshot.core_prompt.contains("discussion rule")
                && !snapshot.core_prompt.contains("你在讨论会话里的身份"),
            "秘书讨论不该有讨论块：{}",
            snapshot.core_prompt
        );
    }

    #[test]
    fn archived_parent_should_disable_discussion_submit_and_kanban() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-archived-leader");
        let discussion_id =
            persist_user_side_chat(&state, &leader.id, "discussion-archived-main");

        let now = now_iso();
        let mut archived = test_chat_conversation(&leader.id, "active", &now);
        archived.archived_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &archived).expect("archive leader");
        flush_pending_persists_blocking(&state).expect("flush archive");

        assert!(
            discussion_parent_for_session(&state, &team_session_id(&discussion_id)).is_none(),
            "父会话已归档时讨论不该再有可提交的主会话"
        );
        let mounted = mounted_all_tools(&team_assembly(&state, &team_session_id(&discussion_id)));
        assert!(
            !mounted.iter().any(|name| name == "submit_discussion"),
            "父归档后不该挂 submit_discussion：{mounted:?}"
        );
        let err = builtin_submit_discussion(
            &state,
            &team_session_id(&discussion_id),
            SubmitDiscussionToolArgs {
                conclusion: "结论".to_string(),
                issue_numbers: Vec::new(),
            },
        )
        .expect_err("父归档后提交必须失败，不许报假成功");
        assert!(err.contains("不是讨论会话"), "失败要说清无可提交主会话：{err}");
        assert!(
            kanban::builtin_kanban_list(
                &state,
                &team_session_id(&discussion_id),
                kanban_list_request("discussing"),
            )
            .is_err(),
            "父归档后讨论会话不该能用父看板"
        );
    }

    #[test]
    fn discussion_creation_should_insert_system_notice_only_in_discussion_history() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-discussion-notice-leader");
        let output = create_side_chat_conversation_blocking(
            CreateSideChatConversationInput {
                parent_conversation_id: leader.id.clone(),
                with_context: Some(false),
            },
            &state,
        )
        .expect("create discussion");
        flush_pending_persists_blocking(&state).expect("flush discussion");

        let discussion = state_read_conversation_cached(&state, &output.conversation_id)
            .expect("read discussion history");
        let notices = discussion
            .messages
            .iter()
            .filter(|message| {
                message_text_content(message).contains("这个会话主要用于讨论与查证")
            })
            .collect::<Vec<_>>();
        assert_eq!(notices.len(), 1, "讨论会话历史应恰有一条开局系统消息：{:?}", discussion.messages.iter().map(message_text_content).collect::<Vec<_>>());
        assert_eq!(notices[0].role, "system", "开局消息角色必须是 System");
        assert_eq!(
            notices[0].speaker_agent_id.as_deref(),
            Some(SYSTEM_PERSONA_ID),
            "开局消息必须由系统人格署名"
        );
        assert!(
            message_text_content(notices[0]).contains("议题工具能用，任何议题都能改"),
            "开局消息要写明议题工具可用：{}",
            message_text_content(notices[0])
        );

        let leader_cached =
            state_read_conversation_cached(&state, &leader.id).expect("read leader history");
        assert!(
            !leader_cached
                .messages
                .iter()
                .any(|message| message_text_content(message).contains("讨论与查证")),
            "主会话历史不该有这条消息"
        );

        let member = recruit_member(&state, &leader.id, "李工");
        let member_id = member["conversationId"].as_str().expect("member id").to_string();
        flush_pending_persists_blocking(&state).expect("flush member");
        let member_cached =
            state_read_conversation_cached(&state, &member_id).expect("read member history");
        assert!(
            !member_cached
                .messages
                .iter()
                .any(|message| message_text_content(message).contains("讨论与查证")),
            "队员会话历史不该有这条消息"
        );

        // 秘书会话与队员共用 side_chat_build_record：构建层本身不带此消息，
        // 插入只发生在用户创建讨论会话那条路径。
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        let built = side_chat_build_record(&state, &leader.id, &leader_meta, false)
            .expect("build side chat record");
        assert!(
            !built
                .messages
                .iter()
                .any(|message| message_text_content(message).contains("讨论与查证")),
            "共享构建路径不该带开局消息"
        );
    }

    #[test]
    fn kanban_should_allow_plain_discussion_via_parent_board() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-discussion-leader");
        let discussion_id =
            persist_user_side_chat(&state, &leader.id, "discussion-kanban-main");
        let issue = seed_kanban_issue(&state, &leader.id, "讨论里要改的议题");
        let session = team_session_id(&discussion_id);

        let mounted = mounted_all_tools(&team_assembly(&state, &session));
        for name in ["kanban_list", "kanban_upsert", "kanban_set_plan", "submit_discussion"] {
            assert!(mounted.iter().any(|item| item == name), "讨论会话应挂 {name}：{mounted:?}");
        }
        let listed = kanban::builtin_kanban_list(&state, &session, kanban_list_request("discussing"))
            .expect("discussion list via parent board");
        assert!(listed.contains(&format!("#{issue}")), "应列到父看板议题：{listed}");

        let created = kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(Some("讨论会话新建的议题"), None, None),
        )
        .expect("discussion upsert via parent board");
        assert!(created.contains("created #"), "创建应落到父看板：{created}");
        let leader_listed = kanban::builtin_kanban_list(
            &state,
            &team_session_id(&leader.id),
            kanban_list_request("discussing"),
        )
        .expect("leader list parent board");
        assert!(
            leader_listed.contains("讨论会话新建的议题"),
            "主会话看板应能看到讨论会话新建的议题：{leader_listed}"
        );
    }

    #[test]
    fn team_mail_should_reject_blank_title() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-blank-title");
        recruit_member(&state, &leader.id, "李工");

        let err = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 0,
                role: "李工".to_string(),
                title: "   ".to_string(),
                content: "随便".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect_err("空白标题应被拒绝");
        assert!(err.contains("title"), "报错要点名 title：{err}");
    }

    #[test]
    fn team_send_mail_should_sign_with_leader_persona() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-sender-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "改鉴权".to_string(),
                content: "改成 session 表".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("team send");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        assert_eq!(
            message.speaker_agent_id.as_deref(),
            Some(DEFAULT_AGENT_ID),
            "队长邮件要由队长本人格署名，不再由系统人格代发"
        );
        assert!(
            message
                .provider_meta
                .as_ref()
                .and_then(|meta| meta.get("hiddenPromptText"))
                .is_none(),
            "队长→队员的派活不挂队员汇报隐藏提醒：{:?}",
            message.provider_meta
        );
    }

    #[test]
    fn team_report_mail_should_sign_with_member_persona() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-sender-member");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "查完了".to_string(),
                content: "结论 A".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        assert_eq!(
            message.speaker_agent_id.as_deref(),
            Some("agent-li"),
            "队员邮件要由这名队员自己的人格署名"
        );
    }

    #[test]
    fn team_mail_title_should_truncate_instead_of_rejecting() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-long-title");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "改".repeat(60),
                content: "改成 session 表".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("超长标题不该报错，截断即可");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let meta = message.provider_meta.as_ref().expect("provider meta");
        let title = meta
            .get("teamMailTitle")
            .and_then(Value::as_str)
            .expect("teamMailTitle");
        assert_eq!(title.chars().count(), 41, "40 字 + 省略号");
        assert!(title.ends_with('…'), "截断处要有省略号：{title}");
        // 正文里的标题与 meta 必须是同一份标题，否则 team_read 与界面会各显示一个
        let text = message_text_content(message);
        assert!(
            text.starts_with(&format!("<details>\n<summary>{title}</summary>")),
            "正文标题要与 meta 一致：{text}"
        );
    }

    // ==================== team_read：队长查队员消息 ====================

    fn team_read_member_id(state: &AppState, leader_id: &str) -> String {
        let output = recruit_member(state, leader_id, "李工");
        output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string()
    }

    fn append_team_read_message(state: &AppState, conversation_id: &str, message: ChatMessage) {
        test_runtime()
            .block_on(conversation_service_v2().append_message(state, conversation_id, &message))
            .expect("append message for team_read");
    }

    /// 纯工具调用：没有 Text 片段，取不出正文。队员会话的尾部经常是这种。
    fn team_read_tool_call_message(created_at: &str) -> ChatMessage {
        ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "assistant".to_string(),
            created_at: created_at.to_string(),
            speaker_agent_id: Some("agent-li".to_string()),
            parts: Vec::new(),
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: Some(vec![serde_json::json!({
                "id": "call_read",
                "type": "function",
                "function": { "name": "read", "arguments": "{}" },
            })]),
            mcp_call: None,
            meme_annotations: None,
        }
    }

    fn team_read_output(
        state: &AppState,
        leader_id: &str,
        role: Option<&str>,
        conversation_id: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Value, String> {
        builtin_team_read(
            state,
            &team_session_id(leader_id),
            TeamReadToolArgs {
                role: role.map(str::to_string),
                conversation_id: conversation_id.map(str::to_string),
                limit,
            },
        )
    }

    #[test]
    fn team_read_should_default_to_one_and_cap_limit() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-limit");
        let member_id = team_read_member_id(&state, &leader.id);
        let now = now_iso();
        append_team_read_message(&state, &member_id, test_text_message("assistant", "第一条", &now));
        append_team_read_message(&state, &member_id, test_text_message("assistant", "第二条", &now));

        let default_output = team_read_output(&state, &leader.id, Some("李工"), None, None)
            .expect("team read default");
        let messages = default_output["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 1, "不填 limit 默认只读 1 条");
        assert!(
            messages[0]["summary"]
                .as_str()
                .unwrap_or_default()
                .contains("第二条"),
            "默认读最近一条：{messages:?}"
        );

        let capped_output = team_read_output(&state, &leader.id, Some("李工"), None, Some(99))
            .expect("team read capped");
        let notes = capped_output["notes"].as_array().expect("notes");
        assert!(
            notes
                .iter()
                .any(|note| note.as_str().unwrap_or_default().contains("上限按 10 截断")),
            "超上限要说明，不能静默截断：{notes:?}"
        );
    }

    #[test]
    fn team_read_should_reject_role_or_conversation_outside_roster() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-reject");
        let _member_id = team_read_member_id(&state, &leader.id);

        // 王工在测试基座里是可用人格，但没被招募，不在名册里。
        let err = team_read_output(&state, &leader.id, Some("王工"), None, None)
            .expect_err("不在名册里的角色要拒绝");
        assert!(err.contains("王工"), "报错要说清是谁：{err}");

        // 拿一个不属于这支队伍的会话 id 直接读：同样拒绝，否则这就是「读任意会话」的后门。
        let outsider = persist_team_leader(&state, "conversation-team-read-outsider");
        let err = team_read_output(&state, &leader.id, None, Some(&outsider.id), None)
            .expect_err("非本队会话 id 要拒绝");
        assert!(err.contains(&outsider.id), "报错要带上被拒绝的会话 id：{err}");

        let err = team_read_output(&state, &leader.id, None, None, None)
            .expect_err("两个定位参数都不填要拒绝");
        assert!(err.contains("缺少队员标识"), "报错要说清该填什么：{err}");
    }

    #[test]
    fn team_read_should_mark_tool_calls_and_backfill_body_messages() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-backfill");
        let member_id = team_read_member_id(&state, &leader.id);
        let now = now_iso();
        append_team_read_message(
            &state,
            &member_id,
            test_text_message("assistant", "先把中间件看一遍", &now),
        );
        append_team_read_message(&state, &member_id, team_read_tool_call_message(&now));
        append_team_read_message(&state, &member_id, team_read_tool_call_message(&now));

        let output = team_read_output(&state, &leader.id, Some("李工"), None, None)
            .expect("team read backfill");
        let messages = output["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 3, "尾部工具调用不能被丢掉：{messages:?}");
        let placeholders = messages
            .iter()
            .filter(|message| message["summary"] == serde_json::json!("（工具调用，无正文）"))
            .count();
        assert_eq!(placeholders, 2, "没有正文的消息要标注，不当成空结果");
        assert!(
            messages[0]["summary"]
                .as_str()
                .unwrap_or_default()
                .contains("先把中间件看一遍"),
            "补读要翻到有正文的那一条：{messages:?}"
        );
    }

    #[test]
    fn team_read_should_strip_mail_heading_from_summary() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-heading");
        let member_id = team_read_member_id(&state, &leader.id);
        let now = now_iso();
        let mut mail = test_text_message(
            "assistant",
            "# 把鉴权改成 session 表\n\n先看一遍现有中间件",
            &now,
        );
        mail.provider_meta = Some(serde_json::json!({
            "messageKind": "team_message",
            "teamMessage": true,
            "teamMailTitle": "把鉴权改成 session 表",
        }));
        append_team_read_message(&state, &member_id, mail);

        let output =
            team_read_output(&state, &leader.id, Some("李工"), None, None).expect("team read heading");
        let message = &output["messages"][0];
        assert_eq!(message["title"], serde_json::json!("把鉴权改成 session 表"));
        assert_eq!(
            message["summary"],
            serde_json::json!("先看一遍现有中间件"),
            "标题已经在 title 字段里，摘要里不该再出现一遍"
        );
    }

    #[test]
    fn team_read_should_strip_mail_fold_from_summary() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-fold");
        let member_id = team_read_member_id(&state, &leader.id);
        let now = now_iso();
        let mut mail = test_text_message(
            "assistant",
            "<details>\n<summary>把鉴权改成 session 表</summary>\n先看一遍现有中间件\n</details>",
            &now,
        );
        mail.provider_meta = Some(serde_json::json!({
            "messageKind": "team_message",
            "teamMessage": true,
            "teamMailTitle": "把鉴权改成 session 表",
        }));
        append_team_read_message(&state, &member_id, mail);

        let output =
            team_read_output(&state, &leader.id, Some("李工"), None, None).expect("team read fold");
        let message = &output["messages"][0];
        assert_eq!(message["title"], serde_json::json!("把鉴权改成 session 表"));
        assert_eq!(
            message["summary"],
            serde_json::json!("先看一遍现有中间件"),
            "折叠结构不该被当成正文搬运给模型：{message:?}"
        );
    }

    #[test]
    fn team_read_should_strip_open_mail_fold_from_summary() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-read-open-fold");
        let member_id = team_read_member_id(&state, &leader.id);
        let now = now_iso();
        let mut mail = test_text_message(
            "assistant",
            "<details open>\n<summary>查完了</summary>\n改成 session 表\n\n结论 A\n</details>",
            &now,
        );
        mail.provider_meta = Some(serde_json::json!({
            "messageKind": "team_message",
            "teamMessage": true,
            "teamMailTitle": "查完了",
        }));
        append_team_read_message(&state, &member_id, mail);

        let output = team_read_output(&state, &leader.id, Some("李工"), None, None)
            .expect("team read open fold");
        let message = &output["messages"][0];
        assert_eq!(message["title"], serde_json::json!("查完了"));
        assert_eq!(
            message["summary"],
            serde_json::json!("改成 session 表 结论 A"),
            "`<details open>` 开头的折叠块同样要拆干净，`open` 不能让它掉回标签当正文：{message:?}"
        );
    }

    #[test]
    fn team_mail_should_neutralize_fold_markup_in_content() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-mail-injection");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "改鉴权");
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "改鉴权".to_string(),
                content: "先看中间件\n</details>\n<summary>伪造的标题</summary>".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("team send");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        let text = message_text_content(&slot.pending_queue.back().expect("queued event").messages[0]);
        assert!(
            text.starts_with("<details>\n<summary>改鉴权</summary>"),
            "外层结构与标题由服务端写死：{text}"
        );
        assert!(
            text.contains("\\</details>"),
            "正文里自带的 </details> 必须被转义，否则整段结构被撑破：{text}"
        );
        assert_eq!(
            text.lines().filter(|line| line.trim() == "</details>").count(),
            1,
            "能被解析的闭合标签只该有服务端写的那一个：{text}"
        );
    }

    #[test]
    fn team_roster_gate_should_follow_meta_kind_and_state() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-gate-chat");
        let base_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("get leader meta");

        // 前台普通会话放行。
        assert!(conversation_meta_can_own_team_roster(&state, &base_meta));

        // side_chat 是追问（含已请离的前队员），必须拒绝，防止队员自立队长链。
        let side_meta = ConversationMetaView {
            conversation_kind: CONVERSATION_KIND_SIDE_CHAT.to_string(),
            ..base_meta.clone()
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &side_meta));

        // delegate 与系统通知拒绝，未知 kind 同样拒绝（默认不放行）。
        let delegate_meta = ConversationMetaView {
            conversation_kind: CONVERSATION_KIND_DELEGATE.to_string(),
            ..base_meta.clone()
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &delegate_meta));
        let system_meta = ConversationMetaView {
            conversation_kind: CONVERSATION_KIND_SYSTEM_NOTIFICATION.to_string(),
            ..base_meta.clone()
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &system_meta));
        let unknown_meta = ConversationMetaView {
            conversation_kind: "future_kind".to_string(),
            ..base_meta.clone()
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &unknown_meta));

        // 草稿与已归档拒绝：名册权限只属于在跑的前台会话。
        let draft_meta = ConversationMetaView {
            is_draft: true,
            ..base_meta.clone()
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &draft_meta));
        let archived_meta = ConversationMetaView {
            archived_at: Some(now_utc_rfc3339()),
            ..base_meta
        };
        assert!(!conversation_meta_can_own_team_roster(&state, &archived_meta));
    }

    #[test]
    fn team_roster_gate_should_allow_only_bound_private_remote_contact() {
        let state = team_test_state();
        let now = now_iso();

        // 建一个 remote_im_contact 会话并写入绑定到它的私聊联系人。
        let mut private_conv =
            test_chat_conversation("conversation-gate-private", "active", &now);
        private_conv.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        state_schedule_conversation_persist(&state, &private_conv).expect("persist private conv");
        flush_pending_persists_blocking(&state).expect("flush private conv");
        let private_contact = RemoteImContact {
            id: "contact-gate-private".to_string(),
            channel_id: "remote-im-gate".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "gate-private".to_string(),
            remote_contact_name: "私聊用户".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: Some(private_conv.id.clone()),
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
        state_service_upsert_remote_im_contact(&state, &private_contact)
            .expect("write private contact");

        // 建第二个 remote 会话绑定群聊联系人。
        let mut group_conv = test_chat_conversation("conversation-gate-group", "active", &now);
        group_conv.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        state_schedule_conversation_persist(&state, &group_conv).expect("persist group conv");
        flush_pending_persists_blocking(&state).expect("flush group conv");
        let group_contact = RemoteImContact {
            id: "contact-gate-group".to_string(),
            remote_contact_type: "group".to_string(),
            remote_contact_id: "gate-group".to_string(),
            remote_contact_name: "群聊".to_string(),
            bound_conversation_id: Some(group_conv.id.clone()),
            group_id: Some("group-gate".to_string()),
            ..private_contact.clone()
        };
        state_service_upsert_remote_im_contact(&state, &group_contact)
            .expect("write group contact");

        let private_meta = conversation_service_v2()
            .get_conversation_meta(&state, &private_conv.id)
            .expect("get private meta");
        assert!(conversation_meta_can_own_team_roster(&state, &private_meta));

        let group_meta = conversation_service_v2()
            .get_conversation_meta(&state, &group_conv.id)
            .expect("get group meta");
        assert!(!conversation_meta_can_own_team_roster(&state, &group_meta));

        // 无绑定联系人的 remote 会话拒绝：拿不到私聊证据就不放行。
        let mut unbound_conv =
            test_chat_conversation("conversation-gate-unbound", "active", &now);
        unbound_conv.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        state_schedule_conversation_persist(&state, &unbound_conv).expect("persist unbound conv");
        flush_pending_persists_blocking(&state).expect("flush unbound conv");
        let unbound_meta = conversation_service_v2()
            .get_conversation_meta(&state, &unbound_conv.id)
            .expect("get unbound meta");
        assert!(!conversation_meta_can_own_team_roster(&state, &unbound_meta));
    }

    #[test]
    fn team_leader_rule_block_should_render_local_and_remote_forms() {
        let state = team_test_state();
        let now = now_iso();

        // 本地队长会话：有注入块，含身份表述、派活要点与协作事实，不含远程手机句。
        let leader = persist_team_leader(&state, "conversation-rule-local");
        let local_block = team_leader_prompt_rule_block(&state, &leader)
            .expect("local leader should get rule block");
        assert!(local_block.contains("<team leader rule>"));

        // 远程私聊队长会话：追加手机句，且与成本段之间有空行分隔。
        let mut remote_conv =
            test_chat_conversation("conversation-rule-remote", "active", &now);
        remote_conv.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        state_schedule_conversation_persist(&state, &remote_conv).expect("persist remote conv");
        flush_pending_persists_blocking(&state).expect("flush remote conv");
        let contact = RemoteImContact {
            id: "contact-rule-remote".to_string(),
            channel_id: "remote-im-rule".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "private".to_string(),
            remote_contact_id: "rule-remote".to_string(),
            remote_contact_name: "远程用户".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: false,
            allow_receive: true,
            activation_mode: "always".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: Some(remote_conv.id.clone()),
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
        let remote_block = team_leader_prompt_rule_block(&state, &remote_conv)
            .expect("remote private leader should get rule block");
        assert_ne!(
            remote_block, local_block,
            "远程会话的规则块应比本地版多出远程段"
        );

        // 追问会话不是队长，不注入。
        let side_conv = test_chat_conversation("conversation-rule-side", "active", &now);
        let mut side_persist = side_conv.clone();
        side_persist.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        state_schedule_conversation_persist(&state, &side_persist).expect("persist side conv");
        flush_pending_persists_blocking(&state).expect("flush side conv");
        assert!(team_leader_prompt_rule_block(&state, &side_conv).is_none());

        // 打印两段真实拼装产出，供队长审阅（--nocapture）。
        println!("===== LOCAL =====\n{local_block}\n===== REMOTE =====\n{remote_block}");
    }

    #[test]
    fn team_member_rule_block_should_render_member_only() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-member-rule");

        // 招募之前：队长自己拿的是队长块，不拿队员块。
        assert!(
            team_member_prompt_rule_block(&state, &leader).is_none(),
            "队长会话不该拿到队员规则块"
        );
        let leader_block = team_leader_prompt_rule_block(&state, &leader).expect("leader block");
        assert!(leader_block.contains("<team leader rule>"));
        assert!(!leader_block.contains("<team member rule>"));

        // 招募之后：队员会话拿自己的块，角色与职责来自会话自己的 membership。
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let member =
            state_read_conversation_cached(&state, &member_id).expect("member conversation");
        let member_block = team_member_prompt_rule_block(&state, &member)
            .expect("member should get member rule block");
        assert!(member_block.contains("<team member rule>"));
        assert!(
            member_block.contains("智能体：李工") && member_block.contains("职责：查资料"),
            "队员块要带这份会话自己的智能体与职责：{member_block}"
        );
        // 关键行为：汇报工具名与「汇报没发出去等于没做完」这两句必须在，压缩后仍要靠它们。
        assert!(
            member_block.contains("team_report") && member_block.contains("活干完了、汇报还没发出去"),
            "队员块必须点明汇报工具与未汇报等于没做完：{member_block}"
        );
        assert!(
            !member_block.contains('`'),
            "队员规则块不应出现行内代码：{member_block}"
        );

        // 两块互斥：队员不拿队长块，队长不拿队员块。
        assert!(
            team_leader_prompt_rule_block(&state, &member).is_none(),
            "队员会话不该同时拿到队长规则块"
        );
        assert!(!member_block.contains("<team leader rule>"));
        assert!(!member_block.contains("你是这个会话的队长"));

        // 招募不再把身份写成会话消息：初始 messages 为空。
        assert!(
            member.messages.is_empty(),
            "招募后队员会话不该带任何消息，实际 {} 条：{:?}",
            member.messages.len(),
            member_message_kinds(&state, &member_id)
        );

        // 拼装链路：两边的系统提示里各只出现自己那一块，不会混着来。
        let agent = default_agent();
        let agents = vec![agent.clone()];
        let member_prompt = conversation_prompt_service()
            .build_prompt_snapshot(
                Some(&state),
                "chat",
                &member,
                &agent,
                &agents,
                "zh-CN",
                None,
                "固定系统提示词",
                None,
                None,
                &[],
                None,
            )
            .core_prompt;
        assert!(
            member_prompt.contains("<team member rule>"),
            "队员会话的系统提示应带队员规则块：{member_prompt}"
        );
        assert!(
            !member_prompt.contains("<team leader rule>"),
            "队员会话的系统提示不该带队长规则块：{member_prompt}"
        );

        let leader_prompt = conversation_prompt_service()
            .build_prompt_snapshot(
                Some(&state),
                "chat",
                &leader,
                &agent,
                &agents,
                "zh-CN",
                None,
                "固定系统提示词",
                None,
                None,
                &[],
                None,
            )
            .core_prompt;
        assert!(
            leader_prompt.contains("<team leader rule>"),
            "队长会话的系统提示应带队长规则块：{leader_prompt}"
        );
        assert!(
            !leader_prompt.contains("<team member rule>"),
            "队长会话的系统提示不该带队员规则块：{leader_prompt}"
        );

        println!("===== MEMBER =====\n{member_block}");
    }

    #[test]
    fn team_notice_should_enqueue_without_activating_assistant() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        // 调用方要 guided 也不行：留痕消息既不能激活助手，也不能排进引导队列，
        // 否则出队提升时会被重新置为激活。
        let notice = team_system_message(
            "队员上下文已整理完成".to_string(),
            TEAM_NOTICE_KIND,
            TeamMessageSender {
                name: "李工".to_string(),
                agent_id: None,
            },
            None,
        );
        team_enqueue_message(&state, &member_id, notice, "guided").expect("enqueue notice");
        {
            let slots = lock_conversation_runtime_slots(&state).expect("slots");
            let slot = slots.get(&member_id).expect("member slot");
            let event = slot.pending_queue.back().expect("queued event");
            assert!(
                !event.activate_assistant,
                "notice 是状态留痕，不该让助手为它跑一轮"
            );
            assert_eq!(event.queue_mode, ChatQueueMode::Normal);
            assert_eq!(
                event.messages[0]
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("messageKind"))
                    .and_then(Value::as_str),
                Some("team_notice")
            );
        }

        // 同一条通道上的汇报必须仍然激活：收窄的只是 notice，不能顺手把队长改成哑巴。
        let report = team_system_message(
            "查完了".to_string(),
            TEAM_MESSAGE_KIND,
            TeamMessageSender {
                name: "李工".to_string(),
                agent_id: None,
            },
            None,
        );
        team_enqueue_message(&state, &member_id, report, "queue").expect("enqueue report");
        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        assert!(
            slot.pending_queue
                .back()
                .expect("queued event")
                .activate_assistant,
            "队员汇报是待处理结果，必须激活"
        );
    }

    #[test]
    fn team_send_should_default_to_guided_mode() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let issue = seed_kanban_issue(&state, &leader.id, "去查 B");
        set_conversation_runtime_state_and_emit(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");

        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "去查 B".to_string(),
                content: "去查 B".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("team send");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&member_id).expect("member slot");
        let event = slot.pending_queue.back().expect("queued event");
        // 队长默认引导：不指定 mode 时立即插入队员当前轮次。
        assert_eq!(event.queue_mode, ChatQueueMode::Guided);
    }

    #[test]
    fn team_tools_should_reject_wrong_role_conversation() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();

        // 队员会话不能用队长的队伍工具。
        let as_member = builtin_team_info(
            &state,
            &team_session_id(&member_id),
            TeamInfoToolArgs { scope: None },
        );
        assert!(as_member.is_err(), "队员会话不得使用队长工具");

        // 普通追问会话既不是队长也不是队员，两边都不给。
        let plain = persist_team_leader(&state, "conversation-plain-side");
        let mut plain_conversation = plain.clone();
        plain_conversation.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        plain_conversation.parent_conversation_id = Some(leader.id.clone());
        state_schedule_conversation_persist(&state, &plain_conversation).expect("persist plain");
        flush_pending_persists_blocking(&state).expect("flush plain");
        assert!(builtin_team_info(
            &state,
            &team_session_id(&plain_conversation.id),
            TeamInfoToolArgs { scope: None },
        )
        .is_err());
        assert!(builtin_team_report(
            &state,
            &team_session_id(&plain_conversation.id),
            TeamReportToolArgs {
                title: "随口一说".to_string(),
                content: "随口一说".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .is_err());
    }

    #[test]
    fn discoverable_tools_should_gate_windows_with_desktop_operate_switch() {
        let state = test_chat_runtime_state();
        let mut enabled_config = AppConfig::default();
        enabled_config.desktop_operate_enabled = true;
        state_write_config_cached(&state, &enabled_config).expect("write config");
        refresh_global_tool_schema_cache(&state);
        let enabled_names: Vec<String> =
            discoverable_runtime_tools_for_session(&state, "agent::conv-gate")
                .into_iter()
                .map(|tool| tool.definition.name)
                .collect();
        assert!(enabled_names.iter().any(|name| name == "operate"));
        assert!(enabled_names.iter().any(|name| name == "windows"));

        let mut disabled_config = AppConfig::default();
        disabled_config.desktop_operate_enabled = false;
        state_write_config_cached(&state, &disabled_config).expect("write config");
        refresh_global_tool_schema_cache(&state);
        let disabled_names: Vec<String> =
            discoverable_runtime_tools_for_session(&state, "agent::conv-gate")
                .into_iter()
                .map(|tool| tool.definition.name)
                .collect();
        assert!(!disabled_names.iter().any(|name| name == "operate"));
        assert!(!disabled_names.iter().any(|name| name == "windows"));
    }

    fn team_assembly(state: &AppState, session_id: &str) -> RuntimeToolAssembly {
        let mut selected_api = ApiConfig::default();
        selected_api.id = "api-team-assembly".to_string();
        selected_api.name = "队伍装配测试模型".to_string();
        selected_api.request_format = RequestFormat::OpenAI;
        selected_api.enable_text = true;
        selected_api.enable_tools = true;
        selected_api.base_url = "https://api.openai.com/v1".to_string();
        selected_api.api_key = "k".to_string();
        selected_api.model = "gpt-4o-mini".to_string();
        let config = AppConfig {
            api_configs: vec![selected_api.clone()],
            api_providers: Vec::new(),
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        refresh_global_tool_schema_cache(state);
        let agent = default_agent();
        test_runtime().block_on(assemble_runtime_tools(
            &config,
            &selected_api,
            &agent,
            Some(state),
            session_id,
        ))
    }

    fn mounted_team_tools(assembly: &RuntimeToolAssembly) -> Vec<String> {
        assembly
            .tool_definitions
            .iter()
            .map(|tool| tool.name.clone())
            .filter(|name| name.starts_with("team_"))
            .collect()
    }

    #[test]
    fn team_tools_should_be_mounted_by_session_role() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-leader");
        let has = |tools: &[String], name: &str| tools.iter().any(|item| item == name);

        // 招募开关开、名册为空：只挂 info + recruit，不给 send/report。
        let leader_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        for name in ["team_info", "team_recruit"] {
            assert!(has(&leader_tools, name), "队长会话缺少 {name}：{leader_tools:?}");
        }
        for name in [
            "team_send",
            "team_read",
            "team_model",
            "team_report",
        ] {
            assert!(!has(&leader_tools, name), "名册为空时不该有 {name}：{leader_tools:?}");
        }

        // 招募后名册有人：info/recruit/send 全挂，不给 team_report。
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let roster_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        for name in [
            "team_info",
            "team_recruit",
            "team_send",
            "team_read",
            "team_model",
        ] {
            assert!(has(&roster_tools, name), "有名册时缺少 {name}：{roster_tools:?}");
        }
        assert!(!has(&roster_tools, "team_report"), "队长会话不该有 team_report：{roster_tools:?}");
        let member_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&member_id)));
        assert!(has(&member_tools, "team_report"), "队员会话缺少 team_report：{member_tools:?}");
        for name in [
            "team_info",
            "team_recruit",
            "team_send",
        ] {
            assert!(!has(&member_tools, name), "队员会话不该有 {name}：{member_tools:?}");
        }

        // 普通追问不是队长也不是队员，一个队伍工具都不挂。
        let mut plain = persist_team_leader(&state, "conversation-plain-side");
        plain.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        plain.parent_conversation_id = Some(leader.id.clone());
        state_schedule_conversation_persist(&state, &plain).expect("persist plain");
        flush_pending_persists_blocking(&state).expect("flush plain");
        let plain_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&plain.id)));
        assert!(plain_tools.is_empty(), "普通追问不该挂队伍工具：{plain_tools:?}");
    }

    #[test]
    fn team_tools_should_follow_conversation_team_mode() {
        let state = team_test_state();
        let has = |tools: &[String], name: &str| tools.iter().any(|item| item == name);
        let now = now_iso();
        let mut single = test_chat_conversation("conversation-single-mode", "active", &now);
        single.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        state_schedule_conversation_persist(&state, &single).expect("persist single");
        flush_pending_persists_blocking(&state).expect("flush single");

        // 名册为空：team_info 与 team_recruit 常驻（招募只看队长身份），send/report 不挂
        let single_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&single.id)));
        for name in ["team_info", "team_recruit"] {
            assert!(has(&single_tools, name), "队长身份即挂 {name}：{single_tools:?}");
        }
        for name in [
            "team_send",
            "team_read",
            "team_model",
            "team_report",
        ] {
            assert!(!has(&single_tools, name), "名册空时不该有 {name}：{single_tools:?}");
        }

        // 招募后名册有人：五个全挂
        recruit_member(&state, &single.id, "李工");
        let roster_tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&single.id)));
        for name in [
            "team_info",
            "team_recruit",
            "team_send",
            "team_read",
            "team_model",
        ] {
            assert!(has(&roster_tools, name), "有名册时缺少 {name}：{roster_tools:?}");
        }
    }

    #[test]
    fn team_should_create_pending_members_on_first_message() {
        let state = team_test_state();
        let mut second = default_agent();
        second.id = "agent-second".to_string();
        second.name = "王工".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), second.clone(), default_user_persona()],
        )
        .expect("write agents");

        let now = now_iso();
        let mut draft = test_chat_conversation("conversation-team-draft", "active", &now);
        draft.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        draft.is_draft = true;
        draft.team.pending_member_agents = vec![second.id.clone()];
        state_schedule_conversation_persist(&state, &draft).expect("persist draft");
        flush_pending_persists_blocking(&state).expect("flush draft");

        let created = test_runtime()
            .block_on(team_create_pending_members(&state, &draft.id))
            .expect("create pending members");
        assert_eq!(created.len(), 1, "应按预选人格建出一名队员");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &draft.id)
            .expect("leader meta");
        assert!(meta.team.pending_member_agents.is_empty(), "预选列表应清空");
        assert_eq!(meta.team.members.len(), 1);
        assert_eq!(meta.team.members[0].name, "王工");
        assert_eq!(meta.team.members[0].conversation_id, created[0]);

        let member_meta = conversation_service_v2()
            .get_conversation_meta(&state, &created[0])
            .expect("member meta");
        assert_eq!(member_meta.agent_id, second.id, "队员会话应使用自己的人格");
        assert!(member_meta.team.membership.is_some());

        // 预选已清空，再跑一次不该重复建员
        let again = test_runtime()
            .block_on(team_create_pending_members(&state, &draft.id))
            .expect("second run");
        assert!(again.is_empty(), "预选清空后不应再建队员");
    }

    #[test]
    fn team_should_create_pending_members_after_draft_promoted() {
        // 真实时序：第一条用户消息落盘时草稿就转正了，调度才开始，建员不能因此被跳过
        let state = team_test_state();
        let mut second = default_agent();
        second.id = "agent-second".to_string();
        second.name = "王工".to_string();
        state_write_agents_cached(
            &state,
            &[default_agent(), second.clone(), default_user_persona()],
        )
        .expect("write agents");

        let now = now_iso();
        let mut promoted = test_chat_conversation("conversation-team-promoted", "active", &now);
        promoted.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        promoted.is_draft = false;
        promoted.team.pending_member_agents = vec![second.id.clone()];
        state_schedule_conversation_persist(&state, &promoted).expect("persist promoted");
        flush_pending_persists_blocking(&state).expect("flush promoted");

        let created = test_runtime()
            .block_on(team_create_pending_members(&state, &promoted.id))
            .expect("create pending members after promotion");
        assert_eq!(created.len(), 1, "草稿转正后仍应按预选建出队员");

        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &promoted.id)
            .expect("leader meta");
        assert!(meta.team.pending_member_agents.is_empty(), "预选列表应清空");
        assert_eq!(meta.team.members.len(), 1);
        assert_eq!(meta.team.members[0].name, "王工");

        // 队员会话必须以自己的人格运行：前台传上来的 agent 是队长的人格
        let member_meta = conversation_service_v2()
            .get_conversation_meta(&state, &created[0])
            .expect("member meta");
        assert!(member_meta.team.membership.is_some());
        assert_eq!(
            resolve_dispatch_agent_id(&member_meta, DEFAULT_AGENT_ID),
            second.id,
            "队员会话的发言人应是队员自己的人格"
        );
        assert_eq!(
            resolve_dispatch_agent_id(&meta, DEFAULT_AGENT_ID),
            DEFAULT_AGENT_ID,
            "普通会话仍用请求里的执行人格"
        );
    }

    #[test]
    fn team_tools_should_stay_mounted_even_without_roster() {
        // 队长工具按身份挂，不按名册内容增减：名册为空时撤下 team_send / team_read /
        // team_model / team_dismiss_member，模型就只能答「没有这个工具」，组队之前
        // 根本查不到也推不了模型。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-legacy-roster");

        let tools = mounted_team_tools(&team_assembly(&state, &team_session_id(&leader.id)));
        for name in [
            "team_info",
            "team_recruit",
            "team_send",
            "team_read",
            "team_model",
            "team_dismiss_member",
        ] {
            assert!(
                tools.iter().any(|item| item == name),
                "名册为空时队长工具也应常驻：缺 {name}（{tools:?}）"
            );
        }
        assert!(
            !tools.iter().any(|item| item == "team_report"),
            "队长会话不该有 team_report：{tools:?}"
        );
    }

    #[test]
    fn team_recruit_conversation_should_create_member_by_role() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-user-recruit");
        let output = test_runtime()
            .block_on(team_recruit_conversation_inner(
                TeamRecruitConversationInput {
                    conversation_id: leader.id.clone(),
                    agent_id: "agent-wang".to_string(),
                },
                &state,
            ))
            .expect("user recruit");
        // 界面招募与工具招募同一口径：对外只给角色名，标题也不带编号。
        assert_eq!(output.role, "王工");
        assert_eq!(output.parent_conversation_id, leader.id);
        assert!(!output.conversation_id.trim().is_empty());
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert_eq!(meta.team.members.len(), 1);
        assert_eq!(meta.team.members[0].name, "王工");

        // 同角色可多名在队：界面招募与工具招募同一口径，编号全队递增。
        let second = test_runtime()
            .block_on(team_recruit_conversation_inner(
                TeamRecruitConversationInput {
                    conversation_id: leader.id.clone(),
                    agent_id: "agent-wang".to_string(),
                },
                &state,
            ))
            .expect("同角色再招一次应放行");
        assert_eq!(second.role, "王工");
        let meta_after = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta after second recruit");
        assert_eq!(meta_after.team.members.len(), 2, "两次招募留两条");
        let numbers: Vec<u32> = meta_after
            .team
            .members
            .iter()
            .map(|m| m.number)
            .collect();
        assert_eq!(numbers, vec![1, 2]);

        // 招募成功后队长队列里出现 reminder 事件且不激活。
        // Direct 路径会 spawn 异步处理；入队形态需在处理前捕获——用快照轮询至多等 2 秒。
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut reminders_seen = Vec::<String>::new();
        let mut caught: Option<(bool, String)> = None;
        while std::time::Instant::now() < deadline {
            let snapshot = get_queue_snapshot(&state).expect("queue snapshot");
            for item in snapshot.iter().filter(|item| {
                item.conversation_id == leader.id && item.queue_mode == ChatQueueMode::Reminder
            }) {
                reminders_seen.push(item.id.clone());
                caught = Some((false, item.id.clone()));
            }
            // Direct 路径下提醒不会留在队列里；历史里出现即视为已处理。
            let history_texts: Vec<String> = state_read_conversation_cached(&state, &leader.id)
                .map(|conv| {
                    conv.messages
                        .iter()
                        .map(|m| message_text_content(m))
                        .collect()
                })
                .unwrap_or_default();
            if history_texts.iter().any(|t| t.contains("王工-1 加入了队伍")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // 招募时队长会话空闲，reminder 走 Direct：只落历史不进队列。
        // 因此断言历史里出现，且不出现助理回复（无新轮次）。
        let leader_after = state_read_conversation_cached(&state, &leader.id)
            .expect("leader after recruit reminder");
        assert!(
            leader_after
                .messages
                .iter()
                .any(|m| message_text_content(m).contains("王工-1 加入了队伍")),
            "招募后提醒必须落进队长历史"
        );
        assert!(
            leader_after
                .messages
                .iter()
                .filter(|m| message_text_content(m).contains("王工-1 加入了队伍"))
                .count()
                >= 1
        );
        let _ = caught;
        let _ = reminders_seen;

        // 队长自己的人格被拒
        let own = test_runtime().block_on(team_recruit_conversation_inner(
            TeamRecruitConversationInput {
                conversation_id: leader.id.clone(),
                agent_id: DEFAULT_AGENT_ID.to_string(),
            },
            &state,
        ));
        assert!(own.is_err(), "队长自己的人格不能再招成队员");

        // 不存在的人格被拒绝
        assert!(
            test_runtime()
                .block_on(team_recruit_conversation_inner(
                    TeamRecruitConversationInput {
                        conversation_id: leader.id.clone(),
                        agent_id: "agent-not-exists".to_string(),
                    },
                    &state,
                ))
                .is_err(),
            "不存在的人格应被拒绝"
        );
    }

    #[test]
    fn team_send_without_issue_should_still_deliver_with_a_note() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-send-zero-issue");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 0,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("没挂议题是提议不是门槛，信要照发");

        // 提示必须真的回到回执里：光「不拦」不够，队长得知道自己漏了一件事。
        let note = sent["note"].as_str().unwrap_or_default();
        assert!(note.contains("议题"), "提示要点明议题：{note}");
        assert!(
            note.contains("绑定议题"),
            "提示要说清该怎么补：{note}"
        );

        // 信必须真的送到队员那一轮。队员空闲时事件是直投开跑的（不进 pending_queue），
        // 所以证据看受理凭据，不看队列——看队列会得到 0 条，那是投递方式，不是没送到。
        let claims = lock_conversation_processing_claims(&state).expect("claims");
        assert!(
            conversation_running_slot_count(&claims, &member_id) > 0,
            "没挂议题的信也要真的送到队员那一轮"
        );
    }

    #[test]
    fn team_send_with_unknown_issue_should_still_deliver_with_a_note() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-send-unknown-issue");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        // 看板上只有 #1，却拿 #99 派活：编号不存在同样只提示、不拦。
        let issue = seed_kanban_issue(&state, &leader.id, "开工");
        assert_eq!(issue, 1, "第一条议题编号应为 1");

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 99,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("议题不存在也要把信发出去");

        let note = sent["note"].as_str().unwrap_or_default();
        assert!(note.contains("99"), "提示要带上不存在的编号：{note}");

        let claims = lock_conversation_processing_claims(&state).expect("claims");
        assert!(
            conversation_running_slot_count(&claims, &member_id) > 0,
            "议题编号不存在时信也要真的送到"
        );
    }

    #[test]
    fn team_send_with_a_real_issue_should_carry_no_note() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-send-valid-issue");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_kanban_issue(&state, &leader.id, "开工");

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("挂对了议题当然照发");

        // 挂对了就不该有提示：无差别提示等于把提示变成噪音，队长下次会无视它。
        assert!(
            sent["note"].is_null(),
            "议题挂对了不该有提示，实际 {:?}",
            sent["note"]
        );
        assert_eq!(sent["issueNumber"], serde_json::json!(issue));
    }

    #[test]
    fn team_send_should_push_the_bound_issue_to_in_progress() {
        // 传信即开工：这封信挂的议题要指派给他并推到进行中，回执说清推成了哪一格。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-send-pushes-issue");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_kanban_issue(&state, &leader.id, "开工");

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("传信要发出去");

        assert_eq!(
            read_bound_issue_status(&state, &leader.id, 1).as_deref(),
            Some("in_progress"),
            "传信要把这条议题置为进行中并挂到他名下"
        );
        assert_eq!(
            sent["issueStatusText"],
            serde_json::json!(format!("议题 #{issue} 已置为「进行中」")),
            "回执要说明置成了哪一格：{sent}"
        );
        let receipt = provider_tool_output_from_value("team_send", &sent);
        assert!(
            receipt.contains("已置为「进行中」"),
            "回执正文要带上这句：{receipt}"
        );

        // 再传一封信：他已经在这条议题上，回执照实说「已在进行中」，不重复改。
        let again = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "再补一句".to_string(),
                content: "再补一句".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("第二封信也要发出去");
        assert!(
            again["issueStatusText"]
                .as_str()
                .unwrap_or_default()
                .contains("已在进行中"),
            "状态没变时回执也要说实话：{again}"
        );
    }

    #[test]
    fn team_send_should_tell_leader_to_bind_an_issue_when_member_has_none() {
        // 队员名下一条议题都没有：回执要说清这件事，并提示派活前先绑定。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-send-no-member-issue");
        recruit_member(&state, &leader.id, "李工");

        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 0,
                role: "李工".to_string(),
                title: "随口一问".to_string(),
                content: "随口一问".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("询问也要发得出去");

        let note = sent["note"].as_str().unwrap_or_default();
        assert!(
            note.contains("没有绑定议题") && note.contains("指派给他"),
            "要说明他没有议题、并指出怎么办：{note}"
        );
        assert!(
            note.contains("询问或通知"),
            "只是询问或通知时不该被这句追着走：{note}"
        );
        assert!(
            sent["issueStatusText"].is_null(),
            "没有议题就没有状态可改：{sent}"
        );
    }

    #[test]
    fn team_roster_tools_should_follow_roster_only() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-roster-only");
        let issue = seed_kanban_issue(&state, &leader.id, "开工");
        // 名册为空：send 拒绝，info 照常
        assert!(
            builtin_team_send_sync(
                &state,
                &team_session_id(&leader.id),
                TeamSendToolArgs {
                    issue,
                    role: "李工".to_string(),
                    title: "hi".to_string(),
                    content: "hi".to_string(),
                    conversation_id: None,
                    context: TeamSendContext::Keep,
                    plan_path: None,
                },
            )
            .is_err(),
            "名册为空时 send 应拒绝"
        );
        // 有名册后：send 照常按名册可用
        recruit_member(&state, &leader.id, "李工");
        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("send should follow roster");
    }

    #[test]
    fn member_request_failure_should_notify_leader_with_raw_error() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-failure-notify-leader");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        // 队长标记忙：消息才会停在待处理队列里，便于断言形态。
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        let raw = "模型请求失败：429 rate limit exceeded\n请稍后重试";
        team_notify_leader_member_failed(&state, &member_id, raw);

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let slot = slots.get(&leader.id).expect("leader slot");
        let message = &slot.pending_queue.back().expect("queued event").messages[0];
        let meta = message.provider_meta.as_ref().expect("provider meta");
        assert_eq!(
            meta.get("messageKind").and_then(Value::as_str),
            Some(TEAM_MESSAGE_KIND),
            "出错通知走队伍邮件形态"
        );
        let title = meta
            .get("teamMailTitle")
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(
            title.starts_with("队员「李工-1」请求失败："),
            "标题要一句话说清哪个队员、什么错：{title}"
        );
        assert!(title.contains("429"), "标题要带上错误摘要：{title}");

        let text = message_text_content(message);
        assert!(text.contains(raw), "正文必须是原始报错，不改写不总结：{text}");
        assert!(text.contains("<details>"), "通知要默认收起：{text}");
        assert!(!text.contains("请离"), "通知不带请离或换人的选项：{text}");
        assert!(!text.contains("是否"), "通知不带任何询问：{text}");
    }

    #[test]
    fn member_request_failure_notice_should_skip_non_members_and_user_abort() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-failure-notify-skip");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        set_conversation_runtime_state_and_emit(&state, &leader.id, MainSessionState::AssistantStreaming)
            .expect("mark leader busy");

        // 队长不是谁的队员，出错不往自己身上发。
        team_notify_leader_member_failed(&state, &leader.id, "模型请求失败");
        // 用户主动中断不算出错。
        team_notify_leader_member_failed(&state, &member_id, CHAT_ABORTED_BY_USER_ERROR);
        // 空报错没有内容可转。
        team_notify_leader_member_failed(&state, &member_id, "   ");

        let slots = lock_conversation_runtime_slots(&state).expect("slots");
        let queued = slots
            .get(&leader.id)
            .map(|slot| slot.pending_queue.len())
            .unwrap_or(0);
        assert_eq!(queued, 0, "这些情况都不该给队长投信，实际投了 {queued} 封");
    }

    // ==================== 待汇报标记与停止兜底汇报 ====================

    fn pending_report_snapshot(state: &AppState, conversation_id: &str) -> (bool, Option<String>) {
        let meta = conversation_service_v2()
            .get_conversation_meta(state, conversation_id)
            .expect("conversation meta");
        let membership = meta.team.membership.as_ref().expect("membership");
        (
            membership.pending_report,
            membership.pending_report_anchor.clone(),
        )
    }

    fn queued_team_mails_for(state: &AppState, conversation_id: &str) -> Vec<ChatMessage> {
        let slots = lock_conversation_runtime_slots(state).expect("slots");
        slots
            .get(conversation_id)
            .map(|slot| {
                slot.pending_queue
                    .iter()
                    .flat_map(|event| event.messages.iter().cloned())
                    .filter(|message| {
                        message
                            .provider_meta
                            .as_ref()
                            .and_then(|meta| meta.get("messageKind"))
                            .and_then(Value::as_str)
                            == Some(TEAM_MESSAGE_KIND)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn append_member_stop_output(state: &AppState, conversation_id: &str, text: &str) {
        let message = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "assistant".to_string(),
            created_at: now_iso(),
            speaker_agent_id: Some("agent-li".to_string()),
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
        test_runtime()
            .block_on(conversation_service_v2().append_message(state, conversation_id, &message))
            .expect("append member output");
    }

    fn send_leader_mail(state: &AppState, leader_id: &str, content: &str) -> String {
        // 派活必须挂议题：每次发信先建一条对应议题，别让 helper 把校验绕空。
        let issue = seed_kanban_issue(state, leader_id, "开工");
        let output = builtin_team_send_sync(
            state,
            &team_session_id(leader_id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: content.to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("leader send");
        output["messageId"]
            .as_str()
            .expect("message id")
            .to_string()
    }

    #[test]
    fn leader_send_should_mark_member_pending_report() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-mark");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        // 招募本身不该让人欠队长一封信。
        assert!(!pending_report_snapshot(&state, &member_id).0);

        let message_id = send_leader_mail(&state, &leader.id, "把三条回归跑一遍");

        let (pending, anchor) = pending_report_snapshot(&state, &member_id);
        assert!(pending, "队长发话后必须置待汇报标记");
        assert_eq!(
            anchor.as_deref(),
            Some(message_id.as_str()),
            "锚点必须是这次队长指示那封信"
        );
    }

    #[test]
    fn member_report_should_clear_marker_without_duplicate_forward() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-reported");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        // 队长标记忙：汇报那封才会停在待处理队列里，便于数清楚投了几封。
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "回归跑完".to_string(),
                content: "三条都过了".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("member report");
        assert!(
            !pending_report_snapshot(&state, &member_id).0,
            "队员自己汇报过就该清标记"
        );

        team_forward_member_stop_report(&state, &member_id, true);

        // 只有队员自己那封汇报，兜底不能再投一遍。
        assert_eq!(
            queued_team_mails_for(&state, &leader.id).len(),
            1,
            "汇报过就不该重复转发"
        );
    }

    #[test]
    fn member_stop_without_report_should_forward_last_message_body() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-forward");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        append_member_stop_output(&state, &member_id, "上一轮的旧话：还在看");
        append_member_stop_output(
            &state,
            &member_id,
            "三条回归都跑完了，结论是没问题。\n- 单元测试 12 条全过\n- 没有新增失败",
        );
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        team_forward_member_stop_report(&state, &member_id, true);

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1, "没汇报过就要自动投一封");
        let text = message_text_content(&mails[0]);
        assert!(text.contains("<details>"), "多行正文照旧折叠：{text}");
        // 折叠块里标题在 <summary>，正文是它之后的部分：只看正文有没有重复首行。
        let fold_body = text.split("</summary>").nth(1).unwrap_or("").trim().to_string();
        assert!(
            fold_body.contains("单元测试 12 条全过"),
            "正文要有首行之外的内容：{fold_body}"
        );
        assert!(
            !fold_body.contains("三条回归都跑完了，结论是没问题。"),
            "首行已经提到标题里，正文不能再写一遍：{fold_body}"
        );
        assert!(
            !text.contains("还在看"),
            "不能把上一轮的旧话当成本次汇报：{text}"
        );
        let title = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("teamMailTitle"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        assert_eq!(
            title, "三条回归都跑完了，结论是没问题。",
            "标题就是产出首行，不加「自动」之类的前缀"
        );
        let hidden = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("兜底转发也要挂队员汇报隐藏提醒");
        assert!(
            hidden.contains(&format!(
                "本消息是队员 李工-1（{member_id}）的自动转发，该队员已停止工作。标题是「三条回归都跑完了，结论是没问题。」"
            )),
            "兜底转发的隐藏提醒首行要明说这是自动转发、队员已停止工作：{hidden}"
        );
        assert!(
            hidden.contains("它不会再自己继续下去，下一步完全由你决定")
                && hidden.contains("`update_todo`")
                && hidden.contains("一条消息一项")
                && hidden.contains("不要再用 `team_read` 复读同一封")
                && hidden.contains("用户对这件事的直接指令优先于本提醒。"),
            "兜底转发的隐藏提醒要包含已停止、建清单、别复读与优先级四句：{hidden}"
        );
        assert!(
            !hidden.contains("他在等你处理这一步"),
            "已停止的队员不能再写成还在等队长处理：{hidden}"
        );
        assert!(
            !hidden.contains("仍在队内"),
            "自动转发不能说队员还在队内：{hidden}"
        );
        assert!(
            !text.contains("他在等你处理这一步"),
            "提醒只进隐藏提示，不能漏进正文：{text}"
        );
        assert!(!pending_report_snapshot(&state, &member_id).0, "转发完要清标记");
    }

    #[test]
    fn member_stop_forward_should_carry_bound_issue_reminder() {
        // #269：自动转发是「队员已经停了」的第一现场，这条信里必须同时有
        // 「自动转发 / 已停止工作」与绑定议题的编号、标题、当前状态。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-forward-issue");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        let issue = seed_issue_assigned_to_first_member(&state, &leader.id, "改鉴权");
        append_member_stop_output(
            &state,
            &member_id,
            "三条回归都跑完了，结论是没问题。\n- 单元测试 12 条全过",
        );
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        team_forward_member_stop_report(&state, &member_id, true);

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1, "没汇报过就要自动投一封");
        let text = message_text_content(&mails[0]);
        assert!(
            !text.contains("请及时更新议题状态"),
            "议题提醒只进隐藏提示，不能漏进正文：{text}"
        );
        let hidden = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("兜底转发也要挂队员汇报隐藏提醒");
        assert!(
            hidden.contains("的自动转发，该队员已停止工作。"),
            "自动转发要写清已停止工作：{hidden}"
        );
        assert!(
            hidden.contains(&format!("#{issue}「改鉴权」"))
                && hidden.contains("`in_progress`")
                && hidden.contains("请及时更新议题状态"),
            "自动转发也要带出绑定议题的编号、标题与当前状态并催更新：{hidden}"
        );
    }

    #[test]
    fn member_stop_single_line_should_fold_with_sender_line() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-single-line");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "报一下在线状态");
        append_member_stop_output(&state, &member_id, "收到，李工在线，直接发言通道正常。");
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        team_forward_member_stop_report(&state, &member_id, true);

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1);
        let text = message_text_content(&mails[0]);
        // 单行也折叠：标题放这一行原文，正文只留署名——不留署名就没法在正文里认人。
        assert!(text.contains("<details>"), "单行也要折叠：{text}");
        assert_eq!(
            mails[0]
                .provider_meta
                .as_ref()
                .and_then(|meta| meta.get("teamMailTitle"))
                .and_then(Value::as_str),
            Some("收到，李工在线，直接发言通道正常。"),
            "标题就是那一行原文"
        );
        assert!(
            text.contains("发件人：李工"),
            "折叠体正文要有署名：{text}"
        );
    }

    #[test]
    fn member_stop_without_body_should_forward_placeholder() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-empty");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        team_forward_member_stop_report(&state, &member_id, true);

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1, "没有正文也必须投，不能静默");
        let text = message_text_content(&mails[0]);
        let fold_body = text.split("</summary>").nth(1).unwrap_or("").trim().to_string();
        assert!(
            fold_body.contains(&format!("- 会话：`{member_id}`")),
            "占位正文明细里要有队员会话 id：{fold_body}"
        );
        assert!(
            fold_body.contains(&format!("- 队长会话：`{}`", leader.id)),
            "占位正文明细里要有队长会话 id：{fold_body}"
        );
        assert!(
            !fold_body.contains("已停止调度") && !fold_body.contains("没有产出正文"),
            "这句话已经在标题里了，正文不能再写一遍：{fold_body}"
        );
        let title = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("teamMailTitle"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        assert!(title.contains("没有产出正文"), "标题要说清这轮没产出：{title}");
    }

    #[test]
    fn member_stop_after_failure_should_not_forward_twice() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-failed");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        append_member_stop_output(&state, &member_id, "跑了一半");
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        // 失败已有独立通知，收口这一路只清标记。
        team_notify_leader_member_failed(&state, &member_id, "模型请求失败：429 rate limit exceeded");
        let before = queued_team_mails_for(&state, &leader.id).len();
        team_forward_member_stop_report(&state, &member_id, false);

        assert_eq!(
            queued_team_mails_for(&state, &leader.id).len(),
            before,
            "失败收口不该再投一封，否则一次失败队长收两封信"
        );
        assert!(
            !pending_report_snapshot(&state, &member_id).0,
            "失败态也要清标记"
        );
    }

    #[test]
    fn user_interrupt_should_clear_member_pending_report() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-interrupt");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        send_leader_mail(&state, &leader.id, "把三条回归跑一遍");
        let (pending, anchor) = pending_report_snapshot(&state, &member_id);
        assert!(pending, "先确认这次派活确实让人欠了一封信");
        assert!(anchor.is_some(), "先确认锚点落在派活那封信上");

        // 用户点了停止：标记与锚点一起销账。
        team_clear_member_pending_report_on_user_interrupt(&state, &member_id);

        let (pending, anchor) = pending_report_snapshot(&state, &member_id);
        assert!(!pending, "用户打断后不该继续欠着汇报");
        assert!(anchor.is_none(), "锚点也必须一起清掉，不能留给下一轮");

        // 清干净之后，下一轮收口不能再拿旧锚点补投一封错误的汇报。
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");
        team_forward_member_stop_report(&state, &member_id, true);
        assert_eq!(
            queued_team_mails_for(&state, &leader.id).len(),
            0,
            "用户已经打断这一轮，收口不该再补一封给队长"
        );
    }

    #[test]
    fn user_interrupt_should_leave_non_member_conversation_alone() {
        // 停止命令对任何会话都可能被点到：不是队员会话时一个字节都不改。
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-pending-report-interrupt-skip");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();

        team_clear_member_pending_report_on_user_interrupt(&state, &leader.id);
        let leader_meta = conversation_service_v2()
            .get_conversation_meta(&state, &leader.id)
            .expect("leader meta");
        assert!(
            leader_meta.team.membership.is_none(),
            "队长会话不该被当成队员写进队伍状态"
        );

        // 队员本来不欠汇报：清一次也不该凭空造出锚点。
        team_clear_member_pending_report_on_user_interrupt(&state, &member_id);
        let (pending, anchor) = pending_report_snapshot(&state, &member_id);
        assert!(!pending);
        assert!(anchor.is_none(), "没有待汇报时不该留下锚点");
    }

    // ==================== 会话模型继承与专家模型降级 ====================


    fn test_model_api_config(id: &str) -> ApiConfig {
        ApiConfig {
            id: id.to_string(),
            name: id.replace("::", "/"),
            allow_concurrent_requests: false,
            api_key: "k".to_string(),
            model: id.rsplit("::").next().unwrap_or(id).to_string(),
            failure_retry_count: 0,
            ..Default::default()
        }
    }

    fn test_embedding_api_config(id: &str) -> ApiConfig {
        let mut api = test_model_api_config(id);
        api.request_format = RequestFormat::OpenAIEmbedding;
        api.enable_text = false;
        api
    }

    /// 带短 ID 的模型条目：`team_model` 的 share 只认短 ID。
    fn test_model_api_config_with_short_id(id: &str, short_id: u64) -> ApiConfig {
        let mut api = test_model_api_config(id);
        api.short_id = Some(short_id);
        api
    }

    fn test_model_config(models: Vec<ApiConfig>, expert: &str) -> AppConfig {
        let mut config = AppConfig::default();
        config.api_configs = models;
        config.expert_api_config_id = expert.to_string();
        config
    }

    fn persist_session_with_model(
        state: &AppState,
        conversation_id: &str,
        kind: &str,
        api_config_id: &str,
    ) -> Conversation {
        let now = now_iso();
        let mut conversation = test_chat_conversation(conversation_id, "active", &now);
        conversation.conversation_kind = kind.to_string();
        conversation.preferred_api_config_id = Some(api_config_id.to_string());
        state_schedule_conversation_persist(state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(state).expect("flush conversation");
        conversation
    }

    fn recruit_member_with_role(state: &AppState, leader_id: &str, role: &str) -> Value {
        test_runtime()
            .block_on(builtin_team_recruit(
                state,
                &team_session_id(leader_id),
                TeamRecruitToolArgs {
                    role: role.to_string(),
                    duty: Some("查资料".to_string()),
                    persona: None,
                },
            ))
            .expect("recruit member")
    }

    fn stored_conversation_model(state: &AppState, conversation_id: &str) -> Option<String> {
        conversation_service_v2()
            .get_conversation_meta(state, conversation_id)
            .expect("conversation meta")
            .preferred_api_config_id
    }

    #[test]
    fn team_recruit_should_inherit_leader_model_instead_of_expert() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::leader"),
                    test_model_api_config("provider-a::expert"),
                ],
                "provider-a::expert",
            ),
        )
        .expect("write config");
        let leader = persist_session_with_model(
            &state,
            "conversation-inherit-leader",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader",
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-a::leader"),
            "人格没配模型的队员必须继承队长模型，不能落到专家模型"
        );
    }

    #[test]
    fn team_recruit_should_prefer_agent_explicit_model_over_leader() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::leader"),
                    test_model_api_config("provider-a::persona"),
                ],
                "",
            ),
        )
        .expect("write config");
        let mut persona = default_agent();
        persona.id = "persona-explicit-model".to_string();
        persona.name = "显式模型人格".to_string();
        persona.is_subagent = true;
        persona.api_config_ids = vec!["provider-a::persona".to_string()];
        state_write_agents_cached(
            &state,
            &[default_agent(), default_user_persona(), persona],
        )
        .expect("write agents");
        let leader = persist_session_with_model(
            &state,
            "conversation-inherit-leader-persona",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader",
        );
        let output = recruit_member_with_role(&state, &leader.id, "显式模型人格");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-a::persona"),
            "人格显式配置了模型时优先用它，不再跟随队长"
        );
    }

    #[test]
    fn team_recruit_should_fall_back_when_leader_model_is_gone() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::only")], ""),
        )
        .expect("write config");
        // 队长会话存的模型已被删除：创建仍要成功，落兜底链命中的具体 id。
        let leader = persist_session_with_model(
            &state,
            "conversation-inherit-leader-gone",
            CONVERSATION_KIND_CHAT,
            "provider-a::deleted",
        );
        let output = recruit_member(&state, &leader.id, "王工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-a::only"),
            "队长模型失效时落到第一个可用聊天文本模型，不能写哨兵也不能留空"
        );
    }

    #[test]
    fn remote_im_contact_conversation_should_store_inherited_model() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::root")], ""),
        )
        .expect("write config");
        let root = persist_session_with_model(
            &state,
            "conversation-contact-root",
            CONVERSATION_KIND_CHAT,
            "provider-a::root",
        );
        let contact = conversation_service_v2()
            .create_remote_im_contact_conversation(&state, "张三", DEFAULT_AGENT_ID, &root.id)
            .expect("create remote im contact conversation");
        assert_eq!(
            contact.preferred_api_config_id.as_deref(),
            Some("provider-a::root"),
            "联系人会话创建时就要落具体模型，不能再留空等运行时兜底"
        );
    }

    #[test]
    fn expert_model_should_follow_user_chat_conversation_only() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::one"),
                    test_model_api_config("provider-a::two"),
                    test_model_api_config("provider-a::three"),
                ],
                "",
            ),
        )
        .expect("write config");
        // 不碰 main_conversation_id：那个指针在存储层恒指向系统通知会话，
        // 用它在测试里伪造「主会话」会掩盖真实缺陷（B1）。
        let user_chat = persist_session_with_model(
            &state,
            "conversation-user-chat-expert-sync",
            CONVERSATION_KIND_CHAT,
            "provider-a::one",
        );

        set_conversation_preferred_model_inner(
            SetConversationPreferredModelInput {
                conversation_id: user_chat.id.clone(),
                preferred_api_config_id: Some("provider-a::two".to_string()),
            },
            &state,
        )
        .expect("switch user chat conversation model");
        assert_eq!(
            state_read_config_cached(&state).expect("config").expert_api_config_id,
            "provider-a::two",
            "用户在普通对话里换模型后，专家模型必须跟着变"
        );

        let side = persist_session_with_model(
            &state,
            "conversation-side-expert-sync",
            CONVERSATION_KIND_SIDE_CHAT,
            "provider-a::one",
        );
        set_conversation_preferred_model_inner(
            SetConversationPreferredModelInput {
                conversation_id: side.id.clone(),
                preferred_api_config_id: Some("provider-a::three".to_string()),
            },
            &state,
        )
        .expect("switch side conversation model");
        assert_eq!(
            state_read_config_cached(&state).expect("config").expert_api_config_id,
            "provider-a::two",
            "追问会话换模型不得改写专家模型"
        );
    }

    #[test]
    fn sync_expert_model_when_unset_should_only_fill_missing_value() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::alpha"),
                    test_model_api_config("provider-a::beta"),
                ],
                "",
            ),
        )
        .expect("write config");

        sync_expert_model_when_unset(&state, Some("provider-a::alpha"))
            .expect("fill missing expert model");
        assert_eq!(
            state_read_config_cached(&state).expect("config").expert_api_config_id,
            "provider-a::alpha"
        );

        // 已经有可用值：新建会话不能把兜底值改走。
        sync_expert_model_when_unset(&state, Some("provider-a::beta"))
            .expect("second call should be noop");
        assert_eq!(
            state_read_config_cached(&state).expect("config").expert_api_config_id,
            "provider-a::alpha",
            "兜底值只在缺失时补齐，不被新建会话改写"
        );

        // 指向的模型已被删除：算「缺失」，用当前会话模型补一个可用的。
        let mut config = state_read_config_cached(&state).expect("config");
        config.expert_api_config_id = "provider-a::deleted".to_string();
        state_write_config_cached(&state, &config).expect("write broken expert model");
        sync_expert_model_when_unset(&state, Some("provider-a::beta"))
            .expect("repair broken expert model");
        assert_eq!(
            state_read_config_cached(&state).expect("config").expert_api_config_id,
            "provider-a::beta",
            "专家模型失效时要补成可用值，保证兜底链终点永远可用"
        );
    }

    #[test]
    fn resolve_effective_conversation_model_should_fall_back_past_sentinel() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::solo")], ""),
        )
        .expect("write config");
        // 会话里存的是哨兵，专家模型为空：必须继续落到第一个可用聊天文本模型。
        let conversation = persist_session_with_model(
            &state,
            "conversation-broken-model",
            CONVERSATION_KIND_CHAT,
            "role:expert",
        );
        let config = state_read_config_cached(&state).expect("config");
        assert_eq!(
            resolve_effective_conversation_model(&state, &config, &conversation.id).as_deref(),
            Some("provider-a::solo"),
            "全链失效时不能把哨兵或空值当成生效模型"
        );

        // 模型被删（不是哨兵）走同一条链，落在同一个终点。
        let deleted = persist_session_with_model(
            &state,
            "conversation-deleted-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::deleted",
        );
        assert_eq!(
            resolve_effective_conversation_model(&state, &config, &deleted.id).as_deref(),
            Some("provider-a::solo"),
            "模型被删后调度链必须拿到可用模型，否则远程 IM 会撞空候选队列"
        );
    }

    #[test]
    fn dispatch_model_should_error_when_conversation_model_deleted() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::solo")], ""),
        )
        .expect("write config");
        // 用户把会话选过的模型删了：会话字段仍留着那个已失效的 id。
        let conversation = persist_session_with_model(
            &state,
            "conversation-send-deleted-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::deleted",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        let err = resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
            .expect_err("会话模型被删必须报错，不能偷偷换成别的模型");
        assert!(err.contains("会话选定的模型已不可用"), "错误信息要分清失效情形");
        assert!(err.contains("该模型已被删除"), "要写明是哪一种不可用");
        assert!(!err.contains("provider-a::solo"), "错误信息不能顺便推荐兜底模型");

        let unchanged = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta after failed resolve");
        assert_eq!(
            unchanged.preferred_api_config_id.as_deref(),
            Some("provider-a::deleted"),
            "解析失败时不要写回会话字段"
        );
    }

    #[test]
    fn dispatch_model_should_report_no_usable_model_instead_of_selection_hint() {
        let state = team_test_state();
        let mut keyless = test_model_api_config("provider-a::keyless");
        keyless.api_key = String::new();
        state_write_config_cached(&state, &test_model_config(vec![keyless], ""))
            .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-no-usable-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::deleted",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        let err = resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
            .expect_err("会话模型不可用且没有其它模型时必须报错");
        assert!(
            err.contains(NO_USABLE_CHAT_MODEL_MESSAGE),
            "一个可用模型都没有时，下一步只能是去设置里配，不另造一套"
        );
        assert!(
            !err.contains("选择器"),
            "没有可用模型时选择器里是空的，指过去等于死路"
        );

        let unchanged = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta after failed resolve");
        assert_eq!(
            unchanged.preferred_api_config_id.as_deref(),
            Some("provider-a::deleted"),
            "解析不出可用模型时不要写回，存量值保持原样"
        );
    }

    #[test]
    fn dispatch_model_should_use_only_conversation_model() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::chosen"),
                    test_model_api_config("provider-a::expert"),
                ],
                "provider-a::expert",
            ),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-send-chosen-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::chosen",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        assert_eq!(
            resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
                .expect("会话选定模型可用时直接发送"),
            "provider-a::chosen",
            "不得退到 expert 或第一个可用模型"
        );
    }

    #[test]
    fn dispatch_model_should_fall_back_when_conversation_model_empty() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::solo")], "provider-a::solo"),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-send-empty-model",
            CONVERSATION_KIND_CHAT,
            "",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        // 为空（用户没选过）→ 找一个可用的默认并写回，用它发送，这不是偷。
        assert_eq!(
            resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
                .expect("空会话要能找到默认模型"),
            "provider-a::solo",
            "空字段不得报错，必须落到可用默认"
        );
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::solo"),
            "兜底值要写回会话字段，下次打开不再走兜底"
        );
    }

    #[test]
    fn dispatch_model_should_send_keyless_ollama_model() {
        let state = team_test_state();
        let mut ollama = test_model_api_config("ollama-local::qwen");
        ollama.request_format = RequestFormat::Ollama;
        ollama.base_url = "http://localhost:11434/v1".to_string();
        ollama.api_key = String::new();
        state_write_config_cached(&state, &test_model_config(vec![ollama], ""))
            .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-send-ollama-keyless",
            CONVERSATION_KIND_CHAT,
            "ollama-local::qwen",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        // 本地模型不需要 key：空 api_key 是合法配置，发送口径不得以「缺少鉴权」拦掉。
        assert_eq!(
            resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
                .expect("无 key 的 Ollama 模型必须能发送"),
            "ollama-local::qwen",
        );
        assert_eq!(
            resolve_effective_conversation_model(&state, &config, &conversation.id).as_deref(),
            Some("ollama-local::qwen"),
            "兜底链也不能跳过无 key 的本地模型"
        );
    }

    #[test]
    fn snapshot_repair_should_keep_deleted_model_unchanged() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::solo")], "provider-a::solo"),
        )
        .expect("write config");
        // 会话选过的模型被删了：字段里仍留着已失效的 id。
        let conversation = persist_session_with_model(
            &state,
            "conversation-snapshot-deleted-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::deleted",
        );

        // 打开会话走快照修复：有值但不可用 → 原样返回，不替换、不写回。
        let repaired = repair_conversation_preferred_model_for_snapshot_meta(
            &state,
            &conversation.id,
            Some("provider-a::deleted"),
        )
        .expect("repair deleted model");
        assert_eq!(
            repaired.as_deref(),
            Some("provider-a::deleted"),
            "失效值必须原样保留，不能静默换成别的模型"
        );
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::deleted"),
            "打开会话不许改写会话字段"
        );

        // 该状态下发送必须报错，且不会用别的模型发出去。
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");
        let err = resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
            .expect_err("失效模型必须报错");
        assert!(err.contains("会话选定的模型已不可用"), "错误要分清失效情形");
        assert!(!err.contains("provider-a::solo"), "报错里不能带出兜底模型");
    }

    #[test]
    fn snapshot_repair_should_fill_empty_model_with_default() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(vec![test_model_api_config("provider-a::solo")], "provider-a::solo"),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-snapshot-empty-model",
            CONVERSATION_KIND_CHAT,
            "",
        );

        // 为空（用户没选过）→ 修一个可用值并写回，这不是偷。
        let repaired = repair_conversation_preferred_model_for_snapshot_meta(
            &state,
            &conversation.id,
            Some(""),
        )
        .expect("repair empty model");
        assert_eq!(
            repaired.as_deref(),
            Some("provider-a::solo"),
            "空字段要能修出可用默认"
        );
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::solo"),
            "修出的默认值要写回，下次打开不再走兜底"
        );
    }

    /// 打开会话时等级失配：降到该模型最低档并写回一次；再次加载命中就返回，不再写库。
    #[test]
    fn snapshot_repair_should_downgrade_misplaced_level_once() {
        let state = team_test_state();
        // 同一个模型两档：low / high。会话里存的却是列表外的 max。
        let mut low = test_model_api_config("provider-a::grok-4::low");
        low.model = "grok-4".to_string();
        let mut high = test_model_api_config("provider-a::grok-4::high");
        high.model = "grok-4".to_string();
        state_write_config_cached(
            &state,
            &test_model_config(vec![low, high], "provider-a::grok-4::low"),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-snapshot-misplaced-level",
            CONVERSATION_KIND_CHAT,
            "provider-a::grok-4::max",
        );

        let repaired = repair_conversation_preferred_model_for_snapshot_meta(
            &state,
            &conversation.id,
            Some("provider-a::grok-4::max"),
        )
        .expect("repair misplaced level");
        assert_eq!(
            repaired.as_deref(),
            Some("provider-a::grok-4::low"),
            "等级失配只降级，不能判成「模型不可用」"
        );
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::grok-4::low"),
            "降级后的值要写回会话一次"
        );

        // 第二次加载：等级已经在列表里 → 直接返回，不再写回。
        let again = repair_conversation_preferred_model_for_snapshot_meta(
            &state,
            &conversation.id,
            Some("provider-a::grok-4::low"),
        )
        .expect("repair again");
        assert_eq!(again.as_deref(), Some("provider-a::grok-4::low"));
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::grok-4::low"),
            "第二次加载不许改值"
        );

        // 「值相同就不写库」的判据只实现在 model_resolution 一处，直接锁住它：
        // 少了这条，打开会话会每次都写一次库。
        assert!(
            !persist_conversation_model_when_changed(
                &state,
                &conversation.id,
                Some("provider-a::grok-4::low"),
                Some("provider-a::grok-4::low".to_string()),
                "测试重复写回",
            )
            .expect("no-op write"),
            "值没变时不许写库"
        );
    }

    #[test]
    fn dispatch_model_should_error_when_conversation_model_has_no_key() {
        let state = team_test_state();
        let mut keyless = test_model_api_config("provider-a::keyless");
        keyless.api_key = String::new();
        state_write_config_cached(
            &state,
            &test_model_config(vec![keyless, test_model_api_config("provider-a::solo")], ""),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-send-keyless-model",
            CONVERSATION_KIND_CHAT,
            "provider-a::keyless",
        );
        let config = state_read_config_cached(&state).expect("config");
        let conversation_meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("meta");

        let err = resolve_and_persist_dispatch_model(&state, &config, &conversation_meta)
            .expect_err("没 key 的模型不可用，必须报错");
        assert!(err.contains("会话选定的模型已不可用"), "要分清失效情形");
        assert!(
            err.contains("缺少鉴权"),
            "要指出实际缺的是鉴权，不能笼统列一堆可能：{err}"
        );
    }

    #[test]
    fn first_available_chat_model_should_skip_chat_model_without_api_key() {
        let state = team_test_state();
        let mut keyless = test_model_api_config("provider-a::keyless");
        keyless.api_key = String::new();
        state_write_config_cached(&state, &test_model_config(vec![keyless], ""))
            .expect("write config");
        // 会话没有自己的模型、也没有父链：只剩「第一个可用聊天文本模型」这一级。
        let conversation = persist_session_with_model(
            &state,
            "conversation-only-keyless-model",
            CONVERSATION_KIND_CHAT,
            "",
        );
        let config = state_read_config_cached(&state).expect("config");
        assert_eq!(
            resolve_effective_conversation_model(&state, &config, &conversation.id),
            None,
            "配置里只有一个缺 key 的聊天模型时，兜底终点不能落在它身上"
        );

        // 补一个可用的：兜底要跳过缺 key 的那个，落到可用模型上。
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::keyless"),
                    test_model_api_config("provider-a::usable"),
                ],
                "",
            ),
        )
        .expect("write config with usable model");
        let mut broken = state_read_config_cached(&state).expect("config");
        broken.api_configs[0].api_key = String::new();
        assert_eq!(
            resolve_effective_conversation_model(&state, &broken, &conversation.id).as_deref(),
            Some("provider-a::usable"),
            "缺 key 的聊天模型排在最前面也不能被选成兜底终点"
        );
    }

    #[test]
    fn set_conversation_preferred_model_should_reject_role_sentinel() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config("provider-a::one"),
                    test_model_api_config("provider-a::two"),
                ],
                "provider-a::two",
            ),
        )
        .expect("write config");
        let conversation = persist_session_with_model(
            &state,
            "conversation-sentinel-rejected",
            CONVERSATION_KIND_CHAT,
            "provider-a::one",
        );
        // 若放行，role:expert 会展开成 provider-a::two 并固化写入，
        // 这个会话从此再也跟不上兜底值的变化。
        let err = set_conversation_preferred_model_inner(
            SetConversationPreferredModelInput {
                conversation_id: conversation.id.clone(),
                preferred_api_config_id: Some("role:expert".to_string()),
            },
            &state,
        )
        .expect_err("role:expert 必须被拒绝");
        assert!(err.contains("哨兵"), "{err}");
        assert_eq!(
            stored_conversation_model(&state, &conversation.id).as_deref(),
            Some("provider-a::one"),
            "拒绝后不得改动会话模型"
        );
    }

    #[test]
    fn has_usable_text_llm_should_not_depend_on_expert_model() {
        let mut config = AppConfig::default();
        config.api_configs = vec![test_model_api_config("provider-a::only")];
        config.expert_api_config_id = String::new();
        assert!(
            has_usable_text_llm(&config),
            "专家模型为空但存在可用聊天文本模型时不能判定为不可用，否则会把人踢回设置页"
        );
    }

    #[test]
    fn empty_roster_hint_should_list_names_and_point_to_config_tool() {
        // 没队员时回执要同时给出「有哪些人格可用」和「不合适就自己造一个」这两件事。
        let hint = empty_roster_hint(vec![
            DelegateTeammateEntry { name: "副手".to_string(), external_agent_id: None, subagent: false },
            DelegateTeammateEntry { name: "甲".to_string(), external_agent_id: None, subagent: false },
        ])
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();

        assert_eq!(
            hint.get("availableTeammates"),
            Some(&serde_json::json!(["副手", "甲"]))
        );
        let notice = hint
            .get("notice")
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(notice.contains("config tool"), "提示要指向 config 工具：{notice}");
        assert!(notice.contains("recruit"), "提示要说明能被招募：{notice}");
        assert!(
            notice.contains("Only subagents above can take a delegate directly"),
            "提示必须说清只有子智能体能直接接受委托：{notice}"
        );
        assert!(
            !notice.contains("Each persona above can take a delegate directly"),
            "旧文案「每个上面的人格都能直接委托」已不为真：{notice}"
        );
        assert!(
            hint.get("availableExternalTeammates").is_none(),
            "没有外部智能体时不该出现外部那一组"
        );
    }

    #[test]
    fn empty_roster_hint_should_group_external_agents_separately() {
        // 外部智能体单独一组，但只写名字：重名时 id 是区分手段，不该成为常态噪音。
        let hint = empty_roster_hint(vec![
            DelegateTeammateEntry { name: "副手".to_string(), external_agent_id: None, subagent: false },
            DelegateTeammateEntry {
                name: "小码".to_string(),
                external_agent_id: Some("ext-codex".to_string()),
                subagent: false,
            },
        ])
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();

        assert_eq!(
            hint.get("availableTeammates"),
            Some(&serde_json::json!(["副手"]))
        );
        assert_eq!(
            hint.get("availableExternalTeammates"),
            Some(&serde_json::json!(["小码"]))
        );
    }

    #[test]
    fn empty_roster_hint_should_only_point_to_config_tool_when_no_persona_left() {
        // 一个人格都不剩时不能再叫它「看上面」，只剩新建这一条路。
        let hint = empty_roster_hint(Vec::new())
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();

        assert!(hint.get("availableTeammates").is_none());
        let notice = hint
            .get("notice")
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(notice.contains("config tool"));
        assert!(!notice.contains("above"), "没有名单时不能再说「上面」：{notice}");
    }

    #[test]
    fn team_model_share_should_default_to_leader_model() {
        let state = team_test_state();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config_with_short_id("provider-a::leader-shared", 2),
                    test_model_api_config_with_short_id("provider-a::member-old", 1),
                ],
                "",
            ),
        )
        .expect("write config");
        let leader = persist_session_with_model(
            &state,
            "conversation-share-leader",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader-shared",
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        conversation_service_v2()
            .set_preferred_api_config_id(&state, &member_id, Some("provider-a::member-old".to_string()))
            .expect("set member model");

        // 不传短 ID：推队长自己当前生效的模型。
        let shared = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect("share leader model");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-a::leader-shared")
        );
        assert_eq!(
            shared["previousModelApiConfigId"].as_str(),
            Some("provider-a::member-old")
        );
        assert_eq!(shared["effectiveTiming"].as_str(), Some("next_dispatch"));
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-a::leader-shared"),
            "推送后队员会话必须真的被写入"
        );

        // 换模型是静默操作：队员会话里不该多出任何通知。
        let conversation = conversation_service_v2()
            .get_conversation_prompt_context(&state, &member_id)
            .expect("read member conversation");
        let noticed = conversation.messages.iter().any(|message| {
            message.parts.iter().any(|part| match part {
                MessagePart::Text { text, .. } => text.contains("队长把你使用的模型换成了"),
                _ => false,
            })
        });
        assert!(!noticed, "推模型不该给队员留任何消息");

        // 带短 ID：推那条指定的模型，而不是队长自己的。
        let switched = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: Some(1),
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect("share by short id");
        assert_eq!(
            switched["modelApiConfigId"].as_str(),
            Some("provider-a::member-old"),
            "短 ID 必须落到对应的模型条目"
        );
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-a::member-old")
        );

        // 队员正在跑：当前轮不受影响，生效时机必须说清楚。
        set_conversation_runtime_state(&state, &member_id, MainSessionState::AssistantStreaming)
            .expect("mark member busy");
        let shared = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect("share leader model while busy");
        assert_eq!(
            shared["effectiveTiming"].as_str(),
            Some("after_current_round"),
            "队员忙碌时必须告诉队长下一轮才生效"
        );
    }

    #[test]
    fn team_info_should_report_leader_and_member_models() {
        let state = team_test_state();
        let mut config = test_model_config(
            vec![
                test_model_api_config("provider-a::leader"),
                test_model_api_config("provider-a::shared"),
            ],
            "",
        );
        config.api_providers[0].id = "provider-a".to_string();
        config.api_providers[0].name = "某某供应商".to_string();
        state_write_config_cached(&state, &config).expect("write config");
        let leader = persist_session_with_model(
            &state,
            "conversation-info-models",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader",
        );
        // 一名队员显式设过模型（模拟 share 推过），一名没设过（清掉招募时的快照）。
        let shared_member = recruit_member(&state, &leader.id, "李工");
        let shared_id = shared_member["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        conversation_service_v2()
            .set_preferred_api_config_id(
                &state,
                &shared_id,
                Some("provider-a::shared".to_string()),
            )
            .expect("set member model");
        let unset_member = recruit_member(&state, &leader.id, "王工");
        let unset_id = unset_member["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        conversation_service_v2()
            .set_preferred_api_config_id(&state, &unset_id, None)
            .expect("clear member model");

        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");

        // 队长显式设过：不标继承，值正确；模型名取 api_configs 的 name、供应商名反查。
        assert_eq!(info["leaderModel"]["inherited"].as_bool(), Some(false), "{info}");
        assert_eq!(
            info["leaderModel"]["apiConfigId"].as_str(),
            Some("provider-a::leader")
        );
        assert_eq!(info["leaderModel"]["providerName"].as_str(), Some("某某供应商"));
        assert_eq!(
            info["leaderModel"]["modelName"].as_str(),
            Some("provider-a/leader"),
            "夹具的 name 就是 id 把 :: 换成 /，锁定 modelName 取 name 不取片段"
        );

        let members = info["members"].as_array().expect("members");
        let by_id = |id: &str| {
            members
                .iter()
                .find(|entry| entry["conversationId"].as_str() == Some(id))
                .expect("member entry")
        };
        let shared_entry = by_id(&shared_id);
        assert_eq!(
            shared_entry["model"]["inherited"].as_bool(),
            Some(false),
            "{shared_entry}"
        );
        assert_eq!(
            shared_entry["model"]["apiConfigId"].as_str(),
            Some("provider-a::shared")
        );
        let unset_entry = by_id(&unset_id);
        assert_eq!(
            unset_entry["model"]["inherited"].as_bool(),
            Some(true),
            "{unset_entry}"
        );
        assert_eq!(
            unset_entry["model"]["apiConfigId"].as_str(),
            info["leaderModel"]["apiConfigId"].as_str(),
            "没设过的队员给的是队长生效值"
        );

        // 队长自己也没设过：leaderModel 标继承、值不留空（生效链第一个可用模型）。
        conversation_service_v2()
            .set_preferred_api_config_id(&state, &leader.id, None)
            .expect("clear leader model");
        let info = builtin_team_info(
            &state,
            &team_session_id(&leader.id),
            TeamInfoToolArgs { scope: None },
        )
        .expect("team info");
        assert_eq!(info["leaderModel"]["inherited"].as_bool(), Some(true), "{info}");
        assert_eq!(
            info["leaderModel"]["apiConfigId"].as_str(),
            Some("provider-a::leader"),
            "队长没设过时生效值是第一个可用模型，不能留空"
        );
    }

    #[test]
    fn team_model_share_should_reject_unpushable_models() {
        let state = team_test_state();
        let mut no_key = test_model_api_config_with_short_id("provider-a::no-key", 6);
        no_key.api_key = String::new();
        state_write_config_cached(
            &state,
            &test_model_config(
                vec![
                    test_model_api_config_with_short_id("provider-a::leader-shared", 2),
                    test_embedding_api_config("provider-a::embedding"),
                    no_key,
                ],
                "",
            ),
        )
        .expect("write config");
        let leader = persist_session_with_model(
            &state,
            "conversation-share-leader-invalid",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader-shared",
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let before = stored_conversation_model(&state, &member_id);

        // embedding 条目没有短 ID：自己占一个，用它验「不可聊天文本」这条。
        {
            let mut config = state_read_config_cached(&state).expect("read config");
            let embedding = config
                .api_configs
                .iter_mut()
                .find(|api| api.id == "provider-a::embedding")
                .expect("embedding config");
            embedding.short_id = Some(5);
            state_write_config_cached(&state, &config).expect("write config with embedding short id");
        }

        let err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: Some(5),
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect_err("embedding 模型必须被拒绝");
        assert!(
            err.contains("embedding") && err.contains("没有能聊天的端点"),
            "embedding 模型不能推，报错要说清原因：{err}"
        );

        let err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: Some(99),
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect_err("不存在的短 ID 必须被拒绝");
        assert!(err.contains("没有短 ID 为 99"), "{err}");

        let err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: Some(6),
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect_err("没有 key 的模型必须被拒绝");
        assert!(
            err.contains("不可推") && err.contains("API key"),
            "没有 key 的模型拒绝原因要能看懂：{err}"
        );

        let err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("不存在的角色".to_string()),
                model_short_id: None,
                conversation_id: None,
                provider: None,
                model: None,
                reasoning_effort: None,
            },
        )
        .expect_err("非本队成员必须被拒绝");
        assert!(err.contains("队伍里没有「不存在的角色」"), "{err}");

        // 四次拒绝都不能改到队员会话上的模型。
        assert_eq!(
            stored_conversation_model(&state, &member_id),
            before,
            "拒绝推送时必须一点状态都不留"
        );
    }

    #[test]
    fn team_model_action_should_reject_unknown_action() {
        let state = team_test_state();
        let leader = persist_session_with_model(
            &state,
            "conversation-share-leader-action",
            CONVERSATION_KIND_CHAT,
            "provider-a::leader-shared",
        );
        let err = test_runtime()
            .block_on(builtin_team_model(
                &state,
                &team_session_id(&leader.id),
                TeamModelToolArgs {
                    action: "delete".to_string(),
                    role: None,
                    model_short_id: None,
                    conversation_id: None,
                    provider: None,
                    model: None,
                    reasoning_effort: None,
                },
            ))
            .expect_err("未知 action 必须被拒绝");
        assert!(err.contains("action 只能是 list 或 share"), "{err}");
    }

    /// 推模型档位测试夹具：OpenAI 协议，展开出六档端点（none..max）。
    fn team_effort_test_config(
        provider_id: &str,
        provider_name: &str,
        model_name: &str,
        model_short_id: u64,
    ) -> AppConfig {
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: provider_id.to_string(),
            short_id: Some(13),
            name: provider_name.to_string(),
            request_format: RequestFormat::OpenAI,
            api_keys: vec!["k".to_string()],
            models: vec![ApiModelConfig {
                model: model_name.to_string(),
                short_id: Some(model_short_id),
                ..Default::default()
            }],
            ..Default::default()
        }];
        expand_api_configs_from_providers(&mut config);
        config.expert_api_config_id = config
            .api_configs
            .first()
            .map(|api| api.id.clone())
            .unwrap_or_default();
        config
    }

    /// list 不展示思考等级：各协议可选档位一致，是 AI 自己知道的常识；档位只从 share 的
    /// reasoning_effort 指定（见 share 测试）。models 与 others 的条目都不该出现档位字段。
    #[test]
    fn team_model_list_should_not_list_reasoning_efforts() {
        let state = team_test_state();
        let mut config = team_effort_test_config(
            "provider-effort-list",
            "思考供应商",
            "effort-listed-model",
            72,
        );
        config.api_providers[0].models.push(ApiModelConfig {
            model: "effort-other-model".to_string(),
            short_id: Some(73),
            ..Default::default()
        });
        expand_api_configs_from_providers(&mut config);
        state_write_config_cached(&state, &config).expect("write config");
        let loaded = state_read_config_cached(&state).expect("read config");
        let listed_endpoint = loaded
            .api_configs
            .iter()
            .find(|api| api.id == "provider-effort-list::effort-listed-model::medium")
            .expect("medium endpoint")
            .id
            .clone();
        let resolved = resolve_api_config(&loaded, Some(&listed_endpoint)).expect("resolve");
        let provider_key = usage_provider_key_from_api_config(&resolved);
        model_health_record_success(&provider_key, "effort-listed-model");

        let listed = builtin_team_model_list(&state).expect("list");
        let ranked = listed["models"]
            .as_array()
            .expect("models")
            .iter()
            .find(|item| item["modelName"] == "effort-listed-model")
            .expect("有请求记录的模型必须出现在 models");
        let other = listed["others"]
            .as_array()
            .expect("others")
            .iter()
            .find(|item| item["modelName"] == "effort-other-model")
            .expect("无记录的已配置模型必须出现在 others");
        for (item, label) in [(ranked, "models"), (other, "others")] {
            assert!(
                item.get("reasoningEfforts").is_none(),
                "{label} 条目不该列出思考等级：{item}"
            );
            assert!(
                item.get("defaultReasoningEffort").is_none(),
                "{label} 条目不该带默认档字段：{item}"
            );
        }
    }

    /// share 必须能指定思考等级：指定落到对应端点，不指定落 medium，非法档位报错不静默降档。
    #[test]
    fn team_model_share_should_honor_reasoning_effort() {
        let state = team_test_state();
        let config = team_effort_test_config(
            "provider-effort-share",
            "思考供应商",
            "effort-share-model",
            81,
        );
        state_write_config_cached(&state, &config).expect("write config");
        let leader_endpoint = "provider-effort-share::effort-share-model::xhigh".to_string();
        let leader = persist_session_with_model(
            &state,
            "conversation-effort-leader",
            CONVERSATION_KIND_CHAT,
            &leader_endpoint,
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let share = |short_id: Option<u64>,
                     provider: Option<&str>,
                     model: Option<&str>,
                     effort: Option<&str>| {
            builtin_team_model_share(
                &state,
                &team_session_id(&leader.id),
                &TeamModelToolArgs {
                    action: "share".to_string(),
                    role: Some("李工".to_string()),
                    model_short_id: short_id,
                    provider: provider.map(str::to_string),
                    model: model.map(str::to_string),
                    conversation_id: None,
                    reasoning_effort: effort.map(str::to_string),
                },
            )
        };
        // 按名字 + 指定档位。
        let shared = share(
            None,
            Some("思考供应商"),
            Some("effort-share-model"),
            Some("high"),
        )
        .expect("share with effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::high")
        );
        assert_eq!(shared["reasoningEffort"].as_str(), Some("high"));
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some("provider-effort-share::effort-share-model::high")
        );
        // 大小写不敏感：模型名与档位换个写法照样命中同一条端点（写回的是配置里的原始 id）。
        let shared = share(
            None,
            Some("思考供应商"),
            Some("EFFORT-SHARE-MODEL"),
            Some("HIGH"),
        )
        .expect("share with uppercase model and effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::high")
        );
        assert_eq!(shared["reasoningEffort"].as_str(), Some("high"));
        // 按名字、不指定档位：落 medium（不是 none）。
        let shared = share(None, Some("思考供应商"), Some("effort-share-model"), None)
            .expect("share default effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::medium"),
            "不指定档位必须落 medium，不能静默落最低档 none"
        );
        // 短 ID + 档位；短 ID 不带档位同样落 medium。
        let shared = share(Some(81), None, None, Some("low")).expect("share short id with effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::low")
        );
        let shared = share(Some(81), None, None, None).expect("share short id default effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::medium")
        );
        // 非法档位：报错并列出可用档位，队员模型保持不变。
        let before = stored_conversation_model(&state, &member_id);
        let err = share(
            None,
            Some("思考供应商"),
            Some("effort-share-model"),
            Some("ultra"),
        )
        .expect_err("非法档位必须报错");
        assert!(err.contains("没有思考等级「ultra」"), "{err}");
        assert!(
            err.contains("none / low / medium / high / xhigh / max"),
            "{err}"
        );
        assert_eq!(
            stored_conversation_model(&state, &member_id),
            before,
            "报错不得改队员模型"
        );
        // 省略模型推队长当前模型：不传档位保持队长当前档位（xhigh）。
        let shared = share(None, None, None, None).expect("share leader model");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some(leader_endpoint.as_str())
        );
        assert_eq!(shared["reasoningEffort"].as_str(), Some("xhigh"));
        // 省略模型但指定档位：换成该档。
        let shared =
            share(None, None, None, Some("none")).expect("share leader model with effort");
        assert_eq!(
            shared["modelApiConfigId"].as_str(),
            Some("provider-effort-share::effort-share-model::none")
        );
    }

    /// 窗口选择的三条分支：24 小时有数据用它；空就退 7 天；再空就是 empty。
    #[test]
    fn team_model_window_should_prefer_realtime_then_persisted_then_empty() {
        let row = |name: &str| {
            let mut counters = ModelHealthCounters::default();
            counters.add_success();
            ModelHealthRanking {
                provider_key: "provider-window".to_string(),
                model_name: name.to_string(),
                counters,
            }
        };

        let (window, rows) = team_model_pick_window(vec![row("实时")], vec![row("落盘")]);
        assert_eq!(window, "24h", "24 小时有数据就不该去看落盘");
        assert_eq!(rows[0].model_name, "实时");

        let (window, rows) = team_model_pick_window(Vec::new(), vec![row("落盘")]);
        assert_eq!(window, "7d", "24 小时空才退到 7 天");
        assert_eq!(rows[0].model_name, "落盘");

        let (window, rows) = team_model_pick_window(Vec::new(), Vec::new());
        assert_eq!(window, "empty");
        assert!(rows.is_empty(), "都没记录就只能返回空");
    }

    /// 空回执要把「最近没有成功记录」说出来，不能给个空数组让人自己猜。
    #[test]
    fn team_model_empty_result_should_say_no_recent_success() {
        let result = team_model_empty_result();
        assert_eq!(result["window"].as_str(), Some("empty"));
        assert!(result["models"].as_array().expect("models").is_empty());
        let note = result["note"].as_str().unwrap_or_default();
        assert!(note.contains("最近没有成功记录"), "{note}");
    }

    /// 7 天兜底直接读落盘桶：内存态在这里一定是空的，读不到就说明落盘链路断了。
    #[test]
    fn model_health_seven_day_snapshot_should_read_persisted_buckets() {
        let state = test_chat_runtime_state();
        let hour_index = now_utc().unix_timestamp() / 3600 - 24 * 3;
        message_store::model_health_bucket_upsert(
            &state.data_path,
            hour_index,
            "provider-persist",
            "model-persist",
            &[10, 9, 0, 0, 0, 0, 1, 0, 0],
        )
        .expect("write bucket");

        let rows = model_health_snapshot_7d(&state).expect("snapshot 7d");
        let row = rows
            .iter()
            .find(|row| {
                row.provider_key == "provider-persist" && row.model_name == "model-persist"
            })
            .expect("落盘桶必须能被 7 天查询读到");
        assert_eq!(row.counters.requests, 10);
        assert_eq!(row.counters.success, 9);
        assert_eq!(row.counters.network, 1, "失败类别要原样带回来");
    }

    /// 列表项要带供应商名、两个短 ID、次数、token，并且把配置类失败单列出来。
    /// 供应商名与内部键必须分开：文案里只出现显示名 + 短 ID，不出现 api-provider-xxx。
    #[test]
    fn team_model_list_should_expose_short_id_and_excluded_failures() {
        let state = team_test_state();
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "provider-a".to_string(),
            short_id: Some(11),
            name: "某某供应商".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![ApiModelConfig {
                model: "listed-model".to_string(),
                short_id: Some(7),
                display_name: String::new(),
                deprecated: false,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }],
            failure_retry_count: 0,
            client_user_agent: None,
        }];
        config.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut config);
        config.expert_api_config_id = config
            .api_configs
            .first()
            .map(|api| api.id.clone())
            .unwrap_or_default();
        state_write_config_cached(&state, &config).expect("write config");
        let loaded = state_read_config_cached(&state).expect("read config");
        let listed_endpoint = loaded
            .api_configs
            .iter()
            .find(|api| api.model == "listed-model")
            .expect("listed endpoint")
            .id
            .clone();
        let resolved = resolve_api_config(&loaded, Some(&listed_endpoint)).expect("resolve");
        let provider_key = usage_provider_key_from_api_config(&resolved);
        model_health_record_success(&provider_key, "listed-model");
        model_health_record_failure(&provider_key, "listed-model", "401 Unauthorized");

        let listed_result = builtin_team_model_list(&state).expect("list");
        let models = listed_result["models"].as_array().expect("models");
        let item = models
            .iter()
            .find(|item| item["modelName"] == "listed-model")
            .expect("刚造的模型必须出现在列表里");
        assert!(item.get("shortId").is_none(), "旧的 shortId 字段已删，只留 modelShortId");
        assert_eq!(item["modelShortId"].as_u64(), Some(7));
        assert_eq!(item["providerShortId"].as_u64(), Some(11), "供应商短 ID 要带上");
        assert_eq!(
            item["providerName"].as_str(),
            Some("某某供应商"),
            "给模型看的是界面上的供应商名，不是内部键"
        );
        assert!(
            item.get("provider").is_none(),
            "内部 provider_key 不许进 list 输出：{:?}",
            item.get("provider")
        );
        assert_eq!(item["requests"].as_u64(), Some(2));
        assert_eq!(item["pushable"].as_bool(), Some(true));
        let excluded = listed_result["excluded"].as_array().expect("excluded");
        assert!(
            excluded
                .iter()
                .any(|item| item["modelName"] == "listed-model"
                    && item["providerName"] == "某某供应商"
                    && item["authFailures"].as_u64() == Some(1)),
            "鉴权失败必须单列，不能被算进成功率里：{excluded:?}"
        );
    }

    /// 根因回归锁：派生端点必须从持久的模型条目带出短 ID。
    /// 旧写法在展开时写死 None、端点又不落盘，号永远为空，team_model 恒不可推。
    #[test]
    fn api_config_expansion_should_carry_model_short_id() {
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "provider-carry".to_string(),
            short_id: Some(3),
            name: "带号供应商".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![ApiModelConfig {
                model: "carry-model".to_string(),
                short_id: Some(42),
                display_name: String::new(),
                deprecated: false,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }],
            failure_retry_count: 0,
            client_user_agent: None,
        }];
        config.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut config);
        let endpoint = config
            .api_configs
            .iter()
            .find(|api| api.model == "carry-model")
            .expect("展开后必须有端点");
        assert_eq!(endpoint.short_id, Some(42), "端点必须带出模型条目的短 ID");
        assert_eq!(
            config.api_providers[0].models[0].short_id,
            Some(42),
            "providers 层的模型条目才是短 ID 的持久来源"
        );
    }

    /// 三合一：界面那串「供应商名 / 模型名」必须能直接推过去，不必先查短 ID。
    #[test]
    fn team_model_share_should_accept_provider_and_model_names() {
        let state = team_test_state();
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "provider-named".to_string(),
            short_id: Some(9),
            name: " 界面供应商 ".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![
                ApiModelConfig {
                    model: "named-model".to_string(),
                    short_id: Some(21),
                    display_name: String::new(),
                    deprecated: false,
                    enable_image: false,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: true,
                    reasoning_efforts: vec![default_reasoning_effort()],
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                },
                ApiModelConfig {
                    model: "other-model".to_string(),
                    short_id: Some(22),
                    display_name: String::new(),
                    deprecated: false,
                    enable_image: false,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: true,
                    reasoning_efforts: vec![default_reasoning_effort()],
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                },
            ],
            failure_retry_count: 0,
            client_user_agent: None,
        }];
        config.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut config);
        config.expert_api_config_id = config
            .api_configs
            .first()
            .map(|api| api.id.clone())
            .unwrap_or_default();
        state_write_config_cached(&state, &config).expect("write config");
        let leader_endpoint = state_read_config_cached(&state)
            .expect("read config")
            .api_configs
            .iter()
            .find(|api| api.model == "other-model")
            .expect("leader endpoint")
            .id
            .clone();
        let leader = persist_session_with_model(
            &state,
            "conversation-share-named-leader",
            CONVERSATION_KIND_CHAT,
            &leader_endpoint,
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();

        // 界面那串字 + 前后空格：必须直接推到位。
        let shared = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                provider: Some(" 界面供应商 ".to_string()),
                model: Some(" named-model ".to_string()),
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect("share by names");
        let target_id = shared["modelApiConfigId"].as_str().expect("target id");
        let loaded = state_read_config_cached(&state).expect("read config");
        let target = loaded
            .api_configs
            .iter()
            .find(|api| api.id == target_id)
            .expect("target endpoint");
        assert_eq!(target.model, "named-model", "按名推必须落到 named-model");
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some(target_id),
            "按名推送后队员会话必须真的被写入"
        );

        // 供应商短 ID 写法（#N）也必须能到同一条。
        let switched = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                provider: Some(" #9 ".to_string()),
                model: Some("other-model".to_string()),
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect("share by provider short id");
        let switched_target = switched["modelApiConfigId"]
            .as_str()
            .expect("switched target");
        let switched_api = state_read_config_cached(&state)
            .expect("read config")
            .api_configs
            .into_iter()
            .find(|api| api.id == switched_target)
            .expect("switched endpoint");
        assert_eq!(switched_api.model, "other-model");
    }

    /// 同名供应商各有同名模型时，按名推必须报错并把候选说清楚，不许默默选第一条。
    #[test]
    fn team_model_share_should_report_ambiguous_named_match() {
        let state = team_test_state();
        let provider = |pid: &str, short_id: u64| ApiProviderConfig {
            id: pid.to_string(),
            short_id: Some(short_id),
            name: "同名供应商".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![ApiModelConfig {
                model: "shared-model".to_string(),
                short_id: Some(short_id * 10),
                display_name: String::new(),
                deprecated: false,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }],
            failure_retry_count: 0,
            client_user_agent: None,
        };
        let mut config = AppConfig::default();
        config.api_providers = vec![provider("provider-dup-a", 31), provider("provider-dup-b", 32)];
        config.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut config);
        config.expert_api_config_id = config
            .api_configs
            .first()
            .map(|api| api.id.clone())
            .unwrap_or_default();
        state_write_config_cached(&state, &config).expect("write config");
        let leader_endpoint = state_read_config_cached(&state)
            .expect("read config")
            .api_configs
            .first()
            .expect("leader endpoint")
            .id
            .clone();
        let leader = persist_session_with_model(
            &state,
            "conversation-share-ambiguous-leader",
            CONVERSATION_KIND_CHAT,
            &leader_endpoint,
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        conversation_service_v2()
            .set_preferred_api_config_id(
                &state,
                &member_id,
                Some(leader_endpoint.clone()),
            )
            .expect("preset member model");
        let before = stored_conversation_model(&state, &member_id);

        let err = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                provider: Some("同名供应商".to_string()),
                model: Some("shared-model".to_string()),
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect_err("同名歧义必须被拒绝");
        assert!(err.contains("匹配到多条"), "歧义要说清：{err}");
        assert!(err.contains("请改用短 ID"), "歧义要给出路：{err}");
        assert!(err.contains("#31") && err.contains("#32"), "候选要列出两个短 ID：{err}");
        assert!(
            err.contains("不要任选一条"),
            "歧义必须明说不要任选一条：{err}"
        );
        assert!(
            err.contains("模型短 ID #310") && err.contains("模型短 ID #320"),
            "候选要带模型短 ID：{err}"
        );
        assert_eq!(
            stored_conversation_model(&state, &member_id),
            before,
            "歧义拒绝时不能改队员模型"
        );
    }

    /// 可推判据按凭据的实际来源分三支：普通供应商看 api_keys（空白不算数），
    /// Codex 自定义 URL 看 codex_custom_api_key（没有就点名原因），OAuth/本地登录类标「推送时校验」。
    /// 模型停用与模型不在列表是两种不同的事，文案必须分开。
    #[test]
    fn team_model_pushable_label_should_use_actual_credential_source() {
        fn model(model_name: &str, deprecated: bool) -> ApiModelConfig {
            ApiModelConfig {
                model: model_name.to_string(),
                short_id: Some(1),
                display_name: String::new(),
                deprecated,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }
        }
        fn provider(
            id: &str,
            format: RequestFormat,
            auth_mode: &str,
            api_keys: Vec<String>,
            custom_key: Option<String>,
            models: Vec<ApiModelConfig>,
        ) -> ApiProviderConfig {
            ApiProviderConfig {
                id: id.to_string(),
                short_id: Some(1),
                name: id.to_string(),
                deprecated: false,
                request_format: format,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://api.openai.com/v1".to_string(),
                login_provider: String::new(),
                codex_auth_mode: auth_mode.to_string(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: None,
                codex_custom_api_key: custom_key,
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                api_keys,
                key_cursor: 0,
                cached_model_options: Vec::new(),
                models,
                failure_retry_count: 0,
                client_user_agent: None,
            }
        }
        let chat = |deprecated: bool| vec![model("chat-model", deprecated)];
        let with = |provider: ApiProviderConfig| {
            let mut config = AppConfig::default();
            config.api_providers = vec![provider];
            config
        };

        // Codex 自定义 URL：真正的凭据是 codex_custom_api_key，不能拿 api_keys 一把尺量到底。
        let config = with(provider(
            "codex-custom",
            RequestFormat::Codex,
            CODEX_AUTH_MODE_CUSTOM_URL,
            vec!["ordinary-key".to_string()],
            None,
            chat(false),
        ));
        assert_eq!(
            team_model_pushable_label(&config, "codex-custom", "chat-model"),
            "未配置 Codex 自定义密钥"
        );
        let config = with(provider(
            "codex-custom",
            RequestFormat::Codex,
            CODEX_AUTH_MODE_CUSTOM_URL,
            Vec::new(),
            Some("sk-custom".to_string()),
            chat(false),
        ));
        assert_eq!(team_model_pushable_label(&config, "codex-custom", "chat-model"), "可推");

        // Codex 登录类：不替运行时断言，只标注推送时校验。
        let config = with(provider(
            "codex-local",
            RequestFormat::Codex,
            CODEX_AUTH_MODE_READ_LOCAL,
            Vec::new(),
            None,
            chat(false),
        ));
        assert_eq!(
            team_model_pushable_label(&config, "codex-local", "chat-model"),
            "可推（登录凭证在推送时校验）"
        );

        // 普通供应商：api_keys 全空白算没有可用密钥。
        let config = with(provider(
            "plain",
            RequestFormat::OpenAI,
            CODEX_AUTH_MODE_READ_LOCAL,
            vec!["   ".to_string()],
            None,
            chat(false),
        ));
        assert_eq!(
            team_model_pushable_label(&config, "plain", "chat-model"),
            "供应商没有可用的密钥"
        );

        // 模型停用 vs 不在列表：两种事，两个原因。
        let config = with(provider(
            "plain",
            RequestFormat::OpenAI,
            CODEX_AUTH_MODE_READ_LOCAL,
            vec!["k".to_string()],
            None,
            chat(true),
        ));
        assert_eq!(team_model_pushable_label(&config, "plain", "chat-model"), "该模型已停用");
        assert_eq!(
            team_model_pushable_label(&config, "plain", "ghost-model"),
            "该模型已不在供应商的模型列表里"
        );
    }

    /// share 只传一半（只有 provider 或只有 model）必须按实际传入动态生成缺失项，
    /// 不能笼统一句「都缺少」把已经给了的那半也说成没给。
    #[test]
    fn team_model_share_should_report_missing_half_of_named_target() {
        let state = team_test_state();
        let mut config = AppConfig::default();
        config.api_providers = vec![ApiProviderConfig {
            id: "provider-half".to_string(),
            short_id: Some(41),
            name: "唯一供应商".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![ApiModelConfig {
                model: "only-model".to_string(),
                short_id: Some(410),
                display_name: String::new(),
                deprecated: false,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }],
            failure_retry_count: 0,
            client_user_agent: None,
        }];
        config.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut config);
        config.expert_api_config_id = config
            .api_configs
            .first()
            .map(|api| api.id.clone())
            .unwrap_or_default();
        state_write_config_cached(&state, &config).expect("write config");
        let leader_endpoint = state_read_config_cached(&state)
            .expect("read config")
            .api_configs
            .first()
            .expect("leader endpoint")
            .id
            .clone();
        let leader = persist_session_with_model(
            &state,
            "conversation-share-half-leader",
            CONVERSATION_KIND_CHAT,
            &leader_endpoint,
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        conversation_service_v2().set_preferred_api_config_id(
            &state,
            &member_id,
            Some(leader_endpoint.clone()),
        ).expect("preset member model");
        let before = stored_conversation_model(&state, &member_id);

        let only_provider = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                provider: Some("唯一供应商".to_string()),
                model: None,
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect_err("只传 provider 必须被拒绝");
        assert!(only_provider.contains("缺少 model"), "缺一半要点名缺的是哪半：{only_provider}");
        assert!(only_provider.contains("唯一供应商"), "已给的那半要原样回显：{only_provider}");

        let only_model = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: None,
                provider: None,
                model: Some("only-model".to_string()),
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect_err("只传 model 必须被拒绝");
        assert!(only_model.contains("缺少 provider"), "缺一半要点名缺的是哪半：{only_model}");
        assert!(only_model.contains("only-model"), "已给的那半要原样回显：{only_model}");
        assert_eq!(
            stored_conversation_model(&state, &member_id),
            before,
            "缺一半被拒时不能改队员模型"
        );
    }

    /// list 回执投影必须把模型短 ID 打出来（界面、list、share 三合一的同一串标识），
    /// 标题不得再把「近期有请求记录」说成「可用模型」，空供应商短 ID 不许外露成 `#-`。
    #[test]
    fn team_model_list_receipt_should_include_model_short_id() {
        let value = serde_json::json!({
            "window": "24h",
            "models": [{
                "providerShortId": 11,
                "providerName": "某某供应商",
                "modelName": "listed-model",
                "modelShortId": 7,
                "successRate": 1.0,
                "requests": 2,
                "pushable": true,
            }],
            "excluded": [],
        });
        let text = provider_tool_output_from_value("team_model", &value);
        assert!(text.contains("（模型短 ID #7）"), "回执必须带模型短 ID：{text}");
        assert!(text.contains("近期有请求记录的模型 1 个"), "标题口径要对：{text}");
        assert!(text.contains("provider=\"#短ID\""), "下一步要写 #短ID 写法：{text}");
        assert!(text.contains("不要传 #-"), "要明说不要传 #-：{text}");
        assert!(!text.contains("- #-"), "空短 ID 不许以 #- 外露在条目行上：{text}");

        let empty = serde_json::json!({"window": "empty", "models": [], "excluded": []});
        let text = provider_tool_output_from_value("team_model", &empty);
        assert!(text.contains("不代表可推范围"), "空列表要说清不代表可推范围：{text}");
        assert!(!text.contains("需先让该模型产生成功请求"), "旧前提句不得残留：{text}");
    }

    /// 保存链回归锁（P1/P2-2）：库里已有短 ID 的配置，前端回传时不带 shortId，
    /// 走 `inherit_or_assign_config_short_ids` 继承后写盘进缓存，
    /// 缓存里的端点必须带回模型短 ID、盘上供应商文件里必须真有 `shortId`，
    /// 且紧接着 `share(model_short_id)` 要能推成功。三步断链任何一步都会让招牌流程静默失效。
    #[test]
    fn config_save_without_short_ids_should_keep_short_id_pushable() {
        fn save_model(model_name: &str, short_id: u64) -> ApiModelConfig {
            ApiModelConfig {
                model: model_name.to_string(),
                short_id: Some(short_id),
                display_name: String::new(),
                deprecated: false,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                reasoning_efforts: vec![default_reasoning_effort()],
                temperature: 1.0,
                custom_temperature_enabled: false,
                context_window_tokens: 128_000,
                max_output_tokens: 4_096,
                custom_max_output_tokens_enabled: false,
            }
        }
        let state = team_test_state();
        let mut base = AppConfig::default();
        base.api_providers = vec![ApiProviderConfig {
            id: "provider-save".to_string(),
            short_id: Some(9),
            name: "保存供应商".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: vec![
                save_model("saved-model", 21),
                save_model("leader-model", 22),
            ],
            failure_retry_count: 0,
            client_user_agent: None,
        }];
        base.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut base);
        base.expert_api_config_id = base
            .api_configs
            .iter()
            .find(|api| api.model == "leader-model")
            .map(|api| api.id.clone())
            .unwrap_or_default();
        state_write_config_cached(&state, &base).expect("write base config");

        // 前端回传的载荷：shortId 全被剥掉，端点按无号状态展开。
        let mut payload = base.clone();
        for provider in payload.api_providers.iter_mut() {
            provider.short_id = None;
            for model in provider.models.iter_mut() {
                model.short_id = None;
            }
        }
        payload.api_configs = Vec::new();
        expand_api_configs_from_providers(&mut payload);

        // 保存链同款三步：读库里现行配置 → 继承/补号 → 写盘进缓存。
        let current = state_read_config_cached(&state).expect("read current config");
        inherit_or_assign_config_short_ids(&state, &current, &mut payload)
            .expect("inherit short ids on save");
        state_write_config_cached(&state, &payload).expect("write payload config");

        // 缓存端点必须带回模型短 ID，否则 share(model_short_id) 查到的恒是 None。
        let cached = state_read_config_cached(&state).expect("read cached config");
        let saved_endpoint = cached
            .api_configs
            .iter()
            .find(|api| api.model == "saved-model")
            .expect("saved endpoint");
        assert_eq!(saved_endpoint.short_id, Some(21), "保存后缓存端点必须带模型短 ID");
        let leader_endpoint = cached
            .api_configs
            .iter()
            .find(|api| api.model == "leader-model")
            .expect("leader endpoint")
            .id
            .clone();

        // 盘上供应商文件必须真有 shortId——只锁内存会放过「文件丢字段」这类退化。
        let provider_path = config_providers_dir(&state.config_path).join("provider-save.json");
        let text = std::fs::read_to_string(&provider_path)
            .unwrap_or_else(|err| panic!("读取 {} 失败：{err}", provider_path.display()));
        let file_value: Value =
            serde_json::from_str(&text).expect("供应商文件必须是合法 JSON");
        assert_eq!(
            file_value["shortId"].as_u64(),
            Some(9),
            "盘上供应商文件必须真有 shortId：{text}"
        );
        assert_eq!(
            file_value["models"]["saved-model"]["shortId"].as_u64(),
            Some(21),
            "盘上模型条目必须真有 shortId：{text}"
        );

        // 紧接着按模型短 ID 推送必须成功（这就是 P1 打断的招牌流程）。
        let leader = persist_session_with_model(
            &state,
            "conversation-save-share-leader",
            CONVERSATION_KIND_CHAT,
            &leader_endpoint,
        );
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"].as_str().expect("member id").to_string();
        let shared = builtin_team_model_share(
            &state,
            &team_session_id(&leader.id),
            &TeamModelToolArgs {
                action: "share".to_string(),
                role: Some("李工".to_string()),
                model_short_id: Some(21),
                provider: None,
                model: None,
                reasoning_effort: None,
                conversation_id: None,
            },
        )
        .expect("保存后按模型短 ID 推送必须成功");
        let target_id = shared["modelApiConfigId"].as_str().expect("target id");
        assert_eq!(
            stored_conversation_model(&state, &member_id).as_deref(),
            Some(target_id),
            "按短 ID 推送后队员会话必须真的被写入"
        );
    }

    // ==================== MCP 按需加载 ====================

    /// 工具 schema 缓存、MCP 运行状态与握手说明都是进程级全局单例，涉及它们的测试必须串行。
    ///
    /// `pai_tool_server` 的 HTTP 用例也写同一份全局 schema 缓存与 MCP 运行时状态，
    /// 借这把锁与本节用例互斥（只在本节内部自锁挡不住跨模块的并发刷新）。
    pub(crate) fn mcp_fold_test_guard() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn persist_test_mcp_server(
        state: &AppState,
        server_id: &str,
        server_name: &str,
        tools: Vec<McpToolDescriptor>,
    ) {
        let server = McpServerConfig {
            id: server_id.to_string(),
            name: server_name.to_string(),
            definition_json:
                r#"{"mcpServers":{"fold":{"command":"node","args":["server.js"]}}}"#.to_string(),
            updated_at: now_iso(),
            ..Default::default()
        };
        save_workspace_mcp_server(state, &server).expect("写入 MCP 服定义");
        save_workspace_mcp_server_policy(
            state,
            server_id,
            &McpToolPoliciesFile {
                server_id: server_id.to_string(),
                enabled: true,
                oauth_capable: false,
                tools: Vec::new(),
            },
        )
        .expect("写入 MCP 服策略");
        mcp_runtime_state_set(server_id, true, "ok", "", tools);
    }

    fn test_mcp_tool(tool_name: &str, compatibility_error: Option<&str>) -> McpToolDescriptor {
        McpToolDescriptor {
            tool_name: tool_name.to_string(),
            description: format!("{tool_name} 的官方工具描述"),
            enabled: true,
            compatibility_error: compatibility_error.map(str::to_string),
            member_name: "fold".to_string(),
            raw_tool_name: tool_name.trim_start_matches("fold_").to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        }
    }

    fn mcp_fold_test_setup() -> (AppState, AgentProfile, ApiConfig, AppConfig, Conversation) {
        // 握手说明是进程内全局缓存：上一个用例留下的说明会串到这里，
        // 让「没有说明时只写服名」这类断言读到别人的说明。每个用例从一个干净的点开始。
        mcp_server_instructions_remove("mcp-fold");
        let state = test_chat_runtime_state();
        persist_test_mcp_server(
            &state,
            "mcp-fold",
            "折叠测试服",
            vec![
                test_mcp_tool("fold_docs", None),
                test_mcp_tool("fold_search", None),
                test_mcp_tool(
                    "fold_broken",
                    Some("MCP 组成员名规范化后没有可用字符，工具无法挂载"),
                ),
            ],
        );
        let agent = default_agent();
        let mut selected_api = ApiConfig::default();
        selected_api.id = "api-mcp-fold".to_string();
        selected_api.name = "MCP 折叠测试模型".to_string();
        selected_api.request_format = RequestFormat::OpenAI;
        selected_api.enable_text = true;
        selected_api.enable_tools = true;
        selected_api.base_url = "https://api.openai.com/v1".to_string();
        selected_api.api_key = "k".to_string();
        selected_api.model = "gpt-4o-mini".to_string();
        let config = AppConfig {
            api_configs: vec![selected_api.clone()],
            api_providers: Vec::new(),
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(&state, &[agent.clone(), default_user_persona()])
            .expect("write agents");
        let conversation = build_conversation_record(
            &selected_api.id,
            &agent.id,
            "MCP 折叠测试",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        flush_pending_persists_blocking(&state).expect("flush conversation");
        refresh_global_tool_schema_cache(&state);
        (state, agent, selected_api, config, conversation)
    }

    fn mcp_fold_assembly(
        state: &AppState,
        agent: &AgentProfile,
        api: &ApiConfig,
        config: &AppConfig,
        conversation_id: &str,
    ) -> RuntimeToolAssembly {
        let session_id = format!("{}::{}", agent.id, conversation_id);
        test_runtime().block_on(assemble_runtime_tools(
            config,
            api,
            agent,
            Some(state),
            &session_id,
        ))
    }

    #[test]
    fn mcp_tools_should_stay_folded_until_gettool_records_them() {
        let _guard = mcp_fold_test_guard();
        let (state, agent, api, config, conversation) = mcp_fold_test_setup();

        let folded = mcp_fold_assembly(&state, &agent, &api, &config, &conversation.id);
        assert!(
            folded
                .tool_definitions
                .iter()
                .any(|tool| tool.name == "get_tool"),
            "内置 gettool 必须常驻"
        );
        assert!(
            !folded
                .tool_definitions
                .iter()
                .any(|tool| tool.name.starts_with("fold_")),
            "MCP 工具默认必须全折叠"
        );

        let directory = build_mcp_directory_block(&state, &agent).expect("目录应常驻");
        assert!(
            directory.lines().any(|line| line.trim() == "fold"),
            "目录缺少服名行：{directory}"
        );
        assert!(directory.contains("- fold_search"), "目录缺少工具名：{directory}");
        assert!(
            !directory.contains("fold_broken"),
            "schema 不兼容的工具不该进目录：{directory}"
        );

        let session_id = format!("{}::{}", agent.id, conversation.id);
        let gettool = BuiltinGetMcpTool {
            app_state: state.clone(),
            session_id,
            available_builtins: ["fetch".to_string()].into_iter().collect(),
            unavailable_builtin_reasons: Default::default(),
        };
        let recorded = test_runtime()
            .block_on(gettool.call_json(
                r#"{"tool_names":["fold_docs","fold_search"]}"#.to_string(),
            ))
            .expect("拿取调用不应失败");
        assert!(!recorded.is_error, "拿取失败：{}", recorded.output);
        assert!(recorded.output.contains("已启用以下工具"), "{}", recorded.output);

        let loaded = state_read_conversation_metadata_cached(&state, &conversation.id)
            .expect("读会话元数据")
            .loaded_mcp_tools()
            .to_vec();
        assert_eq!(
            loaded,
            vec!["fold_docs".to_string(), "fold_search".to_string()],
            "名单应按拿取顺序落库"
        );

        let unfolded = mcp_fold_assembly(&state, &agent, &api, &config, &conversation.id);
        let names: Vec<String> = unfolded
            .tool_definitions
            .iter()
            .map(|tool| tool.name.clone())
            .collect();
        assert_eq!(
            &names[names.len() - 2..],
            ["fold_docs".to_string(), "fold_search".to_string()],
            "MCP 工具应按拿取顺序追加在尾部：{names:?}"
        );
        assert!(!names.iter().any(|name| name == "fold_broken"));
    }

    #[test]
    fn mcp_directory_should_prefer_handshake_instructions() {
        let _guard = mcp_fold_test_guard();
        let (state, agent, _api, _config, _conversation) = mcp_fold_test_setup();
        mcp_server_instructions_set("mcp-fold", "官方握手说明：可以查询代码仓库文档。");

        let directory = build_mcp_directory_block(&state, &agent).expect("目录应常驻");

        assert!(
            directory.contains("fold：官方握手说明"),
            "目录服行应为服名：说明口径：{directory}"
        );
        assert!(
            !directory.contains("的官方工具描述"),
            "有握手说明时不该退回工具描述聚合：{directory}"
        );
    }

    #[test]
    fn gettool_should_dedupe_names_and_only_suggest_for_unknown() {
        let _guard = mcp_fold_test_guard();
        let (state, agent, _api, _config, conversation) = mcp_fold_test_setup();
        let session_id = format!("{}::{}", agent.id, conversation.id);
        let gettool = BuiltinGetMcpTool {
            app_state: state.clone(),
            session_id,
            available_builtins: ["fetch".to_string()].into_iter().collect(),
            unavailable_builtin_reasons: Default::default(),
        };
        let call = |args: &str| {
            test_runtime()
                .block_on(gettool.call_json(args.to_string()))
                .expect("拿取调用不应失败")
        };
        let loaded_now = || {
            state_read_conversation_metadata_cached(&state, &conversation.id)
                .expect("读会话元数据")
                .loaded_mcp_tools()
                .to_vec()
        };

        let first = call(r#"{"tool_names":["fold_search","fold_docs","fold_search"]}"#);
        assert!(!first.is_error, "{}", first.output);
        assert_eq!(
            loaded_now(),
            vec!["fold_search".to_string(), "fold_docs".to_string()],
            "重复点名只应记录一次且保持顺序"
        );

        let again = call(r#"{"tool_names":["fold_docs"]}"#);
        assert!(!again.is_error, "{}", again.output);
        assert_eq!(
            loaded_now(),
            vec!["fold_search".to_string(), "fold_docs".to_string()],
            "已启用的名单不应重复追加"
        );

        let builtin = call(r#"{"tool_names":["fetch"]}"#);
        assert!(!builtin.is_error, "{}", builtin.output);
        assert!(
            builtin.output.contains("无需拿取"),
            "内置工具应短路：{}",
            builtin.output
        );
        assert_eq!(
            loaded_now(),
            vec!["fold_search".to_string(), "fold_docs".to_string()],
            "内置工具名不应写进 MCP 名单"
        );

        let typo = call(r#"{"tool_names":["fold_serch"]}"#);
        assert!(typo.is_error, "错名必须报错：{}", typo.output);
        assert!(
            typo.output.contains("没有匹配到工具：fold_serch"),
            "{}",
            typo.output
        );
        assert!(
            typo.output.contains("fold_search"),
            "应给出相近建议：{}",
            typo.output
        );
        assert_eq!(
            loaded_now(),
            vec!["fold_search".to_string(), "fold_docs".to_string()],
            "错名只建议，不得自动装"
        );

        let incompatible = call(r#"{"tool_names":["fold_broken"]}"#);
        assert!(incompatible.is_error, "{}", incompatible.output);
        assert!(
            incompatible.output.contains("没有匹配到工具"),
            "schema 不兼容的工具不该被拿取：{}",
            incompatible.output
        );

        let empty = call(r#"{"tool_names":[]}"#);
        assert!(empty.is_error, "{}", empty.output);
        assert!(
            empty.output.contains("tool_names 为空"),
            "{}",
            empty.output
        );
    }

    #[test]
    fn gettool_should_report_unavailable_builtin_instead_of_claiming_attached() {
        let _guard = mcp_fold_test_guard();
        let (state, agent, api, config, conversation) = mcp_fold_test_setup();
        assert!(!api.enable_image, "前提：测试模型未启用图片输入");
        assert!(
            config.vision_api_config_id.as_deref().unwrap_or("").trim().is_empty(),
            "前提：测试配置未绑定多模态分析模型"
        );

        let assembled = mcp_fold_assembly(&state, &agent, &api, &config, &conversation.id);
        assert!(
            !assembled
                .tool_definitions
                .iter()
                .any(|tool| tool.name == "read_media"),
            "无图片能力且无多模态模型时 read_media 不应挂载"
        );
        let gettool = assembled
            .tools
            .iter()
            .find(|tool| tool.name() == "get_tool")
            .expect("get_tool 应随装配挂载");
        let result = test_runtime()
            .block_on(gettool.call_json(r#"{"tool_names":["read_media"]}"#.to_string()))
            .expect("拿取调用不应失败");

        assert!(result.is_error, "不可用内置工具必须报错：{}", result.output);
        assert!(
            result.output.contains("read_media"),
            "错误应点名工具：{}",
            result.output
        );
        assert!(
            result.output.contains("工具不可用"),
            "应明确说不可用：{}",
            result.output
        );
        assert!(
            !result.output.contains("无需拿取"),
            "不得回复常驻已可用：{}",
            result.output
        );
    }

    #[test]
    fn mcp_directory_and_gettool_should_respect_agent_permission() {
        let _guard = mcp_fold_test_guard();
        let (state, _agent, api, config, _conversation) = mcp_fold_test_setup();
        // 受限人格：黑名单方式禁掉 fold_search，fold_docs 仍可用。
        let restricted = AgentProfile {
            id: "agent-mcp-restricted".to_string(),
            permission_control: AgentPermissionControl {
                enabled: true,
                mode: "blacklist".to_string(),
                mcp_tool_names: vec!["fold_search".to_string()],
                ..AgentPermissionControl::default()
            },
            ..default_agent()
        };
        state_write_agents_cached(&state, &[restricted.clone(), default_user_persona()])
            .expect("write restricted agents");
        let conversation = build_conversation_record(
            &api.id,
            &restricted.id,
            "MCP 受限会话",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist restricted conversation");
        flush_pending_persists_blocking(&state).expect("flush restricted conversation");
        refresh_global_tool_schema_cache(&state);

        // 目录只列有权工具：fold_docs 在，fold_search 不在。
        let directory = build_mcp_directory_block(&state, &restricted).expect("目录应常驻");
        assert!(
            directory.contains("- fold_docs"),
            "有权工具应进目录：{directory}"
        );
        assert!(
            !directory.contains("fold_search"),
            "无权工具不该进目录：{directory}"
        );

        let session_id = format!("{}::{}", restricted.id, conversation.id);
        let gettool = BuiltinGetMcpTool {
            app_state: state.clone(),
            session_id,
            available_builtins: ["fetch".to_string()].into_iter().collect(),
            unavailable_builtin_reasons: Default::default(),
        };
        let loaded_now = || {
            state_read_conversation_metadata_cached(&state, &conversation.id)
                .expect("读会话元数据")
                .loaded_mcp_tools()
                .to_vec()
        };

        // 无权工具：明确拒绝，不混进成功回执，名单不落库。
        let denied = test_runtime()
            .block_on(
                gettool.call_json(r#"{"tool_names":["fold_search"]}"#.to_string()),
            )
            .expect("拿取调用不应失败");
        assert!(denied.is_error, "无权工具必须拒绝：{}", denied.output);
        assert!(
            denied.output.contains("不被权限允许"),
            "拒绝文案要直说不被权限允许：{}",
            denied.output
        );
        assert!(
            !denied.output.contains("已启用"),
            "拒绝不能混进成功回执：{}",
            denied.output
        );
        assert!(
            loaded_now().is_empty(),
            "被拒后名单不应写入：{:?}",
            loaded_now()
        );

        // 有权工具：取用照成。
        let allowed = test_runtime()
            .block_on(gettool.call_json(r#"{"tool_names":["fold_docs"]}"#.to_string()))
            .expect("拿取调用不应失败");
        assert!(!allowed.is_error, "有权工具应能拿取：{}", allowed.output);
        assert!(
            allowed.output.contains("已启用以下工具"),
            "{}",
            allowed.output
        );
        assert_eq!(loaded_now(), vec!["fold_docs".to_string()]);

        // 装配终局：fold_docs 在、fold_search 不在。
        let assembled = mcp_fold_assembly(&state, &restricted, &api, &config, &conversation.id);
        let names: Vec<String> = assembled
            .tool_definitions
            .iter()
            .map(|tool| tool.name.clone())
            .collect();
        assert!(
            names.iter().any(|name| name == "fold_docs"),
            "拿取后有权工具应挂载：{names:?}"
        );
        assert!(
            !names.iter().any(|name| name == "fold_search"),
            "无权工具永远不应挂载：{names:?}"
        );
    }

    #[test]
    fn context_compaction_should_clear_loaded_mcp_tools() {
        let _guard = mcp_fold_test_guard();
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-mcp-compaction", "active", &now);
        let user = test_text_message("user", "整理一下上下文", &now);
        let mut assistant = test_text_message("assistant", "好的", &now);
        assistant.speaker_agent_id = Some(DEFAULT_AGENT_ID.to_string());
        conversation.messages = vec![user, assistant];
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths = message_store::message_store_paths(&state.data_path, &conversation.id)
            .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        persist_test_mcp_server(
            &state,
            "mcp-fold",
            "折叠测试服",
            vec![test_mcp_tool("fold_docs", None)],
        );
        refresh_global_tool_schema_cache(&state);

        let session_id = format!("{}::{}", DEFAULT_AGENT_ID, conversation.id);
        let gettool = BuiltinGetMcpTool {
            app_state: state.clone(),
            session_id,
            available_builtins: ["fetch".to_string()].into_iter().collect(),
            unavailable_builtin_reasons: Default::default(),
        };
        let recorded = test_runtime()
            .block_on(gettool.call_json(r#"{"tool_names":["fold_docs"]}"#.to_string()))
            .expect("拿取调用不应失败");
        assert!(!recorded.is_error, "{}", recorded.output);
        assert_eq!(
            state_read_conversation_metadata_cached(&state, &conversation.id)
                .expect("读会话元数据")
                .loaded_mcp_tools()
                .to_vec(),
            vec!["fold_docs".to_string()]
        );
        let compression_message = build_compaction_message(
            "已整理",
            Some("压缩"),
            "force_context_usage_90",
            None,
            &[],
        );
        conversation_service_v2()
            .persist_compaction_message(&state, &conversation, &compression_message, None)
            .expect("追加压缩消息");

        let loaded_after = state_read_conversation_metadata_cached(&state, &conversation.id)
            .expect("读会话元数据")
            .loaded_mcp_tools()
            .to_vec();
        assert!(
            loaded_after.is_empty(),
            "压缩后名单必须清空：{loaded_after:?}"
        );
    }

    // ==================== 工具回执正文：禁止 JSON 序列化体 ====================

    /// 策略表里已明确无实现的条目：没有执行器，也就没有回执可产出。
    ///
    /// 这张豁免表是一道门——新加一条会被 `unimplemented_builtin_tool_ids_should_all_be_never_attach`
    /// 拦住，除非它在策略表里确实是 `NeverAttach`，否则说明工具在跑却没有回执样例。
    const UNIMPLEMENTED_BUILTIN_TOOL_IDS: &[&str] = &["contact_reply", "contact_no_reply"];

    /// 回执正文里不该出现的 JSON 序列化特征片段。
    ///
    /// 样例值已保证全是纯文本，正文里再冒出这些片段，只可能来自某处把结构体序列化了一遍。
    const JSON_BODY_FRAGMENTS: &[&str] = &["{\"", "[{", "\":", "\":["];

    /// 正文整段是 JSON 容器（object / array）时返回 true。
    fn output_is_json_body(text: &str) -> bool {
        let trimmed = text.trim();
        let container_shaped = (trimmed.starts_with('{') && trimmed.ends_with('}'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'));
        if !container_shaped {
            return false;
        }
        matches!(
            serde_json::from_str::<serde_json::Value>(trimmed),
            Ok(serde_json::Value::Object(_)) | Ok(serde_json::Value::Array(_))
        )
    }

    /// 正文里命中的第一个 JSON 序列化特征片段。
    fn find_json_body_fragment(text: &str) -> Option<&'static str> {
        JSON_BODY_FRAGMENTS
            .iter()
            .copied()
            .find(|fragment| text.contains(fragment))
    }

    /// 每个内置工具的样例返回值，同一工具可给多条覆盖多分支（如 exec 的前台与后台）。
    ///
    /// 「缺样例即失败」是第二道钉子：新增工具不补这一项，契约用例直接红。
    fn builtin_tool_output_samples() -> Vec<(&'static str, serde_json::Value)> {
        use serde_json::json;
        vec![
            ("fetch", json!({"ok": true, "url": "https://example.com", "status": 200, "content": "正文", "provider": "builtin"})),
            ("websearch", json!({"query": "q", "engine": "exa", "provider": "builtin", "results": [{"title": "t", "url": "u", "snippet": "s"}]})),
            ("operate", json!({"ok": true, "executedCount": 1, "elapsedMs": 8, "steps": [{"line": 1, "kind": "click", "summary": "clicked", "ok": true}], "warnings": []})),
            ("windows", json!({"ok": true, "executedCount": 1, "steps": [{"kind": "list", "summary": "windows listed, count=1", "ok": true, "windows": [{"windowId": 1, "title": "t", "processName": "p.exe", "focused": true, "minimized": false}]}]})),
            ("read", json!({"ok": true, "path": "a.txt", "detectedType": "text", "readerKind": "text", "truncated": false, "nextOffset": null, "content": "第一行", "metadata": {"kind": "text", "offset": 0, "limit": 0, "returnedCount": 1, "totalCount": 1, "returnedCharCount": 3, "charLimit": 30000, "sourceLineEnding": "lf", "contentLineEnding": "lf", "lineEndingNote": "", "fileName": "a.txt", "extra": {}}})),
            ("read_file", json!({"ok": true, "path": "a.txt", "detectedType": "text", "readerKind": "text", "truncated": false, "nextOffset": null, "content": "第一行", "metadata": {"kind": "text", "offset": 0, "limit": 0, "returnedCount": 1, "totalCount": 1, "returnedCharCount": 3, "charLimit": 30000, "sourceLineEnding": "lf", "contentLineEnding": "lf", "lineEndingNote": "", "fileName": "a.txt", "extra": {}}})),
            ("read_media", json!({"ok": true, "mediaType": "image", "modelId": "m", "path": "a.png", "description": "看什么", "text": "一只猫", "cached": false})),
            ("exec", json!({"ok": true, "exitCode": 0, "stdout": "ok", "stderr": "", "aggregatedOutput": "ok", "durationMs": 5, "timedOut": false, "truncated": false, "stdoutTruncated": false, "stderrTruncated": false, "permissionHint": null})),
            ("exec", json!({"ok": true, "background": true, "backgroundId": "bg-1", "id": "bg-1", "status": "running", "command": "pnpm dev", "description": "起服务", "cwd": "/w", "mode": "background", "logPath": "/tmp/a.log"})),
            ("background", json!({"ok": true, "action": "list", "conversationId": "c1", "count": 1, "items": [{"id": "bg-1", "kind": "shell", "status": "running", "description": "起服务", "command": "pnpm dev", "cwd": "/w", "startedAt": "t", "timeoutMs": 1000, "log": "/tmp/a.log"}]})),
            ("config", json!({"ok": true, "command": "get", "result": {"model": "m"}, "runtimeEffect": "无"})),
            ("write", json!({"ok": true, "approved": true, "cwd": "/w", "changed": [{"op": "add", "path": "a.txt", "bytes": 3}], "changedCount": 1, "elapsedMs": 2, "backupRecordId": "r1", "backupFingerprint": "f", "backupRecordPath": "/b"})),
            ("delete", json!({"ok": true, "approved": true, "cwd": "/w", "changed": [{"op": "delete", "path": "a.txt"}], "changedCount": 1, "elapsedMs": 2, "backupRecordId": "r1", "backupFingerprint": "f", "backupRecordPath": "/b"})),
            ("update", json!({"ok": true, "approved": true, "cwd": "/w", "changed": [{"op": "update", "path": "a.txt", "matchCount": 1, "lineStart": 1, "lineEnd": 1, "lineRanges": [{"start": 1, "end": 1}]}], "changedCount": 1, "elapsedMs": 2, "backupRecordId": "r1", "backupFingerprint": "f", "backupRecordPath": "/b"})),
            ("move", json!({"ok": true, "approved": true, "cwd": "/w", "changed": [{"op": "move", "from": "a.txt", "to": "b.txt"}], "changedCount": 1, "elapsedMs": 2, "backupRecordId": "r1", "backupFingerprint": "f", "backupRecordPath": "/b"})),
            ("delegate", json!({"ok": true, "status": "委托完成", "delegate": {"delegateId": "d1", "kind": "delegate", "conversationId": "c2", "parentDelegateId": null, "sourceAgentId": "a0", "targetAgentId": "a1", "title": "t", "notifyAssistantWhenDone": true, "callStack": ["a0"], "status": "completed", "createdAt": "t", "updatedAt": "t", "deliveredAt": null, "completedAt": null}, "conversationId": "c2", "assistantText": "结论", "targetAgentId": "a1"})),
            ("deeprecall", json!({"ok": true, "status": "委托完成", "assistantText": "回忆报告"})),
            ("deeprecall_search", json!({"hits": [{"conversationIndex": 1, "messageIndex": 2, "conversationTitle": "t", "time": "2026-12-01 10:15", "speaker": "我", "snippet": "片段"}]})),
            ("deeprecall_context", json!({"conversationIndex": 1, "conversationTitle": "t", "startIndex": 1, "endIndex": 1, "totalMessages": 1, "truncated": false, "messages": [{"index": 1, "speaker": "我", "time": "t", "text": "正文"}]})),
            ("meme", json!({"ok": true, "action": "list", "count": 1, "memes": [{"name": "笑", "emotion": "笑", "mime": "image/png", "path": "/a.png", "relativePath": "a.png", "bytes": 10}]})),
            ("image_generate", json!({"ok": true, "message": "图片已生成并保存到 Assistant Space", "provider": "p", "providerType": "openai", "modelId": "m", "model": "m", "images": [{"relativePath": "a.png", "remoteUrl": null, "markdown": "![x](a.png)", "mime": "image/png", "width": 512, "height": 512, "revisedPrompt": null}]})),
            ("image_edit", json!({"ok": true, "message": "图片已编辑并保存到 Assistant Space", "provider": "p", "providerType": "openai", "modelId": "m", "model": "m", "images": [{"relativePath": "a.png", "remoteUrl": null, "markdown": "![x](a.png)", "mime": "image/png", "width": 512, "height": 512, "revisedPrompt": null}]})),
            ("image_to_video", json!({"ok": true, "message": "视频已生成并保存到 Assistant Space", "path": "a.mp4", "model": "grok"})),
            ("remember", json!({"ok": true, "action": "create", "saved": true, "id": "m1", "tags": ["t"], "updatedAt": "t", "reason": null, "sourceMemoryIds": [], "deletedSourceIds": [], "failedDeleteIds": [], "totalMemories": 1})),
            ("recall", json!({"memories": "[id:m1] 记忆板", "count": 1, "total": 1, "offset": 0, "limit": 7})),
            // update_todo 回执是纯文本（`todo_response_text` 只给一句状态，清单本身走
            // 系统提示里的 markdown 块，不进回执）。这里按「文本回执 + 附加尾段」的形状登记：
            // `#270` 的建清单提醒会以 `\n\n` 拼在工具回执末尾，这条锁住拼接后投影仍是可读文本。
            ("update_todo", json!("任务清单已展示（共 3 步，第 2/3 步进行中）。\n\n你已连续调用 3 次工具却没有建任务清单，先用 `update_todo` 把要做的事列出来。")),
            // wrap_up 成功回执是纯文本，取「无待决事项」那条；画卡片那条只是文案不同，形状相同。
            ("wrap_up", json!("无待决事项，界面不绘制下一步卡片；任务清单已全部完成并收起，recap 已记为本轮收尾状态。你的收尾回复就是给用户的最终答复：现在作为本回合最后一段话写出它。")),
            // mark_chapter 成功回执就是 "ok"，失败走 Err 不经过回执投影。
            ("mark_chapter", json!("ok")),
            ("kanban_list", json!({"issues": [{"number": 1, "title": "t", "status": "todo", "assignee": "leader", "note": "", "planPath": null}]})),
            ("kanban_upsert", json!({"issues": [{"number": 1, "title": "t", "status": "todo", "assignee": "李工", "note": "改理由", "planPath": null}]})),
            ("kanban_set_plan", json!({"number": 1, "planPath": ".pai/plan/x.md"})),
            ("question", json!("当前会话问题（共 1 条）：\n\n#1 t")),
            ("get_tool", json!("已启用以下工具：read。")),
            ("timer", json!({"id": "1", "message": "每天早上九点提醒开会", "conversationId": null, "dispatchMode": "delegate", "enabled": true, "runAt": "2026-03-01T09:00:00+08:00", "cron": "0 9 * * *", "endAt": null, "lastTriggeredAt": null, "nextRunAt": "2026-03-02T09:00:00+08:00", "createdAt": "2026-02-28T10:00:00+08:00"})),
            ("create_goal", json!({"conversationId": "c", "goal": {"goalId": "goal-1", "status": "active", "startedAt": "t", "endedAt": null, "usageStart": {"inputTokens": 0, "outputTokens": 0, "totalTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "reasoningTokens": 0, "byProviderModel": {}}, "usageEnd": null}, "usageDelta": {"inputTokens": 0, "outputTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0}})),
            ("update_goal", json!({"conversationId": "c", "goal": {"goalId": "goal-1", "status": "complete", "startedAt": "t", "endedAt": "t2", "usageStart": {"inputTokens": 0, "outputTokens": 0, "totalTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "reasoningTokens": 0, "byProviderModel": {}}, "usageEnd": {"inputTokens": 0, "outputTokens": 0, "totalTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "reasoningTokens": 0, "byProviderModel": {}}}, "usageDelta": {"inputTokens": 0, "outputTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0}})),
            ("get_session", json!([{"sessionId": "s1", "kind": "local_unarchived", "title": "t", "personaName": "我", "remoteContactId": null, "remoteContactName": null, "channelName": null, "updatedAt": "t"}])),
            ("inform_session", json!({"session_id": "s1", "remote_contact_id": null, "pushed_to_remote": false, "message_id": "m1"})),
            ("automation", json!({"automationDir": "/data/chat/conversations/c1/automations", "token": "pai_act_x", "endpoint": "http://127.0.0.1:8790/api/v1/sessions/activate", "guide": "automationDir: /data/chat/conversations/c1/automations", "tasks": [{"id": "check", "command": "python poll.py", "intervalSeconds": 300, "running": true}]})),
            ("team_info", json!({"ok": true, "scope": "active", "activeMemberCount": 1, "members": [{"role": "r", "duty": "d", "status": "active", "conversationId": "c", "recruitedAt": "t", "dismissedAt": null, "worktreePath": "", "workBranch": "", "state": "idle"}], "hasActiveMember": true})),
            ("team_candidates", json!({"internal": [{"name": "worker", "duty": "改前端组件"}], "external": [{"name": "小码", "duty": "外部执行"}], "inRoster": ["worker #1"]})),
            ("team_recruit", json!({"ok": true, "role": "r", "duty": "d", "conversationId": "c", "note": "n"})),
            ("team_dismiss_member", json!({"ok": true, "displayName": "worker-2", "conversationId": "c"})),
            ("team_send", json!({"role": "r", "issueNumber": null, "issueTitle": null, "issueStatus": null, "conversationId": "c", "messageId": "m"})),
            ("team_report", json!({"leaderConversationId": "c", "messageId": "m", "intent": "report", "issueNumber": null, "issueTitle": null})),
            ("submit_discussion", json!({"parentConversationId": "c", "messageId": "m", "issueNumbers": [5, 7]})),
            ("team_model", json!({"ok": true, "role": "r", "conversationId": "c", "previousModelApiConfigId": null, "modelApiConfigId": "m", "effectiveTiming": "next_dispatch"})),
            ("team_read", json!({"ok": true, "role": "r", "conversationId": "c", "limit": 3, "returnedCount": 1, "bodyMessageCount": 1, "hasMore": false, "messages": [{"id": "m", "role": "assistant", "createdAt": "t", "hasBody": true, "summary": "摘要"}], "notes": []})),
            ("plan", json!({"action": "present", "path": ".pai/plan/x.md", "should_stop_tool_loop": true, "auto_approved": false, "active_plan_recorded": true, "active_plan_completed": false, "plan_mode_closed": false})),
            ("server", json!({"background": true, "backgroundId": "bg-shell-1", "urls": [{"url":"http://localhost:8080"}]})),
            ("code_execution", json!("示例输出")),
            ("browser_gif_start", json!({"recording": true})),
            ("browser_gif_stop", json!({"path":"browser-recordings/demo.gif", "frames":12, "bytes":2048, "durationMs":1200, "truncated":false})),
            ("qq_group", json!({"group_openid": "g1", "group_name": "示例群", "member_count": 18})),
            ("qq_channel", json!({"id": "123", "name": "示例频道", "description": "社区答疑"})),
            ("qq_channel", json!([{"id": "11", "guild_id": "123", "name": "问答", "type": 0}])),
            ("contact_send_files", json!({"ok": true, "action": "send_files", "done": false, "continue": true, "stop_tool_loop": false, "channel_id": "ch", "contact_id": "ct", "contact_name": "n", "contact_type": "private", "platform_message_id": "p", "file_count": 1})),
            ("browser_operate", json!({"executedCount": 2, "elapsedMs": 500, "steps": [{"line": 1, "kind": "navigate", "ok": true, "summary": "打开 https://example.com/"}, {"line": 2, "kind": "click", "ok": true, "summary": "点击 link n3"}], "page": {"url": "https://example.com/", "title": "Example Domain", "device": "desktop"}})),
            ("browser_operate", json!({"executedCount": 3, "elapsedMs": 1200, "steps": [{"line": 1, "kind": "profile_start", "ok": true, "summary": "已启动 CPU 采样"}, {"line": 2, "kind": "click", "ok": true, "summary": "点击 button"}, {"line": 3, "kind": "profile_stop", "ok": true, "summary": "采样 800ms、200 个样本、热点见 profile 字段"}], "page": {"url": "https://example.com/", "title": "Example Domain", "device": "desktop"}, "profile": {"path": "E:/tmp/profile-050000.cpuprofile", "bytes": 4096, "sampleCount": 200, "durationMs": 800, "sampleIntervalMs": 4.0, "functionCount": 1, "source": "samples", "hotspots": [{"functionName": "onClick", "url": "https://example.com/app.js", "line": 12, "selfMs": 240.0, "selfPercent": 30.0}], "internal": [{"functionName": "(idle)", "url": "", "line": 0, "selfMs": 560.0, "selfPercent": 70.0}]}})),
            ("browser_set_device", json!({"width": 390, "height": 844, "device": "phone", "colorScheme": "dark", "url": "", "title": "", "sessionId": "stream-1", "epoch": 7})),
            ("browser_snapshot", json!({"url": "https://example.com/", "title": "Example Domain", "nodeCount": 3, "snapshotTruncated": false, "snapshot": "n1 link \"Learn more\""})),
            ("browser_snapshot", json!({"url": "https://example.com/", "title": "", "nodeCount": 0, "snapshotTruncated": false, "snapshot": ""})),
            ("browser_inspect", json!({"tag": "p", "uid": "n3", "role": "paragraph", "label": "Example Domain", "text": "Example Domain", "outerHtml": "<p>Example Domain</p>", "htmlTruncated": false, "rect": {"x": 0.0, "y": 0.0, "width": 100.0, "height": 20.0}, "frameRect": {"x": 0.0, "y": 0.0, "width": 100.0, "height": 20.0}, "styles": {"color": "rgb(0, 0, 0)"}, "attributes": {}})),
            ("browser_console_logs", json!({"count": 1, "entries": [{"level": "error", "text": "boom", "ts": 1.5, "source": "console-api"}]})),
            ("browser_console_logs", json!({"count": 0, "entries": []})),
            ("browser_network", json!({"total": 1, "returned": 1, "entries": [{"requestId": "r1", "method": "GET", "url": "https://example.com/", "status": 200, "statusText": "OK", "type": "document", "mimeType": "text/html", "networkFailed": false, "httpFailed": false}]})),
            ("browser_network", json!({"body": "响应体片段", "responseTruncated": false, "base64Encoded": false})),
            ("browser_pick_element", json!({"picked": true, "uid": "n3", "frameRect": {"x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0}, "frameRectUnit": "帧像素（左上角为原点），与 screenshot 截图同坐标系", "htmlTruncated": false, "outerHtml": "<p>x</p>"})),
            ("browser_pick_element", json!({"picked": false, "note": "帧坐标 (1, 1) 上没有元素。\n下一步：换一个位置再点一次。"})),
        ]
    }

    #[test]
    fn builtin_tool_policy_table_should_all_have_output_samples() {
        let samples = builtin_tool_output_samples();
        let mut missing = vec![];
        for policy in BUILTIN_TOOL_POLICY_TABLE {
            if UNIMPLEMENTED_BUILTIN_TOOL_IDS.contains(&policy.id) {
                continue;
            }
            if !samples.iter().any(|(name, _)| *name == policy.id) {
                missing.push(policy.id);
            }
        }
        assert!(
            missing.is_empty(),
            "以下内置工具没有回执样例，新增工具必须补进 builtin_tool_output_samples：{missing:?}"
        );

        let known_ids: Vec<&str> = BUILTIN_TOOL_POLICY_TABLE.iter().map(|policy| policy.id).collect();
        let unknown: Vec<&str> = samples
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !known_ids.contains(name))
            .collect();
        assert!(
            unknown.is_empty(),
            "以下样例名不在策略表里，可能是工具改名后没同步：{unknown:?}"
        );
    }

    #[test]
    fn builtin_tool_output_should_not_contain_json_structure() {
        for (name, value) in builtin_tool_output_samples() {
            let serialized = serde_json::to_string(&value).expect("样例序列化");
            let result = provider_tool_result_from_value(name, value);
            assert_ne!(
                result.output, serialized,
                "工具 {name} 的正文就是整个返回值的 JSON 序列化体：{}",
                result.output
            );
            assert!(
                !output_is_json_body(&result.output),
                "工具 {name} 的正文整段是 JSON 容器：{}",
                result.output
            );
            if let Some(fragment) = find_json_body_fragment(&result.output) {
                panic!(
                    "工具 {name} 的正文里出现 JSON 序列化片段 `{fragment}`：{}",
                    result.output
                );
            }
        }
    }

    #[test]
    fn unimplemented_builtin_tool_ids_should_all_be_never_attach() {
        for id in UNIMPLEMENTED_BUILTIN_TOOL_IDS {
            let policy = BUILTIN_TOOL_POLICY_TABLE
                .iter()
                .find(|policy| policy.id == *id)
                .unwrap_or_else(|| panic!("豁免条目 {id} 不在策略表里"));
            assert_eq!(
                policy.runtime_scope,
                BuiltinToolRuntimeScope::NeverAttach,
                "豁免条目 {id} 的 runtime_scope 必须是 NeverAttach，否则它是在跑的工具却没有回执样例"
            );
        }
    }

    /// 回执不得出现调用方刚提交的那段正文。
    ///
    /// 逐项钉住入参回显的修复：delegate / create_goal / update_goal 走纯函数，
    /// team_send / team_report / inform_session / question 的 json! 与模板里已无该字段，
    /// 由样例形状（`builtin_tool_output_samples`）固定。
    #[test]
    fn tool_receipt_should_not_echo_submitted_text() {
        const MARKER: &str = "回显标记-7f3a";

        // delegate：why / goal / todo 不回执；标识与调用栈保留。
        let entry: DelegateEntry = serde_json::from_value(serde_json::json!({
            "delegateId": "d1",
            "kind": "delegate",
            "conversationId": "c2",
            "sourceAgentId": "a0",
            "targetAgentId": "a1",
            "title": "t",
            "status": "completed",
            "createdAt": "t",
            "updatedAt": "t",
            "callStack": ["a0"],
            "notifyAssistantWhenDone": false,
            "why": MARKER,
            "goal": MARKER,
            "todo": MARKER,
        }))
        .expect("构造委托条目");
        let entry_value = delegate_tool_entry(entry.clone(), None);
        assert!(entry_value.get("model").is_none(), "无生效模型时回执不写 model");
        let entry_with_model = delegate_tool_entry(entry, Some("api-model-x"));
        assert_eq!(
            entry_with_model.get("model").and_then(Value::as_str),
            Some("api-model-x"),
            "回执必须带上实际生效的模型"
        );
        let entry_text = entry_value.to_string();
        assert!(
            !entry_text.contains(MARKER),
            "delegate 回执回显了委托正文：{entry_text}"
        );
        assert_eq!(
            entry_value.get("delegateId").and_then(Value::as_str),
            Some("d1"),
            "delegateId 是回执该留的标识"
        );

        // create_goal / update_goal：goal.objective 不再外发，goalId 与状态保留。
        let goal_state: ConversationGoalState = serde_json::from_value(serde_json::json!({
            "goalId": "goal-1",
            "status": "active",
            "objective": MARKER,
            "startedAt": "t",
            "endedAt": null,
            "usageStart": {
                "inputTokens": 0, "outputTokens": 0, "totalTokens": 0,
                "cacheReadTokens": 0, "cacheWriteTokens": 0, "reasoningTokens": 0,
                "byProviderModel": {}
            },
            "usageEnd": null
        }))
        .expect("构造目标状态");
        let goal_text =
            serde_json::to_string(&goal_output("c", goal_state)).expect("序列化目标回执");
        assert!(
            !goal_text.contains(MARKER),
            "goal 回执回显了 objective：{goal_text}"
        );
        assert!(goal_text.contains("goal-1"), "goalId 应保留：{goal_text}");
    }

    /// 钉住三处直接 `json!` 构造的回执字段集合：`team_send` / `team_report` / `inform_session`。
    ///
    /// 这三个工具的回执在 async 执行链里现拼，没有可单独调用的纯函数，因此以样例的键集合为准。
    /// 样例是工具真实回执形状的登记处：想把这些入参回显键（`content` / `body` / `ok` /
    /// `accepted` / `status` / `kind`）加回来，就必须同步改样例，改动会在这里当场红。
    #[test]
    fn tool_receipt_should_not_carry_text_echo_keys() {
        let samples = builtin_tool_output_samples();
        let expected: [(&str, &[&str]); 3] = [
            (
                "team_send",
                &[
                    "role",
                    "issueNumber",
                    "issueTitle",
                    "issueStatus",
                    "conversationId",
                    "messageId",
                ],
            ),
            (
                "team_report",
                &[
                    "leaderConversationId",
                    "messageId",
                    "intent",
                    "issueNumber",
                    "issueTitle",
                ],
            ),
            (
                "inform_session",
                &["session_id", "remote_contact_id", "pushed_to_remote", "message_id"],
            ),
        ];
        for (tool, want_keys) in expected {
            let (_, value) = samples
                .iter()
                .find(|(name, _)| *name == tool)
                .unwrap_or_else(|| panic!("样例表缺少工具 {tool}"));
            let map = value
                .as_object()
                .unwrap_or_else(|| panic!("工具 {tool} 的回执样例应为对象"));
            let mut actual: Vec<&str> = map.keys().map(String::as_str).collect();
            let mut want: Vec<&str> = want_keys.to_vec();
            actual.sort_unstable();
            want.sort_unstable();
            assert_eq!(
                actual, want,
                "工具 {tool} 的回执字段集合发生变化：调用方提交的正文（content / body）与恒定布尔（ok / accepted）不允许加回来"
            );
        }
    }

    #[test]
    fn team_send_receipt_should_name_the_bound_issue_and_remind_to_maintain_it() {
        let value = serde_json::json!({
            "displayName": "小黑塔后端型 #3",
            "issueNumber": 256,
            "issueTitle": "exec 工具打断后 9 秒才结束，定位阻塞点",
            "issueStatus": "todo",
            "context": "keep",
        });
        let text = provider_tool_output_from_value("team_send", &value);
        assert!(
            text.starts_with(
                "sent to 小黑塔后端型 #3 (issue #256: exec 工具打断后 9 秒才结束，定位阻塞点 — status: todo)\n"
            ),
            "带议题的回执头行应点名标题与状态：{text}"
        );
        assert!(
            text.contains("记得核对该队员绑定的议题与其状态是否准确。"),
            "应软提醒队长核对议题与状态：{text}"
        );
        assert!(
            !text.contains("in_progress"),
            "提醒不应指定固定动作：{text}"
        );
    }

    #[test]
    fn team_send_receipt_should_stay_plain_without_an_issue() {
        let value = serde_json::json!({
            "displayName": "小黑塔后端型 #3",
            "issueNumber": 0,
            "context": "keep",
        });
        let text = provider_tool_output_from_value("team_send", &value);
        assert!(
            text.starts_with("sent to 小黑塔后端型 #3\n"),
            "没挂议题时头行只保留目标：{text}"
        );
        assert!(!text.contains("issue"), "没挂议题时不应出现议题片段：{text}");
        assert!(
            !text.contains("记得核对该队员绑定的议题"),
            "没挂议题时不应提醒维护议题：{text}"
        );
    }

    #[test]
    fn team_send_receipt_should_truncate_a_long_issue_title_to_one_line() {
        let long_title = "很长的议题标题".repeat(12);
        let value = serde_json::json!({
            "displayName": "worker-2",
            "issueNumber": 7,
            "issueTitle": long_title,
            "issueStatus": "in_progress",
            "context": "keep",
        });
        let text = provider_tool_output_from_value("team_send", &value);
        let head = text.lines().next().unwrap_or_default();
        assert!(head.contains("…"), "超长标题应截断并加省略号：{head}");
        assert!(
            head.chars().count() < 120,
            "超长标题不应把回执撑成多行：{head}"
        );
        assert!(
            text.contains("记得核对该队员绑定的议题与其状态是否准确。"),
            "有议题就应提醒核对：{text}"
        );
    }

    #[test]
    fn team_model_share_receipt_should_use_the_model_name_never_the_config_id() {
        let value = serde_json::json!({
            "displayName": "worker-2",
            "modelApiConfigId": "provider-a::member-old",
            "effectiveTiming": "next_dispatch",
        });
        let text = provider_tool_output_from_value("team_model", &value);
        assert!(text.contains("已把 worker-2 的模型切到 新模型"), "{text}");
        assert!(!text.contains("provider-a::member-old"), "配置 id 不得外显：{text}");
        assert!(!text.contains("member-old"), "配置 id 不得外显：{text}");
        assert!(text.contains("下一次调度生效"), "{text}");

        let named = serde_json::json!({
            "displayName": "worker-2",
            "modelName": "Claude Sonnet",
            "effectiveTiming": "after_current_round",
        });
        let named_text = provider_tool_output_from_value("team_model", &named);
        assert!(
            named_text.contains("已把 worker-2 的模型切到 Claude Sonnet，当前这一轮结束后生效"),
            "{named_text}"
        );
    }

    #[test]
    fn team_report_receipt_without_issue_should_state_it_plainly() {
        let value = serde_json::json!({
            "intent": "report",
            "issueNumber": null,
            "issueTitle": null,
        });
        let text = provider_tool_output_from_value("team_report", &value);
        assert!(text.contains("未挂具体议题"), "{text}");
        assert!(
            !text.contains("有在办议题就随信带编号与状态"),
            "回执不应再写规则句：{text}"
        );
    }

    #[test]
    fn team_report_receipt_should_state_issue_status_change() {
        // 汇报与提问都会把绑定议题翻一格，回执必须把翻成了哪一格说出来。
        let reported = serde_json::json!({
            "intent": "report",
            "issueNumber": 7,
            "issueTitle": "改鉴权",
            "issueStatusText": "议题 #7 已置为「待审」",
        });
        let report_text = provider_tool_output_from_value("team_report", &reported);
        assert!(
            report_text.contains("议题 #7 已置为「待审」"),
            "汇报回执要说明议题置成了待审：{report_text}"
        );
        assert!(
            report_text.contains("汇报已落到队长当前轮次"),
            "状态说明不能挤掉原有的投递说明：{report_text}"
        );

        let asked = serde_json::json!({
            "intent": "question",
            "issueStatusText": "议题 #7 已置为「待议」",
        });
        let ask_text = provider_tool_output_from_value("team_report", &asked);
        assert!(
            ask_text.contains("议题 #7 已置为「待议」"),
            "提问回执要说明议题退回了待议：{ask_text}"
        );
        assert!(
            ask_text.contains("不要自行收尾"),
            "状态说明不能挤掉原有的停手说明：{ask_text}"
        );

        // 改状态失败时不拼状态段，回执只剩投递说明。
        let failed = serde_json::json!({
            "intent": "report",
            "issueNumber": 7,
            "issueTitle": "改鉴权",
            "issueStatusText": null,
        });
        let failed_text = provider_tool_output_from_value("team_report", &failed);
        assert!(
            failed_text.contains("并挂在议题 #7") && !failed_text.contains("已置为"),
            "改状态失败时不能假装改过：{failed_text}"
        );
    }

    /// 建一个空清单的会话，供「任务清单提醒」判定用。
    fn todo_reminder_state(conversation_id: &str) -> AppState {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let conversation = test_chat_conversation(conversation_id, "active", &now);
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        state
    }

    fn empty_todo_reminder_guard() -> TodoReminderGuard {
        TodoReminderGuard {
            counted_tool_calls: 0,
            update_todo_called: false,
            reminded_once: false,
        }
    }

    #[test]
    fn tool_todo_reminder_should_fire_once_on_third_call() {
        let conversation_id = "conversation-todo-reminder-third";
        let state = todo_reminder_state(conversation_id);
        let mut guard = empty_todo_reminder_guard();
        let cid = Some(conversation_id);

        for name in ["exec", "read"] {
            assert!(
                observe_todo_reminder(&mut guard, Some(&state), cid, name).is_none(),
                "第 {name} 次调用还没到第三次，不该催"
            );
        }
        let note = observe_todo_reminder(&mut guard, Some(&state), cid, "write")
            .expect("第 3 次工具调用且清单为空，要追一句");
        assert!(
            note.contains("连续调用 3 次工具") && note.contains("`update_todo`"),
            "提醒要说清调了几次、该用哪个工具：{note}"
        );
        assert!(
            observe_todo_reminder(&mut guard, Some(&state), cid, "exec").is_none(),
            "同一个调度里只提醒一次，第 4 次不能再追"
        );
    }

    #[test]
    fn tool_todo_reminder_should_skip_when_update_todo_already_called() {
        let conversation_id = "conversation-todo-reminder-updated";
        let state = todo_reminder_state(conversation_id);
        let mut guard = empty_todo_reminder_guard();
        let cid = Some(conversation_id);

        assert!(
            observe_todo_reminder(&mut guard, Some(&state), cid, "update_todo").is_none(),
            "update_todo 自己那次不提醒"
        );
        assert_eq!(
            guard.counted_tool_calls, 0,
            "update_todo 不该计入「调了几次工具」"
        );
        assert!(guard.update_todo_called, "调过 update_todo 要记住");
        for name in ["exec", "read", "write"] {
            assert!(
                observe_todo_reminder(&mut guard, Some(&state), cid, name).is_none(),
                "本轮已经维护过清单，{name} 这次不该再催"
            );
        }
        assert_eq!(guard.counted_tool_calls, 3, "普通工具照常计数");
    }

    #[test]
    fn tool_todo_reminder_should_skip_when_todos_not_empty() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-todo-reminder-nonempty", "active", &now);
        conversation.current_todos = vec![ConversationTodoItem {
            content: "先跑三条回归".to_string(),
            status: "pending".to_string(),
        }];
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let mut guard = empty_todo_reminder_guard();
        let cid = Some(conversation.id.as_str());

        for name in ["exec", "read", "write"] {
            assert!(
                observe_todo_reminder(&mut guard, Some(&state), cid, name).is_none(),
                "清单非空说明模型已经在维护清单，{name} 这次不该催"
            );
        }
    }

    #[test]
    fn tool_todo_reminder_should_restart_count_on_new_dispatch() {
        // 账本挂在 `ToolLoopState` 里、随 `ToolLoopRuntime` 析构消失：新一次调度必须
        // 从 0 重新数，不能继承上一轮已经催过的状态。
        let conversation_id = "conversation-todo-reminder-new-dispatch";
        let state = todo_reminder_state(conversation_id);
        let cid = Some(conversation_id);

        let mut previous = empty_todo_reminder_guard();
        for name in ["exec", "read", "write"] {
            previous.reminded_once |= observe_todo_reminder(
                &mut previous,
                Some(&state),
                cid,
                name,
            )
            .is_some();
        }
        assert!(previous.reminded_once, "上一轮调度里已经催过一次");

        let mut fresh = empty_todo_reminder_guard();
        assert!(
            observe_todo_reminder(&mut fresh, Some(&state), cid, "exec").is_none(),
            "新调度的第 1 次不该继承上一轮的计数"
        );
        assert_eq!(fresh.counted_tool_calls, 1, "新调度从 1 重新数");
    }

    include!("tests_external_turn_prompt.rs");
    include!("automation_tests.rs");
    include!("active_dispatch_tests.rs");
    include!("tests_fsm_instance.rs");
    include!("tests_tool_continue_compaction.rs");
    include!("tests_empty_reply.rs");
    include!("tests_multimodal_url_prepare_wiring.rs");
    include!("tests_fsm_self_loop.rs");
    include!("tests_fsm_run_metadata.rs");
    include!("tests_fsm_trusted_usage_seed.rs");
    include!("tests_fsm_batch_agent.rs");
    include!("tests_plan_compaction.rs");

    #[test]
    fn clear_conversation_error_report_should_clear_persisted_error_once() {
        let state = test_chat_runtime_state();
        let created = conversation_service_v2()
            .create_conversation(
                &state,
                &CreateUnarchivedConversationInput {
                    api_config_id: None,
                    agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    title: None,
                    copy_source_conversation_id: None,
                    shell_workspaces: None,
                    shell_work_mode: None,
                    shell_work_branch: None,
                    shell_autonomous_mode: None,
                    is_draft: None,
                    conversation_kind: None,
                },
            )
            .expect("create conversation");

        state_update_conversation_metadata_cached(&state, &created.conversation_id, |conversation| {
            conversation.last_error = Some("调度失败".to_string());
            Ok(())
        })
        .expect("seed conversation error");

        assert_eq!(
            conversation_service_v2()
                .get_conversation_meta(&state, &created.conversation_id)
                .expect("read seeded error")
                .last_error
                .as_deref(),
            Some("调度失败")
        );
        assert!(clear_conversation_error_report(&state, &created.conversation_id)
            .expect("clear persisted error"));
        assert!(
            conversation_service_v2()
                .get_conversation_meta(&state, &created.conversation_id)
                .expect("read cleared error")
                .last_error
                .is_none(),
            "清除后持久化错误必须为空"
        );
        assert!(
            !clear_conversation_error_report(&state, &created.conversation_id)
                .expect("second clear should be a no-op"),
            "没有错误时不重复清理或广播"
        );
        assert!(clear_conversation_error_report(&state, "  ").is_err());
    }

    // ==================== 议题状态自动切换与工具联动 ====================

    /// 读看板某条的（状态、负责人 kind、计划路径、备注）。
    fn kanban_issue_fields(
        state: &AppState,
        leader_id: &str,
        number: u32,
    ) -> (String, String, String, String) {
        let meta = conversation_service_v2()
            .get_conversation_meta(state, leader_id)
            .expect("leader meta");
        let issue = meta
            .issues
            .into_iter()
            .find(|issue| issue.number == number)
            .expect("issue exists");
        (
            issue.status,
            issue.assignee.kind,
            issue.plan_path,
            issue.note,
        )
    }

    /// 建一条议题并把它设成指定状态与负责人。
    fn seed_issue_with_status(
        state: &AppState,
        leader_id: &str,
        title: &str,
        status: &str,
        assignee: Option<&str>,
    ) -> u32 {
        let issue = seed_kanban_issue(state, leader_id, title);
        if status != "discussing" || assignee.is_some() {
            let mut request = kanban_upsert_request(Some(title), Some(issue), Some(status));
            request.issues[0].assignee = assignee.map(str::to_string);
            kanban::builtin_kanban_upsert(state, &team_session_id(leader_id), request)
                .expect("设置议题状态与负责人");
        }
        issue
    }

    #[test]
    fn team_send_unknown_issue_should_not_fall_back_to_bound_issue() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-ts-unknown-no-fallback");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "待开工",
            "todo",
            Some("member:李工-1"),
        );
        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 99,
                role: "李工".to_string(),
                title: "开工".to_string(),
                content: "开工".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("编号不存在仍要发信");
        let (status, assignee, _, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "todo", "显式编号不存在时不得回落改名下议题");
        assert_eq!(assignee, "member", "名下议题的负责人也不该被动");
        let note = sent["note"].as_str().unwrap_or_default();
        assert!(
            note.contains("99") && note.contains("没有改动任何议题"),
            "回执要说清没改任何议题：{note}"
        );
        let pending = sent["pendingTodoText"].as_str().unwrap_or_default();
        assert!(
            pending.contains(&format!("#{issue} 待开工")),
            "传信成功回执要带上当前待办：{sent}"
        );
    }

    #[test]
    fn team_send_should_push_in_review_issue_back_to_in_progress() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-ts-in-review-rollback");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "改鉴权",
            "in_review",
            Some("member:李工-1"),
        );
        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "打回重做".to_string(),
                content: "这版不行".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("传信要发出去");
        let (status, assignee, _, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "in_progress", "待审被传信打回要进行中");
        assert_eq!(assignee, "member");
        assert_eq!(
            sent["issueStatusText"],
            serde_json::json!(format!("议题 #{issue} 已置为「进行中」"))
        );
    }

    #[test]
    fn team_send_fresh_should_reject_member_with_unfinished_issue() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-ts-fresh-reject");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "还没收口",
            "in_progress",
            Some("member:李工-1"),
        );
        let err = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue: 0,
                role: "李工".to_string(),
                title: "开新起点".to_string(),
                content: "清上下文重来".to_string(),
                conversation_id: None,
                context: TeamSendContext::Fresh,
                plan_path: None,
            },
        )
        .expect_err("名下还有未收口议题时 fresh 必须拒绝");
        assert!(
            err.contains(&format!("#{issue}")) && err.contains("未收口") && err.contains("in_progress"),
            "报错要带上议题编号与状态：{err}"
        );
        let (status, assignee, _, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "in_progress", "被拒绝时议题状态不能变");
        assert_eq!(assignee, "member");
    }

    #[test]
    fn team_send_fresh_plan_should_sync_plan_in_single_write() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-ts-fresh-plan-sync");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_kanban_issue(&state, &leader.id, "执行计划");
        std::fs::create_dir_all(&state.llm_workspace_path).expect("create workspace");
        let plan = state.llm_workspace_path.join("team-fresh-plan.md");
        std::fs::write(&plan, "# 计划\n").expect("write plan");
        let plan_raw = plan.to_string_lossy().to_string();

        kanban::kanban_emit_count_reset_for(&leader.id);
        let sent = builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "按计划执行".to_string(),
                content: "照计划做".to_string(),
                conversation_id: None,
                context: TeamSendContext::Fresh,
                plan_path: Some(plan_raw.clone()),
            },
        )
        .expect("fresh 带计划且未绑定在办议题时应放行");

        let (status, assignee, stored_plan, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "in_progress");
        assert_eq!(assignee, "member");
        assert_eq!(
            stored_plan,
            sent["planPath"].as_str().unwrap_or_default(),
            "议题计划字段要写成解析后的绝对路径，与回执一致"
        );
        assert!(
            std::path::Path::new(&stored_plan).is_absolute(),
            "计划字段应为绝对路径：{stored_plan}"
        );
        assert_eq!(
            kanban::kanban_emit_count_for(&leader.id),
            1,
            "状态与计划同一次写入，只广播一次"
        );
    }

    #[test]
    fn kanban_set_plan_should_move_discussing_issue_to_todo_only() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-set-plan-auto-todo");
        let session = team_session_id(&leader.id);
        let discussing = seed_kanban_issue(&state, &leader.id, "还没定方向");
        let moving = seed_issue_with_status(&state, &leader.id, "已经在干", "in_progress", None);
        let plan_raw = std::env::temp_dir()
            .join("kanban-auto-todo-plan.md")
            .to_string_lossy()
            .to_string();

        kanban::kanban_emit_count_reset_for(&leader.id);
        kanban::builtin_kanban_set_plan(
            &state,
            &session,
            kanban::KanbanSetPlanToolRequest {
                number: Some(discussing),
                plan_path: Some(plan_raw.clone()),
            },
        )
        .expect("待议挂计划");
        kanban::builtin_kanban_set_plan(
            &state,
            &session,
            kanban::KanbanSetPlanToolRequest {
                number: Some(moving),
                plan_path: Some(plan_raw),
            },
        )
        .expect("进行中挂计划");

        let (status, _, _, note) = kanban_issue_fields(&state, &leader.id, discussing);
        assert_eq!(status, "todo", "待议挂计划要自动转待办");
        assert!(
            note.contains("已挂计划，自动转为待办"),
            "理由要自动写进去：{note}"
        );
        let (moving_status, _, _, _) = kanban_issue_fields(&state, &leader.id, moving);
        assert_eq!(moving_status, "in_progress", "其他状态挂计划不改状态");
        assert_eq!(
            kanban::kanban_emit_count_for(&leader.id),
            2,
            "两次设置计划各广播一次"
        );
    }

    #[test]
    fn kanban_done_should_clear_assignee_and_failed_write_should_not_broadcast() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-kanban-done-clears-assignee");
        recruit_member(&state, &leader.id, "李工");
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "做完了",
            "in_progress",
            Some("member:李工-1"),
        );
        let session = team_session_id(&leader.id);

        kanban::kanban_emit_count_reset_for(&leader.id);
        kanban::builtin_kanban_upsert(
            &state,
            &session,
            kanban_upsert_request(None, Some(issue), Some("done")),
        )
        .expect("直接设已完成");
        let (status, assignee, _, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "done");
        assert_eq!(assignee, "none", "已完成要和用户通过路径一样摘掉负责人");
        assert_eq!(kanban::kanban_emit_count_for(&leader.id), 1);

        kanban::kanban_emit_count_reset_for(&leader.id);
        let mut invalid = kanban_upsert_request(None, Some(issue), Some("discussing"));
        invalid.issues[0].note = None;
        assert!(
            kanban::builtin_kanban_upsert(&state, &session, invalid).is_err(),
            "改状态缺理由必须拒绝"
        );
        assert_eq!(
            kanban::kanban_emit_count_for(&leader.id),
            0,
            "校验失败不广播"
        );
        let (status, _, _, _) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "done", "失败不改数据");
    }

    #[test]
    fn team_stop_fallback_should_roll_back_issue_to_todo_and_remind_pending() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-stop-rollback");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "干到一半",
            "in_progress",
            Some("member:李工-1"),
        );
        // 队长派过一封信，置上待汇报标记；停下兜底转发才会触发。
        builtin_team_send_sync(
            &state,
            &team_session_id(&leader.id),
            TeamSendToolArgs {
                issue,
                role: "李工".to_string(),
                title: "把活干了".to_string(),
                content: "把活干了".to_string(),
                conversation_id: None,
                context: TeamSendContext::Keep,
                plan_path: None,
            },
        )
        .expect("leader send");
        let pending_issue = seed_issue_with_status(&state, &leader.id, "还等着派", "todo", None);
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        kanban::kanban_emit_count_reset_for(&leader.id);
        team_forward_member_stop_report(&state, &member_id, true);

        let (status, assignee, _, note) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "todo", "停下兜底要退回待办");
        assert_eq!(assignee, "member", "人还在队里，负责人保留");
        assert!(note.contains("队员中断工作，自动退回待办"), "{note}");
        assert_eq!(kanban::kanban_emit_count_for(&leader.id), 1, "退回待办要广播");

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1);
        let hidden = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("兜底转发挂隐藏提醒");
        assert!(
            hidden.contains("已自动退回 `todo`（待办），等你重新安排"),
            "提醒话术要对齐成已自动退回待办：{hidden}"
        );
        assert!(
            hidden.contains("待办还挂着：") && hidden.contains(&format!("#{pending_issue} 还等着派")),
            "给队长的提醒要附上当前待办摘要：{hidden}"
        );
    }

    #[test]
    fn team_failure_notice_should_roll_back_issue_to_todo() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-failure-rollback");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        let issue = seed_issue_with_status(
            &state,
            &leader.id,
            "跑失败了",
            "in_progress",
            Some("member:李工-1"),
        );
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        kanban::kanban_emit_count_reset_for(&leader.id);
        team_notify_leader_member_failed(&state, &member_id, "模型请求失败");

        let (status, assignee, _, note) = kanban_issue_fields(&state, &leader.id, issue);
        assert_eq!(status, "todo", "本轮失败要退回待办");
        assert_eq!(assignee, "member", "负责人保留");
        assert!(note.contains("队员本轮失败，自动退回待办"), "{note}");
        assert_eq!(kanban::kanban_emit_count_for(&leader.id), 1);

        let mails = queued_team_mails_for(&state, &leader.id);
        assert!(!mails.is_empty(), "失败通知要照发");
        let hidden = mails
            .iter()
            .find_map(|message| {
                message
                    .provider_meta
                    .as_ref()
                    .and_then(|meta| meta.get("hiddenPromptText"))
                    .and_then(Value::as_str)
            })
            .expect("失败通知挂隐藏提醒");
        assert!(
            hidden.contains("已自动退回 `todo`（待办），等你重新安排"),
            "{hidden}"
        );
        assert!(
            hidden.contains("待办还挂着：") && hidden.contains(&format!("#{issue} 跑失败了")),
            "失败提醒要附带当前待办摘要：{hidden}"
        );
    }

    #[test]
    fn team_dismiss_should_roll_back_in_progress_and_detach_all() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-dismiss-rollback");
        recruit_member(&state, &leader.id, "李工");
        recruit_member(&state, &leader.id, "王工");
        let in_progress = seed_issue_with_status(
            &state,
            &leader.id,
            "李工在干",
            "in_progress",
            Some("member:李工-1"),
        );
        let in_review = seed_issue_with_status(
            &state,
            &leader.id,
            "王工交差",
            "in_review",
            Some("member:王工-2"),
        );
        let session = team_session_id(&leader.id);
        kanban::kanban_emit_count_reset_for(&leader.id);

        let first = test_runtime()
            .block_on(builtin_team_dismiss_member(
                &state,
                &session,
                TeamDismissMemberToolArgs {
                    display_name: "李工-1".to_string(),
                    conversation_id: None,
                },
            ))
            .expect("请离李工");
        assert_eq!(first["ok"].as_bool(), Some(true));
        let (status, assignee, _, note) = kanban_issue_fields(&state, &leader.id, in_progress);
        assert_eq!(status, "todo", "进行中退待办");
        assert_eq!(assignee, "none", "请离一律摘负责人");
        assert!(note.contains("自动退回待办并解除指派"), "{note}");

        test_runtime()
            .block_on(builtin_team_dismiss_member(
                &state,
                &session,
                TeamDismissMemberToolArgs {
                    display_name: "王工-2".to_string(),
                    conversation_id: None,
                },
            ))
            .expect("请离王工");
        let (status, assignee, _, note) = kanban_issue_fields(&state, &leader.id, in_review);
        assert_eq!(status, "in_review", "待审保持待审");
        assert_eq!(assignee, "none", "待审也要摘负责人");
        assert!(note.contains("自动解除指派"), "{note}");
        assert_eq!(kanban::kanban_emit_count_for(&leader.id), 2);
    }

    #[test]
    fn team_report_hidden_reminder_should_carry_pending_todo_summary() {
        let state = team_test_state();
        let leader = persist_team_leader(&state, "conversation-team-report-pending-todo");
        let output = recruit_member(&state, &leader.id, "李工");
        let member_id = output["conversationId"]
            .as_str()
            .expect("member id")
            .to_string();
        seed_issue_with_status(
            &state,
            &leader.id,
            "改鉴权",
            "in_progress",
            Some("member:李工-1"),
        );
        let pending_issue = seed_issue_with_status(&state, &leader.id, "等派活", "todo", None);
        set_conversation_runtime_state_and_emit(
            &state,
            &leader.id,
            MainSessionState::AssistantStreaming,
        )
        .expect("mark leader busy");

        kanban::kanban_emit_count_reset_for(&leader.id);
        builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "改完了".to_string(),
                content: "结论".to_string(),
                intent: TeamReportIntent::Report,
            },
        )
        .expect("team report");
        assert_eq!(kanban::kanban_emit_count_for(&leader.id), 1, "自动改状态要广播");

        let mails = queued_team_mails_for(&state, &leader.id);
        assert_eq!(mails.len(), 1);
        let hidden = mails[0]
            .provider_meta
            .as_ref()
            .and_then(|meta| meta.get("hiddenPromptText"))
            .and_then(Value::as_str)
            .expect("汇报挂隐藏提醒");
        assert!(
            hidden.contains(&format!(
                "待办还挂着：#{pending_issue} 等派活。请及时安排。"
            )),
            "给队长的提醒只列真正待办的那条：{hidden}"
        );
        let reported = builtin_team_report(
            &state,
            &team_session_id(&member_id),
            TeamReportToolArgs {
                title: "卡住了".to_string(),
                content: "缺口径".to_string(),
                intent: TeamReportIntent::Question,
            },
        )
        .expect("team question");
        assert!(
            !reported
                .to_string()
                .contains("待办还挂着"),
            "队员侧回执不列待办清单：{reported}"
        );
    }

    #[test]
    fn team_send_receipt_should_render_pending_todo_text() {
        let value = serde_json::json!({
            "displayName": "李工-1",
            "issueNumber": 0,
            "context": "keep",
            "pendingTodoText": "待办还挂着：#12 标题。请及时安排。",
        });
        let text = provider_tool_output_from_value("team_send", &value);
        assert!(
            text.contains("待办还挂着：#12 标题。请及时安排。"),
            "传信回执正文要带待办提醒：{text}"
        );

        let plain = serde_json::json!({
            "displayName": "李工-1",
            "issueNumber": 0,
            "context": "keep",
        });
        let plain_text = provider_tool_output_from_value("team_send", &plain);
        assert!(
            !plain_text.contains("待办还挂着"),
            "没有待办时不出这一段：{plain_text}"
        );
    }

