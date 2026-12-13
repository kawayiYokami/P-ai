    use super::*;
    use httpmock::{
        Method::GET,
        MockServer,
    };

    fn test_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime")
    }


    fn test_text_message(role: &str, text: &str, created_at: &str) -> ChatMessage {
        let speaker_agent_id = if role.eq_ignore_ascii_case("assistant") {
            Some(DEFAULT_AGENT_ID.to_string())
        } else if role.eq_ignore_ascii_case("user") {
            Some(USER_PERSONA_ID.to_string())
        } else {
            None
        };
        ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: role.to_string(),
            created_at: created_at.to_string(),
            speaker_agent_id,
            parts: vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        }
    }

    pub(crate) fn test_active_conversation_with_messages(
        messages: Vec<ChatMessage>,
        last_user_at: Option<String>,
    ) -> Conversation {
        let now = now_iso();
        Conversation {
            short_id: None,
            loaded_mcp_tools: Vec::new(),
            id: Uuid::new_v4().to_string(),
            title: "t".to_string(),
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
            last_user_at,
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
            messages,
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

    include!("config/tests.rs");
    include!("chat/tests.rs");
    include!("chat/model_resolution_tests.rs");
    include!("timer/tests.rs");
    include!("question/tests.rs");
    include!("remote_im/tests.rs");
    include!("system/tests.rs");
    include!("memory/tests.rs");
    include!("mcp/tests.rs");

    // ==================== 停止：按调度身份中止，不留跨轮次残留 ====================

    /// 停止命令不允许等待收尾。
    ///
    /// 状态组合是本轮已在跑（登记了运行中的轮次）+ 工具组正在执行 + 会话流式缓存里已有正文，
    /// 这正是旧实现走 `for _ in 0..25 { sleep(100ms) }` 轮询的入口。
    ///
    /// 为什么不允许等：abort 之后协程的收口必然会发生（落盘 partial → 置 Idle → 清流式缓存），
    /// 等它只是在用户按下停止之后白加延迟，还会把队列里的下一条一起拖住。停止只需要中止，
    /// 不需要确认中止已经完成。
    ///
    /// 阈值取 50ms：正常路径实测个位数毫秒，50ms 留足 CI 抖动；旧实现第一轮 sleep 就 100ms，
    /// 一开始就超。
    #[test]
    fn stop_chat_message_should_not_block_on_graceful_exit() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let conversation_id = "conversation-stop-latency";
            // 用与实现同一个解析入口算 key，避免测试自己猜 agent_id 而错过真正的在途轮次。
            let agent_id = resolve_runtime_control_agent_id(
                &state,
                Some(""),
                Some(conversation_id),
            )
            .unwrap_or_default();
            let chat_key = inflight_chat_key(&agent_id, Some(conversation_id));

            state
                .inflight_chat_abort_handles
                .lock()
                .expect("lock inflight chat abort handles")
                .insert(
                    chat_key.clone(),
                    InflightChatAbortEntry::Running {
                        request_id: "req-stop-latency".to_string(),
                        assistant_message_id: "assistant-stop-latency".to_string(),
                        retired_request_ids: Vec::new(),
                        tool_cancel: tokio_util::sync::CancellationToken::new(),
                        tool_killer: pai_exec::ProcessTreeKiller::new(),
                    },
                );

            // 「有流式内容」这个条件也要成立：旧实现除了看请求字段，还会读该会话的流式缓存。
            // 少这一条，守卫只守得住「有工具在跑」，守不住「有内容可等」——将来有人把等待
            // 加回来、并改按缓存判空，这个测试仍会绿。
            lock_conversation_runtime_slots(&state)
                .expect("lock runtime slots")
                .entry(conversation_id.to_string())
                .or_default()
                .stream_cache
                .assistant_text = "已经流出来的正文".to_string();

            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: agent_id.clone(),
                    conversation_id: Some(conversation_id.to_string()),
                },
                // 停止不再依赖调用方回传的部分正文：收尾由后端自己读流式缓存完成。
                request_id: Some("req-stop-latency".to_string()),
                activation_id: None,
                assistant_message_id: Some("assistant-stop-latency".to_string()),
            };

            let started = std::time::Instant::now();
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("停止不应失败");
            let elapsed = started.elapsed();
            println!("[stop-latency] stop_chat_message_inner 耗时 = {elapsed:?}");

            assert!(result.aborted, "应当中止到这一轮");
            assert!(
                elapsed < std::time::Duration::from_millis(50),
                "停止命令不允许等待收尾，实测 {elapsed:?}"
            );
        });
    }

    /// 停止**不落盘**：它只写水位、翻信号，然后立刻返回。
    ///
    /// 构造的是「这一轮正在流式输出、容器里已有正文」的状态。停止命令返回时：
    /// 会话必须还在跑、所有权还在 worker 手上、库里没有多出半截消息——
    /// 落盘与收尾全是 worker 读到信号后自己走的完结路线。
    #[test]
    fn stop_chat_message_should_not_persist_and_leave_finishing_to_worker() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();
            let conversation = test_chat_conversation("conversation-stop-persist", "active", &now);
            state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
            conversation_service_v2()
                .bootstrap_streaming_assistant_message(
                    &state,
                    &AssistantMessageBootstrapInput {
                        conversation_id: conversation.id.clone(),
                        assistant_message_id: "assistant-stop-persist".to_string(),
                        speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                        created_at: Some(now.clone()),
                        provider_meta_patch: None,
                        compaction_preserved_messages: None,
                    },
                )
                .expect("bootstrap assistant message");

            let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation.id.as_str()));
            state
                .inflight_chat_abort_handles
                .lock()
                .expect("lock inflight chat abort handles")
                .insert(
                    chat_key.clone(),
                    InflightChatAbortEntry::Running {
                        request_id: "req-stop-persist".to_string(),
                        assistant_message_id: "assistant-stop-persist".to_string(),
                        retired_request_ids: Vec::new(),
                        tool_cancel: tokio_util::sync::CancellationToken::new(),
                        tool_killer: pai_exec::ProcessTreeKiller::new(),
                    },
                );
            {
                let mut slots =
                    lock_conversation_runtime_slots(&state).expect("lock runtime slots");
                let slot = slots.entry(conversation.id.clone()).or_default();
                slot.state = MainSessionState::AssistantStreaming;
                slot.round_owner = "owner-stop-persist".to_string();
                slot.stream_cache.activation_id = "req-stop-persist".to_string();
                slot.stream_cache.request_id = "req-stop-persist".to_string();
                slot.stream_cache.agent_id = DEFAULT_AGENT_ID.to_string();
                slot.stream_cache.persisted_assistant_message_id =
                    "assistant-stop-persist".to_string();
                slot.stream_cache.assistant_text = "流到一半的正文".to_string();
            }

            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation.id.clone()),
                },
                request_id: Some("req-stop-persist".to_string()),
                activation_id: Some("req-stop-persist".to_string()),
                assistant_message_id: Some("assistant-stop-persist".to_string()),
            };
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("停止不应失败");

            assert!(result.aborted, "应当中止到这一轮");
            assert!(!result.persisted, "停止方不许代 worker 落盘");
            assert!(
                result.assistant_text.is_empty(),
                "停止方不返回正文，正文随 worker 的完结结果回前台"
            );

            // 库里那条助理消息上不该多出半截正文：落盘仍是 worker 的活。
            let stored = conversation_service_v2()
                .read_message_by_id(&state, &conversation.id, "assistant-stop-persist")
                .expect("read stored message");
            let stored_text = stored.parts.iter().find_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            });
            assert_ne!(
                stored_text,
                Some("流到一半的正文"),
                "停止方不许把流式容器里的正文写进库"
            );

            // 会话仍在跑、所有权仍在 worker 手上：它要自己走完结路线。
            assert_eq!(
                get_conversation_runtime_state(&state, &conversation.id).expect("read state"),
                MainSessionState::AssistantStreaming,
                "停止方不许把会话置空闲"
            );
            assert!(
                finish_conversation_round(&state, &conversation.id, "owner-stop-persist")
                    .expect("finish round"),
                "所有权必须还在 worker 手上，由它自己交还"
            );
            assert!(
                test_round_requested(&state, &conversation.id),
                "必须把这一轮的调度号记进待停列表，让 worker 读到并自己收尾"
            );
            assert!(
                inflight_has_running(&state, &chat_key),
                "停止方不许摘掉 worker 的登记"
            );
        });
    }

    /// 停止只做一件事：翻转本会话的结束信号，交给已经起来的 worker 自己收尾。
    /// **不中止任何协程、不作废队列**——worker 必须活着走完自己的收尾。
    #[test]
    fn stop_chat_message_without_identity_should_signal_worker() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let conversation_id = "conversation-stop-no-identity";
            let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));
            state
                .inflight_chat_abort_handles
                .lock()
                .expect("lock inflight chat abort handles")
                .insert(
                    chat_key.clone(),
                    InflightChatAbortEntry::Running {
                        request_id: "req-running".to_string(),
                        assistant_message_id: "assistant-running".to_string(),
                        retired_request_ids: Vec::new(),
                        tool_cancel: tokio_util::sync::CancellationToken::new(),
                        tool_killer: pai_exec::ProcessTreeKiller::new(),
                    },
                );
            {
                let mut slots =
                    lock_conversation_runtime_slots(&state).expect("lock runtime slots");
                let slot = slots.entry(conversation_id.to_string()).or_default();
                slot.state = MainSessionState::AssistantStreaming;
                slot.round_owner = "owner-running".to_string();
                slot.stream_cache.activation_id = "req-running".to_string();
                slot.stream_cache.request_id = "req-running".to_string();
                slot.stream_cache.persisted_assistant_message_id = "assistant-running".to_string();
            }

            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation_id.to_string()),
                },
                request_id: None,
                activation_id: None,
                assistant_message_id: None,
            };
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("无身份的停止不应失败");

            assert!(result.aborted, "无身份的停止也算一次成立的停止");
            assert!(
                inflight_has_running(&state, &chat_key),
                "不许把在跑的轮次登记摘掉：worker 要活着走完自己的收尾"
            );
            assert!(
                test_round_requested(&state, conversation_id),
                "必须把这一轮的调度号记进待停列表，让已经起来的 worker 自己停"
            );
        });
    }

    /// 确权之后、登记之前被打断：表里没有这条记录，也不许停止方替它收尾。
    ///
    /// 这一段空隙里轮次已在装配上下文但还没登记。停止只写水位、翻信号：
    /// 所有权仍归 worker，落盘凭据不许由停止方写——它自己会在下一个检查点收尾。
    #[test]
    fn stop_before_handle_registered_should_signal_without_claiming_round() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let conversation_id = "conversation-stop-before-handle";
            {
                let mut slots =
                    lock_conversation_runtime_slots(&state).expect("lock runtime slots");
                let slot = slots.entry(conversation_id.to_string()).or_default();
                slot.state = MainSessionState::AssistantStreaming;
                slot.round_owner = "owner-before-handle".to_string();
            }

            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation_id.to_string()),
                },
                request_id: None,
                activation_id: None,
                assistant_message_id: None,
            };
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("停止不应失败");

            assert!(result.aborted, "表里没有登记时也必须把这次停止算成立");
            // 这一轮还没登记、停止也没带任何身份号：没有可点名的对象，
            // 停止不在会话上造任何「已停止」状态，所有权仍归 worker。
            let slots = lock_conversation_runtime_slots(&state).expect("lock runtime slots");
            let slot = slots.get(conversation_id).expect("slot");
            assert_eq!(
                slot.round_owner, "owner-before-handle",
                "所有权必须留在 worker 手上，由它自己收尾"
            );
        });
    }

    /// worker 起来之后只认待停列表里的调度号：不看所有权令牌。
    #[test]
    fn round_stop_requested_reads_only_the_stop_list() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-stop-signal-only";

        // 没有登记：没有可等待的号，worker 不许自行判死。
        assert!(
            !round_stop_requested(&state, &[]),
            "没有本轮信号时不许自行判死"
        );

        // 本轮登记之后：没被要求停止就放行。
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");
        let round_ids = inflight_round_request_ids(&state, chat_key);
        assert!(!round_stop_requested(&state, &round_ids), "没被点名时必须放行");

        // 点名到本轮自己的号就必须承认，与时间、令牌无关。
        mark_round_stop_requested(&state, &["req-1".to_string()]).expect("mark stop");
        assert!(
            round_stop_requested(&state, &round_ids),
            "点名到本轮，worker 必须立刻认到"
        );

        // 别的轮次的号留在列表里也伤不到这一轮。
        clear_round_stop_requested(&state, &["req-1".to_string()]);
        mark_round_stop_requested(&state, &["req-other".to_string()]).expect("mark other");
        assert!(
            !round_stop_requested(&state, &round_ids),
            "别人的号不许命中这一轮"
        );
    }

    /// 队员会话的智能体本身就是外部智能体：不需要在会话上再手动绑一次执行者，
    /// 也不该因此退回内置调度。同时钉住「正文在 parts 里」这个前端真实形态。
    ///
    /// 前提是这确实是一条队员会话（`team.membership` 有值）：普通会话即使人格配了 external
    /// 也永远走内置，见 `plain_conversation_is_never_dispatched_to_external`。
    #[test]
    fn conversation_whose_agent_is_external_should_use_the_external_channel() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();

            let dir = std::env::temp_dir().join(format!("pai-ext-persona-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("建临时目录");
            let script = dir.join("fake-claude.cmd");
            let body = concat!(
                "@echo off\n",
                "echo {\"type\":\"system\",\"session_id\":\"ses-77\"}\n",
                "echo {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[",
                "{\"type\":\"text\",\"text\":\"external-ok\"},",
                "{\"type\":\"tool_use\",\"id\":\"call-1\",\"name\":\"Bash\",\"input\":{\"command\":\"pwd\"}}]}}\n",
                "echo {\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[",
                "{\"type\":\"tool_result\",\"tool_use_id\":\"call-1\",\"content\":\"C:/work\",\"is_error\":false}]}}\n",
                "echo {\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"session_id\":\"ses-77\",\"result\":\"done\"}\n",
            );
            std::fs::write(&script, body.replace('\n', "\r\n")).expect("写假程序");

            let mut agents = state_read_agents_cached(&state).expect("读人格列表");
            let mut external_agent = agents
                .iter()
                .find(|agent| agent.id == DEFAULT_AGENT_ID)
                .or_else(|| agents.first())
                .cloned()
                .expect("至少有一个内置人格");
            external_agent.id = "agent-external-by-persona".to_string();
            external_agent.name = "外部测试".to_string();
            external_agent.system_prompt = String::new();
            external_agent.external = Some(ExternalAgentSpec {
                backend: "claude".to_string(),
                program: Some(script.to_string_lossy().into_owned()),
                cwd: Some(dir.to_string_lossy().into_owned()),
                model: None,
                thinking_level: None,
                models: Vec::new(),
            });
            agents.push(external_agent);
            state_write_agents_cached(&state, &agents).expect("写入外部智能体");

            let mut conversation =
                test_chat_conversation("conversation-external-by-persona", "active", &now);
            conversation.agent_id = "agent-external-by-persona".to_string();
            // 队员会话才可能走外部：执行者由会话身份决定，不由人格上有没有 external 决定。
            conversation.team.membership = Some(TeamMembership {
                leader_conversation_id: "conversation-external-by-persona-leader".to_string(),
                number: 1,
                name: "外部队员".to_string(),
                duty: String::new(),
                pending_report: false,
                pending_report_anchor: None,
            });
            state_schedule_conversation_persist(&state, &conversation)
                .expect("persist conversation");

            let channel = tauri::ipc::Channel::new(|_| Ok(()));
            let request = SendChatRequest {
                trigger_only: false,
                session: Some(SessionSelector {
                    api_config_id: None,
                    agent_id: "agent-external-by-persona".to_string(),
                    conversation_id: Some(conversation.id.clone()),
                }),
                // 前端真实形态：正文在 parts 里，text / displayText 都是空的。
                payload: ChatInputPayload {
                    text: None,
                    display_text: None,
                    parts: Some(vec![ChatIngressPart::Text {
                        text: "盘点一下能力".to_string(),
                    }]),
                    images: None,
                    audios: None,
                    attachments: None,
                    model: None,
                    extra_text_blocks: None,
                    mentions: None,
                    provider_meta: None,
                },
                speaker_agent_id: None,
                trace_id: Some("req-external-by-persona".to_string()),
                assistant_message_id: None,
                oldest_queue_created_at: None,
                remote_im_activation_sources: Vec::new(),
                runtime_context: None,
            };

            let result = send_chat_message_inner(request, &state, &channel, None)
                .await
                .expect("人格是外部智能体时应当走外部通道");
            assert_eq!(
                result.assistant_text, "external-ok",
                "正文必须来自外部智能体，而不是内置调度"
            );

            let binding = read_conversation_external_binding(&state, &conversation.id)
                .expect("跑完一轮后会话应当带上外部绑定");
            assert_eq!(
                binding.session_id.as_deref(),
                Some("ses-77"),
                "续接 id 要写回会话，下一次从这里续上"
            );

            // 工具调用与结果按事件原样追加到这条 assistant 消息上。
            let assistant_message = conversation_service_v2()
                .get_raw_message_by_id(&state, &conversation.id, result
                    .assistant_message
                    .as_ref()
                    .expect("应当带回 assistant 消息")
                    .id
                    .as_str())
                .expect("读回 assistant 消息");
            let tool_events = assistant_message.tool_call.unwrap_or_default();
            assert_eq!(tool_events.len(), 2, "一条 tool_call + 一条 tool result");
            assert_eq!(
                tool_events[0]["tool_calls"][0]["id"].as_str(),
                Some("call-1"),
                "工具调用按原样落盘"
            );
            assert_eq!(
                tool_events[1]["tool_call_id"].as_str(),
                Some("call-1"),
                "工具结果挂在同一个 call id 上"
            );
        });
    }

    /// 续接身份按「实际会起的可执行体」判，不按文件名主干。
    ///
    /// 场景清单对应 `same_external_cli_identity` 的四种取舍：不同目录的同名程序不算同一个、
    /// 缺省与显式默认名算同一个、换模型/档位不影响、换 backend 或换了起不了的 backend
    /// 都不续接。
    #[test]
    fn external_resume_identity_follows_the_actual_program() {
        let binding = |backend: &str, program: Option<&str>| ExternalAgentBinding {
            backend: backend.to_string(),
            program: program.map(str::to_string),
            cwd: None,
            session_id: None,
            model: None,
            thinking_level: None,
        };

        // 不同目录下的同名可执行体不是同一个外部智能体：宁可新建，不拿旧 id 去续别人的会话。
        assert!(
            !same_external_cli_identity(
                &binding("codex", Some("tools/a/codex.cmd")),
                &binding("codex", Some("tools/b/codex.cmd")),
            ),
            "同名不同目录不算同一个可执行体"
        );

        // 缺省 program 归到适配器默认名：缺省与显式写同一个名字是同一个程序。
        assert!(
            same_external_cli_identity(&binding("claude", None), &binding("claude", Some("claude"))),
            "缺省与显式默认名应当续接"
        );
        assert!(
            same_external_cli_identity(&binding("qoder", None), &binding("qoder", Some("qodercli"))),
            "ACP 家族的缺省程序名来自 acp_launch"
        );

        // 换模型或档位不影响续接身份。
        let mut with_selection = binding("claude", None);
        with_selection.model = Some("claude-sonnet-4-5".to_string());
        with_selection.thinking_level = Some("high".to_string());
        assert!(
            same_external_cli_identity(&binding("claude", None), &with_selection),
            "换模型不该重置外部会话"
        );

        // 换 backend 就是换外部智能体。
        assert!(
            !same_external_cli_identity(&binding("claude", None), &binding("codex", None)),
            "换 backend 不续接"
        );

        // backend 大小写不影响续接身份：归一化之后 `Claude` 与 `claude` 是同一个程序。
        //
        // 旧实现让大写那一侧落进 ACP 兜底、起不来，于是「配置把 backend 写成大写」被
        // 变成了「悄悄丢掉续接，每轮都新建会话」——这正是归一化要修的那另一半。
        assert!(
            same_external_cli_identity(&binding("claude", None), &binding("Claude", None)),
            "backend 大小写不影响续接身份"
        );
    }

    /// 换模型不得顺手把会话的思考档位抹掉。
    ///
    /// 输入区没有档位入口，切换模型时 `thinking_level` 恒为 `None`。早先实现无条件覆盖，
    /// 于是人物上配的 `high` 会在换模型那一刻被静默清空、下一轮退回外部智能体默认。
    /// 这条守卫锁住「只换模型时档位保持原样」，也锁住「显式要求改档位时才真的改」。
    #[test]
    fn switching_external_model_keeps_the_conversation_thinking_level() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut agents = state_read_agents_cached(&state).expect("读人格列表");
        let mut external_agent = agents.first().cloned().expect("至少有一个内置人格");
        external_agent.id = "agent-switch-model".to_string();
        external_agent.name = "换模型测试".to_string();
        external_agent.system_prompt = String::new();
        external_agent.external = Some(ExternalAgentSpec {
            backend: "claude".to_string(),
            program: Some("claude".to_string()),
            cwd: None,
            model: Some("persona-default".to_string()),
            thinking_level: Some("high".to_string()),
            models: Vec::new(),
        });
        agents.push(external_agent);
        state_write_agents_cached(&state, &agents).expect("写入外部智能体");

        let mut conversation =
            test_chat_conversation("conversation-switch-model", "active", &now);
        conversation.agent_id = "agent-switch-model".to_string();
        conversation.team.membership = Some(TeamMembership {
            leader_conversation_id: "conversation-switch-model-leader".to_string(),
            number: 1,
            name: "换模型队员".to_string(),
            duty: String::new(),
            pending_report: false,
            pending_report_anchor: None,
        });
        conversation.external_agent = Some(ExternalAgentBinding {
            backend: "claude".to_string(),
            program: Some("claude".to_string()),
            cwd: None,
            session_id: Some("ses-keep".to_string()),
            model: Some("old-model".to_string()),
            thinking_level: Some("high".to_string()),
        });
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        // 只换模型：档位不动。
        test_runtime()
            .block_on(set_conversation_external_model_inner(
                &state,
                &conversation.id,
                Some("new-model"),
                None,
                false,
            ))
            .expect("写会话模型");
        let binding =
            read_conversation_external_binding(&state, &conversation.id).expect("仍是外部会话");
        assert_eq!(binding.model.as_deref(), Some("new-model"), "模型要换成新的");
        assert_eq!(
            binding.thinking_level.as_deref(),
            Some("high"),
            "只换模型时档位必须保持原样，不能被顺手清空"
        );
        assert_eq!(
            binding.session_id.as_deref(),
            Some("ses-keep"),
            "换模型不算换外部智能体，续接 id 要留住"
        );

        // 显式要求改档位：这次才真的写进去。
        test_runtime()
            .block_on(set_conversation_external_model_inner(
                &state,
                &conversation.id,
                Some("new-model"),
                Some("low"),
                true,
            ))
            .expect("写会话档位");
        let binding =
            read_conversation_external_binding(&state, &conversation.id).expect("仍是外部会话");
        assert_eq!(
            binding.thinking_level.as_deref(),
            Some("low"),
            "显式要求改档位时才覆盖"
        );
    }

    /// 换绑只在换了程序时清旧对端会话：只换模型时同一程序，旧续接继续用。
    #[test]
    fn rebind_only_clears_the_session_when_the_program_changes() {
        let mut stored = ExternalAgentBinding {
            backend: "claude".to_string(),
            program: Some("claude".to_string()),
            cwd: None,
            session_id: Some("ses-old".to_string()),
            model: None,
            thinking_level: None,
        };
        let mut fresh = ExternalAgentBinding {
            session_id: None,
            ..stored.clone()
        };
        assert_eq!(
            stale_session_for_rebind(&stored, &fresh),
            None,
            "只换模型不算换程序，旧会话继续续接"
        );

        fresh.backend = "copilot".to_string();
        fresh.program = Some("copilot".to_string());
        assert_eq!(
            stale_session_for_rebind(&stored, &fresh).as_deref(),
            Some("ses-old"),
            "换了程序后旧续接在新程序上没有意义，要请旧程序清掉"
        );

        stored.session_id = None;
        assert_eq!(
            stale_session_for_rebind(&stored, &fresh),
            None,
            "没有续接 id 就没有要清的对端会话"
        );
    }

    /// 队员人格撤销之后，会话上的旧绑定不再被当成执行配置。
    ///
    /// 元数据里的旧 binding 只是续接 id 的存放处：人格不再提供外部配置，它就不能继续指挥
    /// 外部智能体，也不能把旧模型带回来。
    #[test]
    fn revoked_team_member_agent_stops_external_dispatch() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut agents = state_read_agents_cached(&state).expect("读人格列表");
        let mut external_agent = agents.first().cloned().expect("至少有一个内置人格");
        external_agent.id = "agent-team-external-revoked".to_string();
        external_agent.name = "撤外部测试".to_string();
        external_agent.system_prompt = String::new();
        external_agent.external = Some(ExternalAgentSpec {
            backend: "claude".to_string(),
            program: Some("claude".to_string()),
            cwd: None,
            model: Some("claude-sonnet-4-5".to_string()),
            thinking_level: Some("high".to_string()),
            models: Vec::new(),
        });
        agents.push(external_agent);
        state_write_agents_cached(&state, &agents).expect("写入外部智能体");

        let mut conversation =
            test_chat_conversation("conversation-team-member-revoked", "active", &now);
        conversation.agent_id = "agent-team-external-revoked".to_string();
        conversation.team.membership = Some(TeamMembership {
            leader_conversation_id: "conversation-team-member-revoked-leader".to_string(),
            number: 1,
            name: "撤外部队员".to_string(),
            duty: String::new(),
            pending_report: false,
            pending_report_anchor: None,
        });
        // 历史数据：上一轮写回留下的旧绑定，模型还是那时候的值。
        conversation.external_agent = Some(ExternalAgentBinding {
            backend: "claude".to_string(),
            program: Some("claude".to_string()),
            cwd: None,
            session_id: Some("ses-old".to_string()),
            model: Some("old-model".to_string()),
            thinking_level: Some("low".to_string()),
        });
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let binding = read_conversation_external_binding(&state, &conversation.id)
            .expect("人格在的时候应当认外部智能体");
        // 模型与档位属于会话：这条会话上记过模型就以会话为准，
        // 人格上那份只是新建会话时的默认值，不回头覆盖已有会话。
        assert_eq!(
            binding.model.as_deref(),
            Some("old-model"),
            "模型来自会话记录，不是人格上的默认值"
        );
        assert_eq!(
            binding.thinking_level.as_deref(),
            Some("low"),
            "档位同样来自会话记录"
        );
        assert_eq!(binding.session_id.as_deref(), Some("ses-old"), "同一外部智能体续接旧会话");

        // 撤销外部配置：人格不再提供 external，等同于停用之后拿不到执行配置。
        let mut agents = state_read_agents_cached(&state).expect("读人格列表");
        if let Some(agent) = agents
            .iter_mut()
            .find(|agent| agent.id == "agent-team-external-revoked")
        {
            agent.external = None;
        }
        state_write_agents_cached(&state, &agents).expect("撤掉外部配置");

        assert!(
            read_conversation_external_binding(&state, &conversation.id).is_none(),
            "人格不再提供外部配置后，旧快照不能把这个会话拽回外部"
        );
    }

    /// 普通会话绑定外部人格时就走外部：执行者由人格决定，不由「是不是队员会话」决定。
    ///
    /// 用户在主会话里选中外部智能体，就是要求它来跑。若在这里静默落回内置模型，
    /// 界面上会挂着外部智能体 的名字和头像、日志里写着它在思考，实际烧的是 PAI 自己的模型——
    /// 那是把用户骗在明处。
    #[test]
    fn plain_conversation_with_external_agent_should_dispatch_to_external() {
        let state = test_chat_runtime_state();
        let mut agents = state_read_agents_cached(&state).expect("读人格列表");
        let mut external_agent = agents.first().cloned().expect("至少有一个内置人格");
        external_agent.id = "agent-external-for-plain".to_string();
        external_agent.name = "普通会话外部测试".to_string();
        external_agent.system_prompt = String::new();
        external_agent.external = Some(ExternalAgentSpec {
            backend: "claude".to_string(),
            program: Some("pai-local-agent.cmd".to_string()),
            cwd: None,
            model: Some("claude-sonnet-4-5".to_string()),
            thinking_level: Some("high".to_string()),
            models: Vec::new(),
        });
        agents.push(external_agent);
        state_write_agents_cached(&state, &agents).expect("写入外部智能体");

        let now = now_iso();
        let mut conversation =
            test_chat_conversation("conversation-plain-with-external-agent", "active", &now);
        conversation.agent_id = "agent-external-for-plain".to_string();
        // 历史数据里留着的旧绑定只当续接 id 的存放处，执行配置一律从人格现读。
        conversation.external_agent = Some(ExternalAgentBinding {
            backend: "claude".to_string(),
            // 程序与人格上的一致，才谈得上续接；换成别的可执行体就不该接这条 id。
            program: Some("pai-local-agent.cmd".to_string()),
            cwd: None,
            session_id: Some("ses-plain".to_string()),
            model: Some("old-model".to_string()),
            thinking_level: None,
        });
        state_schedule_conversation_persist(&state, &conversation)
            .expect("persist conversation");

        let binding = read_conversation_external_binding(&state, &conversation.id)
            .expect("人格带 external 的普通会话必须走外部通道");
        assert_eq!(
            binding.program.as_deref(),
            Some("pai-local-agent.cmd"),
            "执行身份必须从人格现读，不用会话上的旧快照"
        );
        assert_eq!(
            binding.session_id.as_deref(),
            Some("ses-plain"),
            "程序没变时续接 id 照旧沿用"
        );
    }

    /// 委托线程不经过这条路径。
    ///
    /// 委托会话不在会话库里，它的执行者由委托自己的路径按目标人格直读 spec
    /// （`delegate_runtime::delegate_external_spec`），不走会话绑定判定。这里钉住的是
    /// 「本函数对外部人格已经没有任何入口」：签名单上就没有「请求里点名的人格」这个来源，
    /// 普通会话与远程应答也就不可能靠一次请求参数被偷成外部执行。
    #[test]
    fn delegate_conversations_are_not_resolved_by_conversation_binding() {
        let state = test_chat_runtime_state();
        let mut agents = state_read_agents_cached(&state).expect("读人格列表");
        let mut external_agent = agents.first().cloned().expect("至少有一个内置人格");
        external_agent.id = "agent-delegate-external".to_string();
        external_agent.name = "委托外部测试".to_string();
        external_agent.system_prompt = String::new();
        external_agent.external = Some(ExternalAgentSpec {
            backend: "claude".to_string(),
            program: Some("pai-local-agent.cmd".to_string()),
            cwd: None,
            model: None,
            thinking_level: None,
            models: Vec::new(),
        });
        agents.push(external_agent);
        state_write_agents_cached(&state, &agents).expect("写入外部智能体");

        // 会话 id 在会话库里根本不存在，模拟委托线程；即使人格里挂着 external，本函数也不接管。
        assert!(
            read_conversation_external_binding(&state, "delegate-not-in-conversation-store")
                .is_none(),
            "委托会话的执行者由委托路径解析，不从会话绑定取"
        );
    }

    /// 委托会话的消息只能落进委托存储：走会话库会直接报「会话不存在」。
    #[test]
    fn delegate_conversation_accepts_appended_user_message() {
        let runtime = test_runtime();
        runtime.block_on(async {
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
                    title: "委托存储守卫".to_string(),
                    why: "验证委托会话收得下用户消息".to_string(),
                    goal: "验证委托会话写入".to_string(),
                    todo: String::new(),
                    prompt: String::new(),
                    notify_assistant_when_done: false,
                    call_stack: Vec::new(),
                },
            )
            .expect("create delegate record");
            let mut conversation = test_chat_conversation(&entry.delegate_id, "active", &now);
            conversation.conversation_kind = CONVERSATION_KIND_DELEGATE.to_string();
            conversation.root_conversation_id = Some(entry.conversation_id.clone());
            conversation.delegate_id = Some(entry.delegate_id.clone());
            conversation.messages.push(ChatMessage {
                id: "msg-seed".to_string(),
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: None,
                parts: vec![MessagePart::Text {
                    text: "开场".to_string(),
                    reasoning_content: None,
                }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
                meme_annotations: None,
            });
            delegate_conversation_store_write(&state.data_path, &conversation)
                .expect("写委托会话");

            conversation_service_v2()
                .append_user_message(
                    &state,
                    &UserMessageAppendInput {
                        conversation_id: conversation.id.clone(),
                        message: ChatMessage {
                            id: "msg-guard".to_string(),
                            role: "user".to_string(),
                            created_at: now.clone(),
                            speaker_agent_id: None,
                            parts: vec![MessagePart::Text {
                                text: "委托里的这一句".to_string(),
                                reasoning_content: None,
                            }],
                            extra_text_blocks: Vec::new(),
                            provider_meta: None,
                            tool_call: None,
                            mcp_call: None,
                            meme_annotations: None,
                        },
                        memory_recall_ids: Vec::new(),
                    },
                )
                .await
                .expect("委托会话必须收得下用户消息");

            let stored = delegate_runtime_thread_conversation_get(&state, &conversation.id)
                .expect("读回委托会话")
                .expect("委托会话应当存在");
            assert!(
                stored.messages.iter().any(|message| message.id == "msg-guard"),
                "用户消息要落进委托存储"
            );
        });
    }

    /// 人格上的模型与档位必须带到执行绑定上。
    ///
    /// 只存在配置里、执行时不传，就是「界面上能选，跑起来还是外部智能体自己的默认」——
    /// 这条通道断在哪一环都看不出来，所以钉住这一段映射。
    #[test]
    fn external_binding_carries_model_and_thinking_level_from_spec() {
        let spec = ExternalAgentSpec {
            backend: "acp".to_string(),
            program: Some("opencode".to_string()),
            cwd: Some("   ".to_string()),
            model: Some("anthropic/claude-x".to_string()),
            thinking_level: Some("high".to_string()),
            models: Vec::new(),
        };

        let binding = binding_from_spec(&spec);
        assert_eq!(binding.backend, "acp");
        assert_eq!(binding.program.as_deref(), Some("opencode"));
        assert_eq!(binding.model.as_deref(), Some("anthropic/claude-x"));
        assert_eq!(binding.thinking_level.as_deref(), Some("high"));
        assert_eq!(binding.cwd, None, "空白目录等于没填");
        assert!(
            binding.session_id.is_none(),
            "续接 id 只从会话元数据来，不该由人格配置提供"
        );
    }

    /// 外部执行取正文：`text` → `parts` → 系统文本块，逐级兜底。
    ///
    /// 前端允许「正文为空、只带系统块」发送（输入框空着但有上下文注入）。
    /// 少读一路，那条本来有内容的消息就会被判成空正文并报错。
    #[test]
    fn external_turn_text_falls_back_through_parts_and_extra_blocks() {
        let request = |payload: ChatInputPayload| SendChatRequest {
            trigger_only: false,
            session: Some(SessionSelector {
                api_config_id: None,
                agent_id: DEFAULT_AGENT_ID.to_string(),
                conversation_id: Some("conversation-text".to_string()),
            }),
            payload,
            speaker_agent_id: None,
            trace_id: None,
            assistant_message_id: None,
            oldest_queue_created_at: None,
            remote_im_activation_sources: Vec::new(),
            runtime_context: None,
        };
        let empty_payload = |text: Option<&str>, parts: Option<Vec<ChatIngressPart>>, blocks: Option<Vec<&str>>| {
            ChatInputPayload {
                text: text.map(str::to_string),
                display_text: None,
                parts,
                images: None,
                audios: None,
                attachments: None,
                model: None,
                extra_text_blocks: blocks.map(|items| items.into_iter().map(str::to_string).collect()),
                mentions: None,
                provider_meta: None,
            }
        };

        assert_eq!(
            external_turn_user_text(&request(empty_payload(Some("原话"), None, None))),
            "原话"
        );
        assert_eq!(
            external_turn_user_text(&request(empty_payload(
                None,
                Some(vec![ChatIngressPart::Text {
                    text: "分片正文".to_string()
                }]),
                None
            ))),
            "分片正文"
        );
        assert_eq!(
            external_turn_user_text(&request(empty_payload(
                Some("   "),
                Some(Vec::new()),
                Some(vec!["系统块一", "  ", "系统块二"])
            ))),
            "系统块一
系统块二",
            "正文为空时系统块也要能当正文发出去"
        );
    }

    /// 绑定上的模型与档位必须出现在这一轮的请求里，否则 ACP 那边永远拿不到。
    #[test]
    fn external_turn_request_carries_the_binding_selection() {
        let binding = ExternalAgentBinding {
            backend: "acp".to_string(),
            program: Some("opencode".to_string()),
            cwd: None,
            session_id: Some("s-1".to_string()),
            model: Some("anthropic/claude-x".to_string()),
            thinking_level: Some("high".to_string()),
        };

        let turn = external_turn_request(
            &binding,
            "hi".to_string(),
            ".".to_string(),
            binding.session_id.clone(),
            tokio_util::sync::CancellationToken::new(),
            Vec::new(),
        );
        assert_eq!(turn.model.as_deref(), Some("anthropic/claude-x"));
        assert_eq!(turn.thinking_level.as_deref(), Some("high"));
        assert_eq!(turn.resume_session_id.as_deref(), Some("s-1"));
        assert!(turn.mcp_servers.is_empty());
    }

    /// 附件路径行拼在正文末尾；正文为空时它就是正文。
    #[test]
    fn prompt_text_appends_attachment_lines_without_touching_the_original() {
        let lines = vec![
            r"[附件图片] E:\shots\a.png（1920x1080）".to_string(),
            r"[附件文件] E:\docs\a.pdf（application/pdf）".to_string(),
        ];
        assert_eq!(
            prompt_text_with_attachments("看图", &lines),
            "看图\n\n[附件图片] E:\\shots\\a.png（1920x1080）\n[附件文件] E:\\docs\\a.pdf（application/pdf）"
        );
        assert_eq!(
            prompt_text_with_attachments("", &lines),
            "[附件图片] E:\\shots\\a.png（1920x1080）\n[附件文件] E:\\docs\\a.pdf（application/pdf）",
            "只有附件时不能留空正文"
        );
        assert_eq!(prompt_text_with_attachments("看图", &[]), "看图");
    }

    /// 只有 ACP 通道拿得到内容块；其余执行者一律走正文路径兜底。
    #[test]
    fn only_acp_backends_accept_attachment_blocks() {
        for backend in ["acp", "agy", "qoder", "kimi", "kiro", "traecli", "grok", "devin"] {
            assert!(
                backend_uses_acp(backend, None),
                "{backend} 走 ACP，附件应作为内容块发送"
            );
        }
        for backend in ["claude", "codebuddy", "codex", "pi", "dsh", "copilot", "muse"] {
            assert!(
                !backend_uses_acp(backend, None),
                "{backend} 没有 ACP 内容块，附件应落到正文路径"
            );
        }
    }

    /// 通道先关时必须去问执行任务的结论。
    ///
    /// 起进程失败、进程秒退，都会让发送端先被丢掉；此时 `rx.recv()` 直接给出
    /// `None`，而执行任务的失败结论同样已经就绪。把通道关闭读成「跑完了」，
    /// 用户就只看到一条空回复，连「为什么失败」都拿不到。
    #[test]
    fn external_turn_channel_close_keeps_the_failure_reason() {
        let (session_id, stop, usage) =
            resolve_closed_channel_stop(Ok(Err("启动 opencode 失败（实际执行 opencode）: 不是有效的 Win32 应用".to_string())));
        assert!(session_id.is_none());
        assert!(usage.is_none(), "没有应答就没有用量，不许补造");
        match stop {
            ExternalStopReason::Failed(reason) => {
                assert!(
                    reason.contains("启动 opencode 失败"),
                    "失败原因要原样带到终态，实际: {reason}"
                );
            }
            other => panic!("通道关闭不该被当成正常完成，实际: {other:?}"),
        }
    }

    /// 通道关闭时，对端已经报出来的续接 id 与用量仍要留下。
    #[test]
    fn external_turn_channel_close_keeps_peer_session_id() {
        let (session_id, stop, usage) = resolve_closed_channel_stop(Ok(Ok(ExternalTurnOutput {
            session_id: Some("peer-session-1".to_string()),
            stop_reason: ExternalStopReason::Completed,
            usage: Some(serde_json::json!({ "inputTokens": 2160, "outputTokens": 493 })),
        })));
        assert_eq!(session_id.as_deref(), Some("peer-session-1"));
        assert_eq!(stop, ExternalStopReason::Completed);
        assert_eq!(
            usage.as_ref().and_then(|value| value["outputTokens"].as_u64()),
            Some(493),
            "应答里的用量要原样带到收尾，否则这一轮的用量就丢了"
        );
    }

    /// ACP 用量原值无损落盘为 8 元组：不把 `cachedReadTokens` 合成进 `inputTokens`。
    #[test]
    fn external_usage_maps_to_octuple_without_mutating_input() {
        let usage = serde_json::json!({
            "inputTokens": 2160,
            "outputTokens": 493,
            "cachedReadTokens": 12417,
            "cachedWriteTokens": 0,
            "thoughtTokens": 451,
            "totalTokens": 15070,
        });
        let octuple = external_usage_octuple(&usage).expect("有输入就必须给得出 8 元组");
        assert_eq!(octuple, [2160, 493, 15070, 12417, 0, 0, 0, 451]);

        // snake_case 也认：换一家外部智能体 不能整轮用量静默消失。
        let snake = serde_json::json!({
            "input_tokens": 10,
            "output_tokens": 2,
            "cached_read_tokens": 5,
            "cached_write_tokens": 1,
        });
        assert_eq!(
            external_usage_octuple(&snake),
            Some([10, 2, 0, 5, 1, 0, 0, 0])
        );

        // 没有输入就当没收到用量：不写全 0 的假数据。缺其它分项按 0 算，0 本身是真值。
        assert_eq!(
            external_usage_octuple(&serde_json::json!({ "outputTokens": 7 })),
            None
        );
    }

    /// 外部轮落进 `provider_meta` 的两块量：分项 `u` 与上下文占用水位。
    ///
    /// 占用键与内部那一份（`merge_last_tool_call_usage_into_provider_meta`）同名同口径，
    /// 前端按同一组字段读，所以这里连键名一起锁住。
    #[test]
    fn external_provider_meta_patch_writes_usage_and_context_windows() {
        // 实测帧：`usage_update` 的 used/size + prompt 应答的分项。
        let patch = external_provider_meta_patch(
            Some([2160, 493, 15070, 12417, 0, 0, 0, 451]),
            Some((14491, 1048576)),
        )
        .expect("两块量都有就必须给得出 patch");
        assert_eq!(
            patch["u"],
            serde_json::json!([2160, 493, 15070, 12417, 0, 0, 0, 451])
        );
        assert_eq!(patch["providerPromptTokens"], serde_json::json!(14491));
        assert_eq!(patch["effectivePromptTokens"], serde_json::json!(14491));
        assert_eq!(
            patch["effectivePromptSource"],
            serde_json::json!("external_usage_update")
        );
        assert_eq!(patch["contextWindowTokens"], serde_json::json!(1048576));
        assert_eq!(
            patch["contextUsagePercent"],
            serde_json::json!(1),
            "14491/1048576 = 1.38%，四舍五入为 1"
        );
        let ratio = patch["contextUsageRatio"].as_f64().expect("ratio 必须是浮点");
        assert!(
            (ratio - 14491.0 / 1048576.0).abs() < 1e-9,
            "占用率必须按对端报的 size 算，实际: {ratio}"
        );
        assert_eq!(
            patch.as_object().map(serde_json::Map::len),
            Some(7),
            "只写这 7 个键（u + 6 个占用键），不多写"
        );

        // 半场：只有应答用量，没有 usage_update——不写占用键，也不补 0。
        let usage_only = external_provider_meta_patch(Some([10, 2, 0, 5, 0, 0, 0, 0]), None)
            .expect("有 u 就要落 u");
        assert_eq!(
            usage_only,
            serde_json::json!({ "u": [10, 2, 0, 5, 0, 0, 0, 0] })
        );

        // 半场：只有 usage_update，没有应答用量——不写 u。
        let context_only = external_provider_meta_patch(None, Some((524288, 1048576)))
            .expect("有水位就要落水位");
        assert!(
            context_only.get("u").is_none(),
            "拿不到用量就不能写 u，实际: {context_only}"
        );
        assert_eq!(context_only["contextUsagePercent"], serde_json::json!(50));

        // 窗口为 0 算不出占用率：只留 u，交给前端按「无数据」处理。
        assert_eq!(
            external_provider_meta_patch(Some([1, 1, 0, 0, 0, 0, 0, 0]), Some((500, 0))),
            Some(serde_json::json!({ "u": [1, 1, 0, 0, 0, 0, 0, 0] }))
        );

        // 两块都没有（没收过 Usage 事件）：什么都不写，不写空对象。
        assert_eq!(external_provider_meta_patch(None, None), None);
    }

    /// 占用率事件：拆出投递层之后，内部那一套字段名、公式、clamp 必须一个字节不变。
    ///
    /// 这条锁的是「非外部会话表现与拆分前一致」——拆分最容易改坏的就是这里：
    /// 窗口改成外部那份、percent 换成别的取整方式，内部会话的环就会跟着变。
    #[test]
    fn context_usage_update_event_keeps_provider_fields_and_percent() {
        let event = context_usage_update_event("conversation-1", 64000, 128000)
            .expect("有用量就必须造得出事件");
        assert_eq!(event.kind.as_deref(), Some("context_usage_update"));
        assert_eq!(event.reason.as_deref(), Some("provider_request_usage"));
        assert!(event.delta.is_empty(), "占用事件不带正文增量");
        let message: serde_json::Value =
            serde_json::from_str(event.message.as_deref().expect("必须带 message")).expect("message 是 JSON");
        assert_eq!(message["conversationId"], serde_json::json!("conversation-1"));
        assert_eq!(message["providerPromptTokens"], serde_json::json!(64000));
        assert_eq!(message["contextWindowTokens"], serde_json::json!(128000));
        assert_eq!(message["contextUsagePercent"], serde_json::json!(50));
        assert_eq!(message["contextUsageRatio"], serde_json::json!(0.5));
        assert_eq!(
            message["source"],
            serde_json::json!("provider_prompt_tokens"),
            "来源标必须与内部既有约定一致，前端按它判断这是真的用量"
        );
        assert_eq!(message["eventReason"], serde_json::json!("provider_request_usage"));

        // 溢出窗口：percent 封顶 100，ratio 不封顶（前端按 ratio 自己算展示）。
        let overflow = context_usage_update_event("conversation-1", 200000, 128000)
            .expect("超出窗口也要给出事件");
        let overflow_message: serde_json::Value =
            serde_json::from_str(overflow.message.as_deref().expect("必须带 message")).expect("message 是 JSON");
        assert_eq!(overflow_message["contextUsagePercent"], serde_json::json!(100));

        // 窗口为 0 按 1 处理：沿用拆分前 `.max(1)` 的行为，不能让 ratio 变成 inf。
        let zero_window =
            context_usage_update_event("conversation-1", 10, 0).expect("窗口 0 也要给出事件");
        let zero_message: serde_json::Value =
            serde_json::from_str(zero_window.message.as_deref().expect("必须带 message")).expect("message 是 JSON");
        assert_eq!(zero_message["contextWindowTokens"], serde_json::json!(1));
        assert_eq!(zero_message["contextUsagePercent"], serde_json::json!(100));

        // 没有真实用量就不推：不推 0%，也不推空窗口。
        assert!(
            context_usage_update_event("conversation-1", 0, 128000).is_none(),
            "拿不到用量就什么都不推"
        );
    }

    /// 执行任务本身崩了，也要变成这一轮可读的失败原因。
    #[test]
    fn external_turn_channel_close_reports_runner_crash() {
        let (_, stop, _usage) =
            resolve_closed_channel_stop(Err("外部执行任务异常：join error".to_string()));
        match stop {
            ExternalStopReason::Failed(reason) => assert!(reason.contains("外部执行任务异常")),
            other => panic!("任务异常必须落成失败，实际: {other:?}"),
        }
    }

    /// 外部通道续接：第二次执行必须把上一次拿到的 session id 带回去。
    ///
    /// 走正式路径：队员会话 + 人格自带 external 配置，续接判定与生产分派同一套
    /// （`read_conversation_external_binding`）。
    #[test]
    fn external_channel_resumes_the_previous_session() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();

            let dir = std::env::temp_dir().join(format!("pai-external-resume-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("建临时目录");
            let script = dir.join("fake-claude.cmd");
            // 把收到的参数原样吐进正文：这一轮带没带 --resume，一眼看得见。
            let body = concat!(
                "@echo off\n",
                "echo {\"type\":\"system\",\"session_id\":\"ses-r\"}\n",
                "echo {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[",
                "{\"type\":\"text\",\"text\":\"args:%*\"}]}}\n",
                "echo {\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"session_id\":\"ses-r\",\"result\":\"done\"}\n",
            );
            std::fs::write(&script, body.replace('\n', "\r\n")).expect("写假程序");

            let mut agents = state_read_agents_cached(&state).expect("读人格列表");
            let mut external_agent = agents
                .iter()
                .find(|agent| agent.id == DEFAULT_AGENT_ID)
                .or_else(|| agents.first())
                .cloned()
                .expect("至少有一个内置人格");
            external_agent.id = "agent-external-resume".to_string();
            external_agent.name = "外部续接测试".to_string();
            external_agent.system_prompt = String::new();
            external_agent.external = Some(ExternalAgentSpec {
                backend: "claude".to_string(),
                program: Some(script.to_string_lossy().into_owned()),
                cwd: Some(dir.to_string_lossy().into_owned()),
                model: None,
                thinking_level: None,
                models: Vec::new(),
            });
            agents.push(external_agent);
            state_write_agents_cached(&state, &agents).expect("写入外部智能体");

            let mut conversation =
                test_chat_conversation("conversation-external-resume", "active", &now);
            conversation.agent_id = "agent-external-resume".to_string();
            conversation.team.membership = Some(TeamMembership {
                leader_conversation_id: "conversation-external-resume-leader".to_string(),
                number: 1,
                name: "外部队员".to_string(),
                duty: String::new(),
                pending_report: false,
                pending_report_anchor: None,
            });
            state_schedule_conversation_persist(&state, &conversation)
                .expect("persist conversation");

            let send = |trace: &'static str| {
                let state = state.clone();
                let conversation_id = conversation.id.clone();
                async move {
                    let channel = tauri::ipc::Channel::new(|_| Ok(()));
                    send_chat_message_inner(
                        SendChatRequest {
                            trigger_only: false,
                            session: Some(SessionSelector {
                                api_config_id: None,
                                agent_id: "agent-external-resume".to_string(),
                                conversation_id: Some(conversation_id),
                            }),
                            payload: ChatInputPayload {
                                text: Some("hi".to_string()),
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
                            trace_id: Some(trace.to_string()),
                            assistant_message_id: None,
                            oldest_queue_created_at: None,
                            remote_im_activation_sources: Vec::new(),
                            runtime_context: None,
                        },
                        &state,
                        &channel,
                        None,
                    )
                    .await
                }
            };

            let first = send("req-ext-resume-1").await.expect("第一轮应当跑完");
            assert!(
                !first.assistant_text.contains("--resume"),
                "首次执行不该带续接参数，实际正文={}",
                first.assistant_text
            );
            let binding = read_conversation_external_binding(&state, &conversation.id)
                .expect("绑定应当还在");
            assert_eq!(binding.session_id.as_deref(), Some("ses-r"));

            let second = send("req-ext-resume-2").await.expect("第二轮应当跑完");
            assert!(
                second.assistant_text.contains("--resume") && second.assistant_text.contains("ses-r"),
                "第二轮必须带着上一次的 session id 续接，实际正文={}",
                second.assistant_text
            );
        });
    }

    /// 真机验收：驱动本机 agy 跑一轮，这一轮的用量必须落到 assistant 消息的 `provider_meta.u`。
    ///
    /// 需要本机装有 agy 且已登录，默认忽略。改了 ACP 用量链路之后手动跑一次：
    /// `CARGO_TARGET_DIR=src-tauri/target-tests cargo test --manifest-path src-tauri/Cargo.toml external_turn_usage_should_land_on_real_agy -- --ignored --nocapture`
    #[test]
    #[ignore = "需要本机 agy（已登录）与网络，属手动真机验收"]
    fn external_turn_usage_should_land_on_real_agy() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();
            let dir = std::env::temp_dir().join(format!("pai-agy-usage-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("建临时目录");

            let mut agents = state_read_agents_cached(&state).expect("读人格列表");
            let mut external_agent = agents
                .iter()
                .find(|agent| agent.id == DEFAULT_AGENT_ID)
                .or_else(|| agents.first())
                .cloned()
                .expect("至少有一个内置人格");
            external_agent.id = "agent-agy-usage".to_string();
            external_agent.name = "agy 用量验收".to_string();
            external_agent.system_prompt = String::new();
            external_agent.external = Some(ExternalAgentSpec {
                backend: "agy".to_string(),
                program: Some("agy".to_string()),
                cwd: Some(dir.to_string_lossy().into_owned()),
                model: None,
                thinking_level: None,
                models: Vec::new(),
            });
            agents.push(external_agent);
            state_write_agents_cached(&state, &agents).expect("写入外部智能体");

            let mut conversation =
                test_chat_conversation("conversation-agy-usage", "active", &now);
            conversation.agent_id = "agent-agy-usage".to_string();
            conversation.team.membership = Some(TeamMembership {
                leader_conversation_id: "conversation-agy-usage-leader".to_string(),
                number: 1,
                name: "agy 用量验收".to_string(),
                duty: String::new(),
                pending_report: false,
                pending_report_anchor: None,
            });
            state_schedule_conversation_persist(&state, &conversation)
                .expect("persist conversation");

            let send = |text: &'static str, trace: &'static str| {
                let state = state.clone();
                let conversation_id = conversation.id.clone();
                async move {
                    let channel = tauri::ipc::Channel::new(|_| Ok(()));
                    send_chat_message_inner(
                        SendChatRequest {
                            trigger_only: false,
                            session: Some(SessionSelector {
                                api_config_id: None,
                                agent_id: "agent-agy-usage".to_string(),
                                conversation_id: Some(conversation_id),
                            }),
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
                            speaker_agent_id: None,
                            trace_id: Some(trace.to_string()),
                            assistant_message_id: None,
                            oldest_queue_created_at: None,
                            remote_im_activation_sources: Vec::new(),
                            runtime_context: None,
                        },
                        &state,
                        &channel,
                        None,
                    )
                    .await
                }
            };

            // 真机那一轮的 `provider_meta`：分项 `u` 与上下文占用水位都在这一份里。
            let read_latest_meta = |state: &AppState| {
                let messages = conversation_service_v2()
                    .get_conversation_recent_messages(state, &conversation.id, 20)
                    .expect("读会话消息");
                let assistant = messages
                    .iter()
                    .filter(|message| message.role.trim() == "assistant")
                    .next_back()
                    .expect("必须有 assistant 消息");
                assistant
                    .provider_meta
                    .clone()
                    .expect("真机那一轮必须在 assistant 消息上留下 provider_meta")
            };

            let read_latest_usage = |state: &AppState| {
                read_latest_meta(state)
                    .get("u")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| value.as_u64().unwrap_or(u64::MAX))
                            .collect::<Vec<_>>()
                    })
                    .expect("真机那一轮必须在 assistant 消息上留下 provider_meta.u")
            };

            // 环「当场跳」靠的就是这条事件：注册一个 IDE 桥接客户端当探针，收这一轮推出来的
            // `context_usage_update`，用它证明推送真的发出去了、数值就是 `used / size`。
            let (probe_tx, mut probe_rx) = tokio::sync::mpsc::unbounded_channel();
            let probe_id = format!("agy-usage-probe-{}", Uuid::new_v4());
            if let Ok(mut clients) = ide_context_chat_clients().lock() {
                clients.insert(probe_id.clone(), probe_tx);
            }

            let first = send("只回复两个字：收到", "req-agy-usage-1")
                .await
                .expect("真机第一轮应当跑完");
            let first_quadruple = read_latest_usage(&state);
            println!("第一轮正文: {}", first.assistant_text);
            println!("第一轮 provider_meta.u = {first_quadruple:?}");
            assert_eq!(
                first_quadruple.len(),
                4,
                "四元组必须是 [输入, 输出, 缓存读, 缓存写]"
            );
            assert!(first_quadruple[0] > 0, "输入必须大于 0，实际 {first_quadruple:?}");

            // 占用水位：窗口必须是对端自己报的 size，百分比必须等于 used/size 四舍五入。
            let first_meta = read_latest_meta(&state);
            let used = first_meta
                .get("providerPromptTokens")
                .and_then(serde_json::Value::as_u64)
                .expect("必须落 providerPromptTokens");
            let size = first_meta
                .get("contextWindowTokens")
                .and_then(serde_json::Value::as_u64)
                .expect("必须落 contextWindowTokens");
            let percent = first_meta
                .get("contextUsagePercent")
                .and_then(serde_json::Value::as_u64)
                .expect("必须落 contextUsagePercent");
            println!("第一轮占用: used={used} size={size} percent={percent}%");
            assert_eq!(
                first_meta.get("effectivePromptSource").and_then(serde_json::Value::as_str),
                Some("external_usage_update"),
                "来源标必须是 usage_update，实际 meta: {first_meta}"
            );
            assert!(size > 0, "窗口必须大于 0，实际 {size}");
            assert!(used > 0 && used <= size, "占用必须落在 (0, size] 内，实际 used={used} size={size}");
            assert_eq!(
                percent,
                (used as f64 / size as f64 * 100.0).round() as u64,
                "百分比必须等于 used/size，实际 used={used} size={size} percent={percent}"
            );

            // 推送侧：一轮结束必须当场推一条 `context_usage_update`，数值与落盘那份一致。
            // 环的实时跳动没有别的来源，这条事件到了环就会动。
            let mut pushed = Vec::new();
            while let Ok(message) = probe_rx.try_recv() {
                let params = &message["params"];
                if message["method"].as_str() != Some("chat.assistantDelta")
                    || params["event"]["kind"].as_str() != Some("context_usage_update")
                {
                    continue;
                }
                let raw = params["event"]["message"]
                    .as_str()
                    .expect("占用事件必须带 message");
                pushed.push(serde_json::from_str::<serde_json::Value>(raw).expect("message 是 JSON"));
            }
            println!("第一轮推送: {pushed:?}");
            assert_eq!(
                pushed.len(),
                1,
                "一轮结束必须推恰好一条占用事件，实际 {} 条: {pushed:?}",
                pushed.len()
            );
            assert_eq!(pushed[0]["providerPromptTokens"].as_u64(), Some(used));
            assert_eq!(pushed[0]["contextWindowTokens"].as_u64(), Some(size));
            assert_eq!(pushed[0]["contextUsagePercent"].as_u64(), Some(percent));
            assert_eq!(
                pushed[0]["source"].as_str(),
                Some("provider_prompt_tokens"),
                "事件形状必须与内部那条一致，前端才不用改"
            );

            // 第二轮同一会话：命中缓存时缓存读 > 0，验证「缓存读并进输入」在真数据上成立。
            let second = send("再说一遍：只回复两个字：收到", "req-agy-usage-2")
                .await
                .expect("真机第二轮应当跑完");
            let second_quadruple = read_latest_usage(&state);
            println!("第二轮正文: {}", second.assistant_text);
            println!("第二轮 provider_meta.u = {second_quadruple:?}");
            assert_eq!(second_quadruple.len(), 4);

            // 第二轮 used 必须比第一轮大（同一会话带上文了），窗口仍是同一个 —— 证明
            // 取的是最后一帧而不是开头那帧 `used=0`。
            let second_meta = read_latest_meta(&state);
            let second_used = second_meta
                .get("providerPromptTokens")
                .and_then(serde_json::Value::as_u64)
                .expect("第二轮必须落 providerPromptTokens");
            let second_size = second_meta
                .get("contextWindowTokens")
                .and_then(serde_json::Value::as_u64)
                .expect("第二轮必须落 contextWindowTokens");
            println!("第二轮占用: used={second_used} size={second_size}");
            assert_eq!(second_size, size, "同一会话窗口不该变");
            assert!(second_used > 0, "第二轮占用必须大于 0，实际 {second_used}");

            if let Ok(mut clients) = ide_context_chat_clients().lock() {
                clients.remove(&probe_id);
            }
        });
    }

    /// 外部通道中途停止：按本轮 request_id 命中就杀进程树，已产出的正文保留。
    ///
    /// 走正式路径：队员会话 + 人格自带 external 配置，停止信号与生产分派同一套。
    #[test]
    fn external_channel_stops_the_running_cli() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();

            let dir = std::env::temp_dir().join(format!("pai-external-stop-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("建临时目录");
            let script = dir.join("fake-claude.cmd");
            // 正文写完后落一个标记文件，测试等它出现再发停止——不用固定 sleep 赌进程
            // 启动够快。并发跑测试时 `sleep(600ms)` 会被 CPU 抢占拖穿，正文还没吐出来
            // 停止信号就到了，表现为「已产出的正文为空」。
            let ready_marker = dir.join("body-ready.txt");
            let body = format!(
                "@echo off\n\
                 echo {{\"type\":\"assistant\",\"message\":{{\"role\":\"assistant\",\"content\":[\
                 {{\"type\":\"text\",\"text\":\"half\"}}]}}}}\n\
                 echo ready> \"{}\"\n\
                 ping -n 11 127.0.0.1 > nul\n\
                 echo {{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"session_id\":\"ses-s\",\"result\":\"done\"}}\n",
                ready_marker.display()
            );
            std::fs::write(&script, body.replace('\n', "\r\n")).expect("写假程序");

            let mut agents = state_read_agents_cached(&state).expect("读人格列表");
            let mut external_agent = agents
                .iter()
                .find(|agent| agent.id == DEFAULT_AGENT_ID)
                .or_else(|| agents.first())
                .cloned()
                .expect("至少有一个内置人格");
            external_agent.id = "agent-external-stop".to_string();
            external_agent.name = "外部停止测试".to_string();
            external_agent.system_prompt = String::new();
            external_agent.external = Some(ExternalAgentSpec {
                backend: "claude".to_string(),
                program: Some(script.to_string_lossy().into_owned()),
                cwd: Some(dir.to_string_lossy().into_owned()),
                model: None,
                thinking_level: None,
                models: Vec::new(),
            });
            agents.push(external_agent);
            state_write_agents_cached(&state, &agents).expect("写入外部智能体");

            let mut conversation =
                test_chat_conversation("conversation-external-stop", "active", &now);
            conversation.agent_id = "agent-external-stop".to_string();
            conversation.team.membership = Some(TeamMembership {
                leader_conversation_id: "conversation-external-stop-leader".to_string(),
                number: 1,
                name: "外部队员".to_string(),
                duty: String::new(),
                pending_report: false,
                pending_report_anchor: None,
            });
            state_schedule_conversation_persist(&state, &conversation)
                .expect("persist conversation");

            let stop_state = state.clone();
            let stop_marker = ready_marker.clone();
            let stop_task = tokio::spawn(async move {
                // 等假程序真的把正文吐出来，而不是赌一个固定时长。上限 10 秒是兜底：
                // 超时说明脚本压根没跑起来，让后面的断言去报真正的原因。
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while !stop_marker.exists() {
                    if std::time::Instant::now() > deadline {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                // 标记文件出现只说明脚本写过正文，读端把那几行消化成事件还需要一点时间。
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                mark_round_stop_requested(&stop_state, &["req-ext-stop".to_string()])
                    .expect("mark stop");
            });

            let channel = tauri::ipc::Channel::new(|_| Ok(()));
            let started_at = std::time::Instant::now();
            let result = send_chat_message_inner(
                SendChatRequest {
                    trigger_only: false,
                    session: Some(SessionSelector {
                        api_config_id: None,
                        agent_id: "agent-external-stop".to_string(),
                        conversation_id: Some(conversation.id.clone()),
                    }),
                    payload: ChatInputPayload {
                        text: Some("hi".to_string()),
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
                    trace_id: Some("req-ext-stop".to_string()),
                    assistant_message_id: None,
                    oldest_queue_created_at: None,
                    remote_im_activation_sources: Vec::new(),
                    runtime_context: None,
                },
                &state,
                &channel,
                None,
            )
            .await
            .expect("停止不是错误：这一轮要正常收口");

            stop_task.await.expect("停止任务");
            clear_round_stop_requested(&state, &["req-ext-stop".to_string()]);

            assert!(
                started_at.elapsed() < std::time::Duration::from_secs(10),
                "进程树必须被真的杀掉，而不是等它自己跑完，实际耗时={:?}",
                started_at.elapsed()
            );
            assert!(
                result.assistant_text.contains("half"),
                "停止前已产出的正文要保留，实际正文={}",
                result.assistant_text
            );
        });
    }

    /// 端到端时序：主助理确权（T1）→ 中途被打断 → 旧协程继续走进 send_chat_message_inner，
    /// 必须在发请求前看到结束信号，带着空结果走完结路线——不是报错。
    #[test]
    fn interrupted_round_should_not_be_resurrected_by_send_entry() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let now = now_iso();
            let conversation = test_chat_conversation("conversation-send-gate", "active", &now);
            state_schedule_conversation_persist(&state, &conversation)
                .expect("persist conversation");
            conversation_service_v2()
                .bootstrap_streaming_assistant_message(
                    &state,
                    &AssistantMessageBootstrapInput {
                        conversation_id: conversation.id.clone(),
                        assistant_message_id: "assistant-send-gate".to_string(),
                        speaker_agent_id: DEFAULT_AGENT_ID.to_string(),
                        created_at: Some(now.clone()),
                        provider_meta_patch: None,
                        compaction_preserved_messages: None,
                    },
                )
                .expect("bootstrap assistant message");

            let confirmed_started_at_ms = 1_700_000_000_000u64;
            {
                let mut slots =
                    lock_conversation_runtime_slots(&state).expect("lock runtime slots");
                let slot = slots.entry(conversation.id.clone()).or_default();
                slot.state = MainSessionState::AssistantStreaming;
                slot.round_owner = "owner-send-gate".to_string();
                slot.stream_cache.activation_id = "req-send-gate".to_string();
                slot.stream_cache.request_id = "req-send-gate".to_string();
                slot.stream_cache.persisted_assistant_message_id =
                    "assistant-send-gate".to_string();
                slot.stream_cache.started_at_ms = confirmed_started_at_ms;
            }
            let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation.id.as_str()));
            state
                .inflight_chat_abort_handles
                .lock()
                .expect("lock inflight chat abort handles")
                .insert(
                    chat_key,
                    InflightChatAbortEntry::Running {
                        request_id: "req-send-gate".to_string(),
                        assistant_message_id: "assistant-send-gate".to_string(),
                        retired_request_ids: Vec::new(),
                        tool_cancel: tokio_util::sync::CancellationToken::new(),
                        tool_killer: pai_exec::ProcessTreeKiller::new(),
                    },
                );

            // 打断：只写水位、翻信号。收尾留给这一轮的 worker。
            let stop_input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation.id.clone()),
                },
                request_id: Some("req-send-gate".to_string()),
                activation_id: Some("req-send-gate".to_string()),
                assistant_message_id: Some("assistant-send-gate".to_string()),
            };
            let stop_result = stop_chat_message_inner(stop_input, &state)
                .await
                .expect("停止不应失败");
            assert!(stop_result.aborted, "应当停住这一轮");
            assert!(!stop_result.persisted, "停止方不许代 worker 落盘");

            // 旧协程继续走到发送入口（带着本轮确权时的令牌）。
            let channel = tauri::ipc::Channel::new(|_| Ok(()));
            let request = SendChatRequest {
                trigger_only: false,
                session: Some(SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation.id.clone()),
                }),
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
                speaker_agent_id: None,
                trace_id: Some("req-send-gate".to_string()),
                assistant_message_id: Some("assistant-send-gate".to_string()),
                oldest_queue_created_at: None,
                remote_im_activation_sources: Vec::new(),
                runtime_context: Some(RuntimeContext {
                    request_id: Some("req-send-gate".to_string()),
                    round_owner: Some("owner-send-gate".to_string()),
                    ..RuntimeContext::default()
                }),
            };
            let send_result = send_chat_message_inner(request, &state, &channel, None)
                .await
                .expect("打断不是错误：本轮必须正常收口，不许抛错");
            assert!(
                send_result.assistant_text.is_empty(),
                "已收到结束信号的轮次不许再发请求、不许产出正文"
            );

            let slots = lock_conversation_runtime_slots(&state).expect("lock runtime slots");
            let slot = slots.get(&conversation.id).expect("slot");
            assert_eq!(
                slot.stream_cache.started_at_ms, confirmed_started_at_ms,
                "停止方不碰流式缓存，发送入口也不许改写它"
            );
        });
    }

    /// 停止带上不匹配的身份，仍然是一次成立的停止：打断不认身份。
    ///
    /// 断言的重点从「算不算停住了」变成「停完之后谁做收尾」：别人的轮次登记不许被摘、
    /// 所有权不许被收走、不许留落盘凭据——收尾只能由那一轮的 worker 自己做。
    #[test]
    fn stop_with_mismatched_identity_still_reports_stopped_without_taking_over_round() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let conversation_id = "conversation-stop-mismatch";
            let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));
            state
                .inflight_chat_abort_handles
                .lock()
                .expect("lock inflight chat abort handles")
                .insert(
                    chat_key.clone(),
                    InflightChatAbortEntry::Running {
                        request_id: "req-actually-running".to_string(),
                        assistant_message_id: "assistant-actually-running".to_string(),
                        retired_request_ids: Vec::new(),
                        tool_cancel: tokio_util::sync::CancellationToken::new(),
                        tool_killer: pai_exec::ProcessTreeKiller::new(),
                    },
                );
            {
                let mut slots =
                    lock_conversation_runtime_slots(&state).expect("lock runtime slots");
                let slot = slots.entry(conversation_id.to_string()).or_default();
                slot.state = MainSessionState::AssistantStreaming;
                slot.round_owner = "owner-actually-running".to_string();
                slot.stream_cache.activation_id = "req-actually-running".to_string();
                slot.stream_cache.request_id = "req-actually-running".to_string();
                slot.stream_cache.persisted_assistant_message_id =
                    "assistant-actually-running".to_string();
                slot.stream_cache.started_at_ms = 1_000;
            }

            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation_id.to_string()),
                },
                // 身份对不上任何在跑的调度：但停止针对的是「这个会话这一轮」。
                request_id: Some("req-stale".to_string()),
                activation_id: Some("req-stale".to_string()),
                assistant_message_id: Some("assistant-stale".to_string()),
            };
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("停止不应失败");

            assert!(result.aborted, "指定了会话就是一次成立的停止");
            assert!(!result.persisted, "停止方不许代 worker 落盘");
            assert!(
                test_round_requested(&state, conversation_id),
                "必须把这一轮的调度号记进待停列表，由这一轮的 worker 自己停"
            );
            assert!(
                inflight_has_running(&state, &chat_key),
                "别人那一轮的登记不许被摘掉"
            );
            let slots = lock_conversation_runtime_slots(&state).expect("lock runtime slots");
            let slot = slots.get(conversation_id).expect("slot");
            assert_eq!(
                slot.round_owner, "owner-actually-running",
                "别人那一轮的所有权不许被收走"
            );
        });
    }

    /// 测试用：这一轮是否已被要求停止。
    fn test_round_requested(state: &AppState, conversation_id: &str) -> bool {
        round_stop_requested(
            state,
            &inflight_round_request_ids_by_conversation(state, conversation_id),
        )
    }

    fn inflight_has_running(state: &AppState, chat_key: &str) -> bool {
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        matches!(
            inflight.get(chat_key),
            Some(InflightChatAbortEntry::Running { .. })
        )
    }

    #[test]
    fn register_inflight_chat_abort_handle_consumes_matching_cancel_request() {
        // 提交窗口：消息已发出、登记还没写上，用户此刻按下停止。
        // 停止只能落在「这一次提交」的请求号上，由这次提交登记时消费一次。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-1")
                .expect("request stop"),
            "提交期停止要给这次提交留下取消标记"
        );
        let stopped_before_start = register_inflight_chat_abort_handle(
            &state,
            chat_key,
            "req-1",
            "assistant-1",
        )
        .expect("register inflight chat abort handle");
        assert!(
            stopped_before_start,
            "同请求号的提交必须被自己那次停止中止"
        );
        assert!(!inflight_has_running(&state, chat_key), "被中止的提交不应留下槽位");
    }

    #[test]
    fn register_inflight_chat_abort_handle_ignores_cancel_request_of_other_request() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";

        request_stop_inflight_chat(&state, chat_key, "req-1")
            .expect("request stop");
        let stopped_before_start = register_inflight_chat_abort_handle(
            &state,
            chat_key,
            "req-2",
            "assistant-2",
        )
        .expect("register inflight chat abort handle");
        assert!(
            !stopped_before_start,
            "别人的提交不能被这次提交的停止牵连"
        );
        assert!(
            inflight_has_running(&state, chat_key),
            "req-2 应当正常登记为运行中"
        );
    }

    #[test]
    fn register_inflight_chat_abort_handle_takes_over_previous_record() {
        // 同一键上还挂着上一轮的记录：后登记的直接把记录换成本轮的，不中止任何协程。
        // 上一轮该自己走完结路线——它读到的是自己那一份信号，不是这一轮的登记动作。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register first");

        let stopped_before_start =
            register_inflight_chat_abort_handle(&state, chat_key, "req-2", "assistant-2")
                .expect("register second");
        assert!(!stopped_before_start, "没有取消标记时新一轮照常开跑");
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(
            matches!(
                inflight.get(chat_key),
                Some(InflightChatAbortEntry::Running { request_id, .. }) if request_id == "req-2"
            ),
            "表里只留新一轮自己"
        );
    }

    #[test]
    fn register_same_request_id_again_should_refresh_without_dropping_retired_ids() {
        // 同一轮会被登记两次：批次入口先按本轮定死的号登，发送入口再登一次补消息 id。
        // 号相同就是同一次调度的刷新，不是被新一轮接管——已退役的旧号必须留着，
        // 否则压缩重启前那个号丢了，那一轮就再也停不住。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-old", "assistant-old")
            .expect("register first");
        refresh_inflight_chat_dispatch_identity(
            &state,
            chat_key,
            "req-old",
            "req-new",
            "assistant-old",
        )
        .expect("refresh round id");

        let stopped_before_start =
            register_inflight_chat_abort_handle(&state, chat_key, "req-new", "assistant-new")
                .expect("register same round again");
        assert!(!stopped_before_start, "重复登记不是取消标记");
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(
            matches!(
                inflight.get(chat_key),
                Some(InflightChatAbortEntry::Running {
                    request_id,
                    assistant_message_id,
                    retired_request_ids,
                    ..
                }) if request_id == "req-new"
                    && assistant_message_id == "assistant-new"
                    && retired_request_ids == &vec!["req-old".to_string()]
            ),
            "同号重复登记只补消息 id，保留已退役的旧号"
        );
    }

    #[test]
    fn clear_conversation_cancel_requests_removes_stale_requests_only() {
        let state = test_chat_runtime_state();
        let target_key = "agent-1::conversation-1";
        let other_key = "agent-1::conversation-2";
        let running_key = "agent-1::conversation-1::delegate";
        request_stop_inflight_chat(&state, target_key, "req-1")
            .expect("request stop target");
        request_stop_inflight_chat(&state, other_key, "req-2")
            .expect("request stop other");
        register_inflight_chat_abort_handle(&state, running_key, "req-3", "assistant-3")
            .expect("register running");

        let cleared = clear_conversation_cancel_requests(&state, "conversation-1")
            .expect("clear cancel requests");
        assert_eq!(cleared, 1, "只应清掉目标会话上残留的提交期取消标记");

        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(inflight.get(target_key).is_none());
        assert!(matches!(
            inflight.get(other_key),
            Some(InflightChatAbortEntry::CancelRequested { .. })
        ));
        assert!(
            matches!(
                inflight.get(running_key),
                Some(InflightChatAbortEntry::Running { .. })
            ),
            "清理取消标记不应动运行中的轮次"
        );
    }

    #[test]
    fn request_stop_inflight_chat_reports_hit_without_aborting_worker() {
        // 停止一个正在跑的轮次：如实报告命中，但**不中止**任何协程，也不摘表项。
        // 收尾（落盘、广播、置空闲、释放占位）全是 worker 自己的活。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-1")
                .expect("request stop")
        );
        assert!(inflight_has_running(&state, chat_key), "表项必须留着给 worker 自己摘");
    }

    #[test]
    fn request_stop_inflight_chat_hits_after_compaction_restart() {
        // 压缩重启会换用新的请求号与助理消息 id，但继续跑在同一次 run 里、同一条登记。
        // 停止不看身份，命中即报告；这一轮照样由 worker 自己收尾。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");

        refresh_inflight_chat_dispatch_identity(&state, chat_key, "req-1", "req-2", "assistant-2")
            .expect("refresh identity");

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-2")
                .expect("stop with new identity"),
            "压缩重启后的新号同样命中同一轮"
        );
        assert!(inflight_has_running(&state, chat_key));
    }

    #[test]
    fn request_stop_inflight_chat_still_hits_with_retired_identity() {
        // 压缩边界的完成事件只走单发通道，Web / VS Code 收不到，那一端会丢弃新的轮次开始
        // 事件、一直持有压缩前的旧身份。旧号也必须能停住同一轮，否则 Web 端会从
        // 「能停」退化成「不能停」。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");
        refresh_inflight_chat_dispatch_identity(&state, chat_key, "req-1", "req-2", "assistant-2")
            .expect("refresh identity");

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-1")
                .expect("stop with retired identity"),
            "压缩前的旧号仍代表同一轮，必须能停住"
        );
    }

    #[test]
    fn refresh_inflight_chat_dispatch_identity_skips_entry_taken_over() {
        // 同一 key 上可能已被更晚一次调度接手：它不是我们的条目，不得改写其身份，
        // 否则那个调度按自己的号就停不掉了。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-2", "assistant-2")
            .expect("register");

        // 本轮以为表内还是 req-1，实际已是 req-2：应跳过改写。
        refresh_inflight_chat_dispatch_identity(&state, chat_key, "req-1", "req-3", "assistant-3")
            .expect("refresh identity");

        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(matches!(
            inflight.get(chat_key),
            Some(InflightChatAbortEntry::Running { request_id, retired_request_ids, .. })
                if request_id == "req-2" && retired_request_ids.is_empty()
        ));
    }

    #[test]
    fn inflight_entry_is_ours_accepts_retired_identity() {
        // 收尾清理按本轮用过的任一身份认领自己；只比最初那个 trace_id 会留下残留表项，
        // 而残留的 Running 会让下一轮提交期的停止撞上它并对不上。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");
        refresh_inflight_chat_dispatch_identity(&state, chat_key, "req-1", "req-2", "assistant-2")
            .expect("refresh identity");

        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(
            inflight_entry_is_ours(inflight.get(chat_key), "req-1"),
            "压缩重启前的旧号必须仍能把这一轮认成自己的"
        );
        assert!(
            inflight_entry_is_ours(inflight.get(chat_key), "req-2"),
            "新号同样认得出来"
        );
        assert!(
            !inflight_entry_is_ours(inflight.get(chat_key), "req-other"),
            "别的轮次不得被认成自己"
        );
    }

    #[test]
    fn refresh_inflight_chat_dispatch_identity_leaves_cancel_request_untouched() {
        // 刷新只针对已登记的运行轮次；挂着的「提交期取消」标记不属于任何一轮，不能被它改掉。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        request_stop_inflight_chat(&state, chat_key, "req-pending").expect("record cancel request");

        refresh_inflight_chat_dispatch_identity(&state, chat_key, "req-new", "req-newer", "assistant-newer")
            .expect("refresh identity");

        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(matches!(
            inflight.get(chat_key),
            Some(InflightChatAbortEntry::CancelRequested { request_id }) if request_id == "req-pending"
        ));
    }

    #[test]
    fn request_stop_inflight_chat_does_not_compare_identity() {
        // 停止不按身份比对：键上正跑着轮次就如实报告「停到了」，但绝不从外面把它中止，
        // 也绝不把表项摘掉——worker 必须活着走完自己的收尾。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-other").expect("request stop"),
            "键上有在跑的轮次，停止就必须如实报告命中"
        );
        assert!(inflight_has_running(&state, chat_key), "表项必须留着给 worker 自己摘");
    }

    #[test]
    fn request_stop_inflight_chat_records_cancel_for_pending_commit() {
        // 提交窗口：登记还没写上，停止按请求号记下取消；这一条只能被消费一次。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";

        assert!(
            request_stop_inflight_chat(&state, chat_key, "req-1")
                .expect("request stop"),
            "带请求号的停止要给这次提交留下取消标记"
        );
        let stopped_before_start = register_inflight_chat_abort_handle(
            &state,
            chat_key,
            "req-1",
            "assistant-1",
        )
        .expect("register");
        assert!(stopped_before_start, "同请求号的提交必须被中止");
        assert!(
            !inflight_has_running(&state, chat_key),
            "取消标记只能被消费一次，且消费后不留槽位"
        );
    }

    #[test]
    fn request_stop_inflight_chat_after_round_finished_does_not_affect_next_round() {
        // 现场：点停止时上一轮刚好收尾，记录已经撤掉；用户紧接着发新消息，
        // 新一轮必须照常登记、照常进入激活，不能被上一轮的停止残留吞掉。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";

        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register previous round");
        // 上一轮收尾：记录被摘掉，之后停止才姗姗来迟。
        state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles")
            .remove(chat_key);
        // 表里已经没有可中止的对象，此刻它与「提交窗口里轮次尚未登记」在形态上完全一致，
        // 后端无法也不该去猜。停止最多在 req-1 这个请求号上留一枚只能被同一个请求号
        // 消费一次的取消标记——它指不到任何别的调度，也不会中止任何轮次。
        request_stop_inflight_chat(&state, chat_key, "req-1")
            .expect("late stop");

        // 新一轮：请求号不同，必须照常登记、照常进入激活。
        let stopped_before_start =
            register_inflight_chat_abort_handle(&state, chat_key, "req-2", "assistant-2")
                .expect("register next round");
        assert!(!stopped_before_start, "新一轮不得被上一轮的停止中止");
        assert!(inflight_has_running(&state, chat_key), "新一轮必须正常登记");
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(
            matches!(
                inflight.get(chat_key),
                Some(InflightChatAbortEntry::Running { request_id, .. }) if request_id == "req-2"
            ),
            "表里该键只能是新一轮自己，req-1 的标记不得残留"
        );
    }

    #[test]
    fn request_stop_inflight_chat_without_any_identity_touches_nothing() {
        // 身份全空：前端都不知道在停谁，后端不许按会话猜，一个字节都不许写。
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";

        assert!(
            !request_stop_inflight_chat(&state, chat_key, "")
                .expect("request stop"),
            "没有身份的停止必须落空"
        );
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(inflight.get(chat_key).is_none());
    }

    #[test]
    fn clear_inflight_chat_cancel_request_keeps_running_round() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
            .expect("register");

        clear_inflight_chat_cancel_request(&state, chat_key).expect("clear cancel request");
        assert!(inflight_has_running(&state, chat_key), "清理取消标记不应影响运行中的轮次");
    }

    /// 只有提交期取消标记、没有在跑轮次时，停止不许凭空认领一轮。
    #[test]
    fn stop_with_only_cancel_request_keeps_it_for_that_commit() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-1";
        request_stop_inflight_chat(&state, chat_key, "req-1")
            .expect("request stop");

        assert!(
            !request_stop_inflight_chat(&state, chat_key, "req-other")
                .expect("request stop other"),
            "号对不上的停止不许认领这一枚标记"
        );
        let inflight = state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles");
        assert!(
            matches!(
                inflight.get(chat_key),
                Some(InflightChatAbortEntry::CancelRequested { .. })
            ),
            "针对尚未登记的那次提交的取消标记必须保留"
        );
    }

    #[test]
    fn sending_after_previous_round_stopped_must_activate_new_round() {
        // 红豆报的原始时序：正在回复时点停止，紧接着发一条新消息。
        // 断言的不是「某个函数被调用」，而是新消息真的走进了激活：本批跑完之后，
        // 会话里出现了助理轮次（激活会先 bootstrap 助理消息），且结果不是「用户中止」。
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-stop-then-send";
        let now = now_iso();
        let conversation = test_chat_conversation(conversation_id, "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));

        // 上一轮：登记过、已经收尾，停止姗姗来迟（就发生在同一秒内）。
        register_inflight_chat_abort_handle(&state, &chat_key, "req-1", "assistant-1")
            .expect("register previous round");
        state
            .inflight_chat_abort_handles
            .lock()
            .expect("lock inflight chat abort handles")
            .remove(&chat_key);
        let _ = request_stop_inflight_chat(&state, &chat_key, "req-1")
            .expect("late stop");

        // 紧接着发出的新消息：它有自己的请求号，必须真的被激活。
        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-2".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));
        if let Err(err) = &outcome {
            assert_ne!(
                err, CHAT_ABORTED_BY_USER_ERROR,
                "已经发出的用户消息不得被上一轮的停止吞掉"
            );
        }

        let updated =
            state_read_conversation_cached(&state, conversation_id).expect("read conversation");
        assert!(
            updated
                .messages
                .iter()
                .any(|message| message.role.trim() == "assistant"),
            "新消息必须真的激活出助理轮次；库里只有用户消息说明整轮没被激活"
        );
    }

    // ==================== 打断：各阶段的毫秒级验收 ====================

    /// 阶段一（worker 还没起来）：打断不会作废队列里已经排着的消息。
    ///
    /// 出队发生在打断之后，说明用户仍然要这条消息跑；出队处只认队列，不按发送时间判死。
    #[test]
    fn stop_before_worker_starts_should_still_claim_queued_events() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-stop-before-spawn";
        let mut event = test_pending_event(conversation_id);
        // 事件的产生时间早于打断时刻：按旧规则会被丢掉。
        event.created_at_ms = 1_000;
        let event_id = event.id.clone();
        {
            let mut slots = lock_conversation_runtime_slots(&state).expect("lock runtime slots");
            let slot = slots.entry(conversation_id.to_string()).or_default();
            slot.pending_queue.push_back(event);
        }

        // 首次打开聊天元数据库要建表建 WAL，那是冷启动成本，不属于出队成本。
        let _ = message_store::active_dispatch_upsert(&state.data_path, "__warmup__", "[]");

        let started = std::time::Instant::now();
        let batches = claim_queued_conversation_batches(&state).expect("claim batches");
        let elapsed = started.elapsed();

        assert_eq!(batches.len(), 1, "排队的事件必须照常出队");
        assert!(
            batches[0].1.iter().any(|claimed| claimed.id == event_id),
            "出队的就是刚才排进去的那条消息"
        );
        assert!(
            elapsed < std::time::Duration::from_millis(50),
            "出队只读内存，必须远快于 50ms，实测 {elapsed:?}"
        );
        assert!(
            lock_conversation_runtime_slots(&state)
                .expect("lock runtime slots")
                .get(conversation_id)
                .map(|slot| slot.pending_queue.is_empty())
                .unwrap_or(true),
            "认领过的事件不许留在队列里反复重试"
        );
    }

    /// 阶段二（worker 第一步：写历史）：信号已到 → 跳过召回、照常写盘、不激活任何轮次。
    #[test]
    fn stop_during_write_history_skips_recall_and_activates_nothing() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-stop-write-history";
        let now = now_iso();
        let conversation = test_chat_conversation(conversation_id, "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");

        // 停止先到：这一轮登记时用的就是同一个号，worker 起来读到的是同一张待停列表。
        let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));
        register_inflight_chat_abort_handle(&state, &chat_key, "req-write-history", "")
            .expect("登记本轮");
        assert!(
            request_stop_inflight_chat_round(&state, &chat_key, conversation_id)
                .expect("点名本轮"),
            "该键上有在跑的轮次，点名必须命中"
        );
        assert!(
            test_round_requested(&state, conversation_id),
            "记下号之后这一轮必须认得出自己"
        );

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-write-history".to_string());
        event.runtime_context = Some(runtime_context);

        let started = std::time::Instant::now();
        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));
        let elapsed = started.elapsed();

        if let Err(err) = &outcome {
            assert_ne!(
                err, CHAT_ABORTED_BY_USER_ERROR,
                "打断不是错误：写历史阶段不允许返回用户中止错误"
            );
        }
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "写历史阶段不许挂住（这一段含 SQLite 写，不钉毫秒，钉的是不等到 provider 超时），实测 {elapsed:?}"
        );

        // 用户发的字必须留在历史里：丢的只是这一轮的回复。
        let updated =
            state_read_conversation_cached(&state, conversation_id).expect("read conversation");
        assert!(
            updated
                .messages
                .iter()
                .any(|message| message.role.trim() == "user"),
            "被打断也要把用户消息写进去，实测 {:?}",
            updated.messages.len()
        );
        assert!(
            !updated
                .messages
                .iter()
                .any(|message| message.role.trim() == "assistant"),
            "不许建轮次：信号已到时一个助理消息都不该出现"
        );
        assert_eq!(
            get_conversation_runtime_state(&state, conversation_id).expect("read state"),
            MainSessionState::Idle,
            "收尾之后会话必须回到空闲"
        );
        assert!(
            lock_conversation_processing_claims(&state)
                .expect("lock claims")
                .is_empty(),
            "收尾必须释放会话名额"
        );
    }

    /// 事故钉子：一轮被点名收尾之后，下一条消息必须照常激活。
    ///
    /// 线上事故是「一次停止永久停止」——旧实现把会话级的「已停止」布尔置 true 之后没有人复位，
    /// 于是之后每条消息都被拦在激活之前。这里跑完整两轮：第一轮被点名收尾，
    /// 第二轮必须真的激活出助理轮次。只要会话上还留着「已停止」这种东西，这条就会变红。
    #[test]
    fn stopped_round_must_not_block_the_next_message() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-stop-then-next";
        let now = now_iso();
        let conversation = test_chat_conversation(conversation_id, "active", &now);
        write_conversation_shard(&state.data_path, &conversation).expect("write conversation");
        let chat_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));

        // 第一轮：登记、被点名、跑完不激活。
        register_inflight_chat_abort_handle(&state, &chat_key, "req-stop-first", "")
            .expect("登记第一轮");
        assert!(
            request_stop_inflight_chat_round(&state, &chat_key, conversation_id)
                .expect("点名第一轮"),
            "点名必须命中在跑的轮次"
        );
        let mut stopped_event = test_pending_event(conversation_id);
        let mut first_context = runtime_context_new("user_message", "user_send");
        first_context.request_id = Some("req-stop-first".to_string());
        stopped_event.runtime_context = Some(first_context);
        let first_outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![stopped_event],
        ));
        if let Err(err) = &first_outcome {
            assert_ne!(err, CHAT_ABORTED_BY_USER_ERROR, "打断不是错误");
        }
        let after_first =
            state_read_conversation_cached(&state, conversation_id).expect("read conversation");
        assert!(
            !after_first
                .messages
                .iter()
                .any(|message| message.role.trim() == "assistant"),
            "被点名的那一轮不许激活"
        );

        // 第二轮：新号、新事件，必须照常激活。
        let mut next_event = test_pending_event(conversation_id);
        let mut next_context = runtime_context_new("user_message", "user_send");
        next_context.request_id = Some("req-after-stop".to_string());
        next_event.runtime_context = Some(next_context);
        let next_outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![next_event],
        ));
        if let Err(err) = &next_outcome {
            assert_ne!(
                err, CHAT_ABORTED_BY_USER_ERROR,
                "上一轮的停止不许波及这一轮"
            );
        }
        let after_next =
            state_read_conversation_cached(&state, conversation_id).expect("read conversation");
        assert!(
            after_next
                .messages
                .iter()
                .any(|message| message.role.trim() == "assistant"),
            "被停止之后的下一条消息必须真的激活出助理轮次"
        );
    }

    /// 阶段四（请求建连）：provider 不接、不回时，结束信号必须当场放弃等待。
    ///
    /// 这是最常被卡住的一处：裸 await 会一直挂到 provider 自己的超时，
    /// 用户按了停止毫无反应。这里用「挂 30 秒的 future」代替真实建连。
    #[test]
    fn stop_during_connect_returns_within_100ms() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-stop-connect";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            let round_ids = inflight_round_request_ids(&state, chat_key);
            let stopper = {
                let stopper_state = state.clone();
                let stopper_ids = round_ids.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    mark_round_stop_requested(&stopper_state, &stopper_ids).expect("mark stop");
                })
            };

            let started = std::time::Instant::now();
            let outcome = race_with_chat_stop(&state, &round_ids, async {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                "connected"
            })
            .await;
            let elapsed = started.elapsed();
            stopper.await.expect("stopper");

            assert!(
                outcome.is_none(),
                "信号先到时必须放弃等待，不许等建连自己回来"
            );
            assert!(
                elapsed < std::time::Duration::from_millis(100),
                "建连阶段必须能被打断，实测 {elapsed:?}"
            );
        });
    }

    /// 建连先成功时照常拿到结果：赛跑不许把正常路径也判成「已结束」。
    #[test]
    fn race_with_chat_stop_keeps_work_that_finishes_first() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-race-normal";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            let round_ids = inflight_round_request_ids(&state, chat_key);
            let outcome = race_with_chat_stop(&state, &round_ids, async {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                "connected"
            })
            .await;
            assert_eq!(outcome, Some("connected"), "没有信号时工作结果必须原样返回");
        });
    }

    /// 停止信号必须点亮工具调用的取消令牌，而且**要在工作 Future 被丢弃之前**点亮。
    ///
    /// 这条用例锁的正是这个顺序：工作体只在令牌被点亮后才收口，并留下「我看到了取消」
    /// 的标记。若实现退回「先丢 Future 再 cancel()」，标记永远不会被写下——执行层那条
    /// 取消分支在生产上也就一次都跑不到。
    #[test]
    fn stop_signal_cancels_running_tool_call_token() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-tool-cancel";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            let round_ids = inflight_round_request_ids(&state, chat_key);
            let (_, round_target) =
                inflight_round_stop_target_by_conversation(&state, "conversation-tool-cancel");
            let round_token = round_target
                .expect("运行中的轮次必须带取消令牌")
                .tool_cancel;
            // 工具令牌从本轮令牌派生：停止点亮父令牌，子令牌一起进入取消态。
            let cancellation = round_token.child_token();
            let work_token = cancellation.clone();
            let observed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let observed_in_work = observed.clone();
            let stopper = {
                let stopper_state = state.clone();
                let stopper_key = chat_key.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    // 走生产入口：点亮本轮令牌，再记待停号。
                    request_stop_inflight_chat_round(
                        &stopper_state,
                        &stopper_key,
                        "conversation-tool-cancel",
                    )
                    .expect("stop");
                })
            };

            let started = std::time::Instant::now();
            let outcome = race_tool_call_with_stop(&state, &round_ids, &cancellation, async move {
                // 模拟执行层：只在令牌被点亮时才收口，并留下「看到了取消」的痕迹。
                work_token.cancelled().await;
                observed_in_work.store(true, std::sync::atomic::Ordering::SeqCst);
            })
            .await;
            let elapsed = started.elapsed();
            stopper.await.expect("stopper");

            assert!(outcome.is_none(), "信号先到时必须放弃这次调用");
            assert!(
                cancellation.is_cancelled(),
                "停止信号必须点亮执行层的取消令牌"
            );
            assert!(
                observed.load(std::sync::atomic::Ordering::SeqCst),
                "工作 Future 必须在被丢弃之前看到取消，否则执行层的取消分支在生产上跑不到"
            );
            assert!(
                // 判据是「没等工具自己返回」：工作体本身是等令牌的，永远等不到就挂到超时。
                // 上限按调度抖动给足，不贴 20ms 定时器。
                elapsed < std::time::Duration::from_millis(500),
                "点亮令牌不许等到工具自己返回，实测 {elapsed:?}"
            );
        });
    }

    /// 重复点停止也必须把等待方叫醒。
    ///
    /// 第二次点击的号已经在待停列表里（`marked = 0`）。这一拍若被跳过，它就成了纯粹的
    /// 空操作：等待方可能错过第一拍、也可能在第一拍之后才开始等，从此再没有任何东西叫醒
    /// 它，只能等工具自己跑完（或撞上 300 秒上限）。唤醒只承载「回去重查判据」，判据在
    /// 列表里，多拍没有副作用。
    #[test]
    fn repeating_stop_must_wake_waiter_even_without_new_request_id() {
        let state = test_chat_runtime_state();
        test_runtime().block_on(async {
            let ids = vec!["req-repeat-stop".to_string()];
            // 第一次停止：此刻没有任何人在等，这一拍只能拍空。
            mark_round_stop_requested(&state, &ids).expect("first mark");
            let mut notified = Box::pin(state.chat_stop_notify.notified());
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(20), notified.as_mut())
                    .await
                    .is_err(),
                "没有人再点停止时，等待方不该被唤醒"
            );

            // 第二次停止：号已在列表里，`marked = 0`，同样必须拍。
            let marked = mark_round_stop_requested(&state, &ids).expect("second mark");
            assert_eq!(marked, 0, "第二次停止没有新号，这是本用例的前提");
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(200), notified.as_mut())
                    .await
                    .is_ok(),
                "重复点停止必须唤醒等待方，否则第二次点击是空操作"
            );

            clear_round_stop_requested(&state, &ids);
        });
    }

    /// 停止信号早于赛跑开始（等待方还没注册）时，赛跑一进场就必须命中判据并立刻收口。
    ///
    /// 这是「先登记唤醒、再查判据」这一顺序的正面护栏：判据已经躺在列表里，赛跑不许
    /// 先去挑通知、把这一拍关在门外。
    #[test]
    fn stop_recorded_before_race_starts_must_be_honoured_immediately() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-stop-before-race";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            let round_ids = inflight_round_request_ids(&state, chat_key);
            // 停止先到，赛跑后到（这一次拍发生时还没有任何等待方）。
            mark_round_stop_requested(&state, &round_ids).expect("mark stop");

            let cancellation = tokio_util::sync::CancellationToken::new();
            let started = std::time::Instant::now();
            let outcome = race_tool_call_with_stop(&state, &round_ids, &cancellation, async {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            })
            .await;
            let elapsed = started.elapsed();

            assert!(outcome.is_none(), "判据已命中时必须当场收口");
            assert!(cancellation.is_cancelled(), "收口必须先点亮取消令牌");
            assert!(
                elapsed < std::time::Duration::from_millis(500),
                "命中判据不许再去等通知，实测 {elapsed:?}"
            );
            clear_round_stop_requested(&state, &round_ids);
        });
    }

    /// 停止是**状态**：父令牌先被点亮、工具调用后派生令牌，也必须立刻收口。
    ///
    /// 这条锁的是「不靠通知」这件事：没有任何人拍通知，此刻也没有任何等待者注册，
    /// 令牌却在创建之前就已经是取消态——晚派生的子令牌直接继承它。
    #[test]
    fn cancelled_round_token_must_stop_tool_call_registered_later() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-token-state";
        let conversation_id = "conversation-token-state";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            let (round_ids, round_target) =
                inflight_round_stop_target_by_conversation(&state, conversation_id);
            let round_token = round_target
                .expect("运行中的轮次必须带取消令牌")
                .tool_cancel;
            assert!(!round_ids.is_empty(), "运行中的轮次必须带号");

            // 停止先到：此刻还没有任何工具令牌，也没有任何等待者。
            round_token.cancel();

            // 工具调用后到，令牌由父令牌派生。
            let cancellation = round_token.child_token();
            assert!(cancellation.is_cancelled(), "晚派生的子令牌必须继承取消态");
            let work_token = cancellation.clone();
            let observed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let observed_in_work = observed.clone();

            let started = std::time::Instant::now();
            let outcome = race_tool_call_with_stop(&state, &round_ids, &cancellation, async move {
                work_token.cancelled().await;
                observed_in_work.store(true, std::sync::atomic::Ordering::SeqCst);
            })
            .await;
            let elapsed = started.elapsed();

            assert!(outcome.is_none(), "令牌已是取消态，赛跑必须当场收口");
            assert!(
                observed.load(std::sync::atomic::Ordering::SeqCst),
                "工作 Future 必须在被丢弃之前看到取消"
            );
            assert!(
                elapsed < std::time::Duration::from_millis(500),
                "晚注册也必须立刻收口，实测 {elapsed:?}"
            );
        });
    }

    /// 重复点停止幂等：第二次点亮同一个父令牌不会出错，工具调用照样收口。
    #[test]
    fn repeated_stop_cancellation_is_idempotent() {
        let state = test_chat_runtime_state();
        let chat_key = "agent-1::conversation-repeat-cancel";
        test_runtime().block_on(async {
            register_inflight_chat_abort_handle(&state, chat_key, "req-1", "assistant-1")
                .expect("register");
            request_stop_inflight_chat_round(&state, chat_key, "conversation-repeat-cancel")
                .expect("first stop");
            request_stop_inflight_chat_round(&state, chat_key, "conversation-repeat-cancel")
                .expect("second stop");

            let (round_ids, round_target) =
                inflight_round_stop_target_by_conversation(&state, "conversation-repeat-cancel");
            let round_token = round_target
                .expect("轮次仍在登记里，必须能取到令牌")
                .tool_cancel;
            assert!(round_token.is_cancelled(), "两次停止后令牌必须是取消态");

            let started = std::time::Instant::now();
            let outcome = race_tool_call_with_stop::<()>(
                &state,
                &round_ids,
                &round_token,
                async {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                },
            )
            .await;
            assert!(outcome.is_none(), "重复停止后仍必须当场收口");
            assert!(
                started.elapsed() < std::time::Duration::from_millis(500),
                "两次停止不许让收口变慢"
            );
        });
    }

    /// 阶段八（空闲时被停止）：没有任何活可停，也不许写库、不许拖时间。
    #[test]
    fn stop_after_idle_is_noop() {
        let runtime = test_runtime();
        runtime.block_on(async {
            let state = test_chat_runtime_state();
            let conversation_id = "conversation-stop-idle";
            let input = StopChatRequest {
                session: SessionSelector {
                    api_config_id: None,
                    agent_id: DEFAULT_AGENT_ID.to_string(),
                    conversation_id: Some(conversation_id.to_string()),
                },
                request_id: None,
                activation_id: None,
                assistant_message_id: None,
            };
            let started = std::time::Instant::now();
            let result = stop_chat_message_inner(input, &state)
                .await
                .expect("空闲时停止不应失败");
            let elapsed = started.elapsed();

            assert!(!result.persisted, "空闲时停止不许写库");
            assert!(
                result.assistant_message.is_none(),
                "空闲时停止不许造出任何消息"
            );
            assert!(
                elapsed < std::time::Duration::from_secs(3),
                "空闲时停止只有内存动作加一次目标压制落账，不许挂住，实测 {elapsed:?}"
            );
        });
    }


    /// 各域独立单调递增，号只增不减：删除/跳过都不会把号重新发出去。
    #[test]
    fn short_id_sequences_should_increment_per_domain_and_never_recycle() {
        let state = test_chat_runtime_state();
        let data_path = state.data_path.clone();

        assert_eq!(
            allocate_next_short_id(&data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("alloc"),
            0
        );
        assert_eq!(
            allocate_next_short_id(&data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("alloc"),
            1
        );
        // 其它域从 0 开始，互不影响。
        assert_eq!(
            allocate_next_short_id(&data_path, SHORT_ID_DOMAIN_AGENT).expect("alloc"),
            0
        );
        // 回到会话域继续向前，不回收。
        assert_eq!(
            allocate_next_short_id(&data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("alloc"),
            2
        );
        assert_eq!(
            peek_next_short_id(&data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("peek"),
            3
        );
        assert_eq!(
            peek_next_short_id(&data_path, SHORT_ID_DOMAIN_AGENT).expect("peek"),
            1
        );
    }

    /// 历史会话迁移：按 createdAt 升序补号，重跑幂等。
    #[test]
    fn backfill_conversation_short_ids_should_order_by_created_at_and_be_idempotent() {
        let state = test_chat_runtime_state();
        insert_test_conversation_metadata(&state, "conv-late", "2024-03-01T00:00:00Z", None);
        insert_test_conversation_metadata(&state, "conv-early", "2024-01-01T00:00:00Z", None);
        insert_test_conversation_metadata(&state, "conv-mid", "2024-02-01T00:00:00Z", None);

        let assigned = backfill_conversation_short_ids(&state).expect("backfill");
        assert_eq!(assigned, 3);
        assert_eq!(conversation_short_id_of(&state, "conv-early"), Some(0));
        assert_eq!(conversation_short_id_of(&state, "conv-mid"), Some(1));
        assert_eq!(conversation_short_id_of(&state, "conv-late"), Some(2));
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("peek"),
            3
        );

        // 再跑一次：没有待分配的，号一个都不变。
        let again = backfill_conversation_short_ids(&state).expect("backfill again");
        assert_eq!(again, 0);
        assert_eq!(conversation_short_id_of(&state, "conv-early"), Some(0));
        assert_eq!(conversation_short_id_of(&state, "conv-late"), Some(2));
    }

    /// P1 回归：V5 瘦身后 JSON 里已经没有 createdAt，补号必须按 `created_at` 列升序，
    /// 不能退化成「按主键字典序」。
    #[test]
    fn backfill_conversation_short_ids_should_order_by_created_at_column_after_v5_slim() {
        let state = test_chat_runtime_state();
        // 主键字典序 a < b < c，创建时间序 b < c < a：两种排法结果不同，能钉住依据。
        insert_test_conversation_metadata(&state, "conv-a", "2024-03-01T00:00:00Z", None);
        insert_test_conversation_metadata(&state, "conv-b", "2024-01-01T00:00:00Z", None);
        insert_test_conversation_metadata(&state, "conv-c", "2024-02-01T00:00:00Z", None);

        let raw = conversation_metadata_json_of(&state, "conv-a");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("parse metadata json");
        assert!(
            value.get("createdAt").is_none(),
            "V5 瘦身后 JSON 不该再有 createdAt，时间只住在列里：{raw}"
        );

        let assigned = backfill_conversation_short_ids(&state).expect("backfill");
        assert_eq!(assigned, 3);
        assert_eq!(conversation_short_id_of(&state, "conv-b"), Some(0));
        assert_eq!(conversation_short_id_of(&state, "conv-c"), Some(1));
        assert_eq!(conversation_short_id_of(&state, "conv-a"), Some(2));
    }

    /// 已有短 ID 的会话在迁移中不得被覆盖：模拟迁移中断后重启继续。
    #[test]
    fn backfill_should_keep_existing_short_ids() {        let state = test_chat_runtime_state();
        insert_test_conversation_metadata(&state, "conv-has-id", "2024-01-01T00:00:00Z", Some(5));
        insert_test_conversation_metadata(&state, "conv-no-id", "2024-01-02T00:00:00Z", None);

        let assigned = backfill_conversation_short_ids(&state).expect("backfill");
        assert_eq!(assigned, 1);
        assert_eq!(
            conversation_short_id_of(&state, "conv-has-id"),
            Some(5),
            "已分配的号必须原样保留"
        );
        assert_eq!(
            conversation_short_id_of(&state, "conv-no-id"),
            Some(0),
            "空缺号从 0 起补"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("peek"),
            6
        );
    }

    /// 双解析：纯数字按短 ID 寻址，UUID / 文本按主键原样返回。
    #[test]
    fn resolve_conversation_reference_should_accept_short_id_and_primary_key() {
        let state = test_chat_runtime_state();
        insert_test_conversation_metadata(&state, "conv-resolve", "2024-05-01T00:00:00Z", Some(42));

        assert_eq!(
            resolve_conversation_id_reference(&state, "42").expect("resolve short id"),
            Some("conv-resolve".to_string())
        );
        assert_eq!(
            resolve_conversation_id_reference(&state, "#42").expect("resolve short id with prefix"),
            Some("conv-resolve".to_string())
        );
        assert_eq!(
            resolve_conversation_id_reference(&state, "conv-resolve").expect("resolve primary key"),
            Some("conv-resolve".to_string())
        );
        assert_eq!(
            resolve_conversation_id_reference(&state, "9999").expect("resolve missing"),
            None
        );
        assert_eq!(
            resolve_conversation_id_reference(&state, "   ").expect("resolve blank"),
            None
        );
    }

    /// 手工往会话库写一条元数据：迁移与解析只依赖库里的行，不依赖内存缓存。
    ///
    /// 写入形态与 V5 之后的库一致：短 ID 与创建时间只在各自列里，metadata_json 里
    /// 没有 `shortId` / `createdAt`。补号读的是 `created_at` 列，不是 JSON。
    fn insert_test_conversation_metadata(
        state: &AppState,
        conversation_id: &str,
        created_at: &str,
        short_id: Option<u64>,
    ) {
        let metadata = serde_json::json!({
            "id": conversation_id,
            "title": conversation_id,
        });
        let conn = crate::message_store::chat_metadata_store_open(&state.data_path)
            .expect("open chat metadata");
        conn.execute(
            "INSERT INTO conversation_metadata(conversation_id, metadata_json, storage_revision, updated_at, short_id, created_at)
             VALUES(?1, ?2, 0, ?3, ?4, ?5)
             ON CONFLICT(conversation_id) DO UPDATE SET metadata_json=excluded.metadata_json, updated_at=excluded.updated_at",
            rusqlite::params![
                conversation_id,
                serde_json::to_string(&metadata).expect("serialize metadata"),
                created_at,
                short_id.map(|value| value as i64),
                created_at
            ],
        )
        .expect("insert conversation metadata");
    }

    fn conversation_short_id_of(state: &AppState, conversation_id: &str) -> Option<u64> {        use rusqlite::OptionalExtension as _;
        let conn = crate::message_store::chat_metadata_store_open(&state.data_path)
            .expect("open chat metadata");
        let value: Option<i64> = conn
            .query_row(
                "SELECT short_id FROM conversation_metadata WHERE conversation_id=?1",
                rusqlite::params![conversation_id],
                |row| row.get(0),
            )
            .optional()
            .expect("query short id");
        value.map(|item| item as u64)
    }

    /// 读出会话库里某条行的 metadata_json 原文（用来断言短 ID 没被塞进 JSON）。
    fn conversation_metadata_json_of(state: &AppState, conversation_id: &str) -> String {
        let conn = crate::message_store::chat_metadata_store_open(&state.data_path)
            .expect("open chat metadata");
        conn.query_row(
            "SELECT metadata_json FROM conversation_metadata WHERE conversation_id=?1",
            rusqlite::params![conversation_id],
            |row| row.get::<_, String>(0),
        )
        .expect("query metadata json")
    }

    /// 端到端：分配 -> 真实落盘 -> 从存储读回一致 -> 二次写盘不抹列 -> 重跑 bootstrap 号不漂移。
    ///
    /// 短 ID 只以 `conversation_metadata.short_id` 列为权威，metadata_json 里不许出现它。
    #[test]
    fn conversation_short_id_should_persist_in_column_and_survive_bootstrap() {
        let state = test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = test_chat_conversation("conv-short-id-e2e", "active", &now);
        conversation.short_id = None;
        let assigned = assign_conversation_short_id(&state, &mut conversation).expect("assign");
        state_write_conversation_cached(&state, &conversation).expect("write conversation");

        let raw = conversation_metadata_json_of(&state, "conv-short-id-e2e");
        assert!(
            !raw.contains("shortId"),
            "metadata_json 里不许出现 shortId，实际={raw}"
        );
        assert_eq!(
            conversation_short_id_of(&state, "conv-short-id-e2e"),
            Some(assigned),
            "落盘后列上必须有号"
        );

        let read_back =
            state_read_conversation_cached(&state, "conv-short-id-e2e").expect("read back");
        assert_eq!(
            read_back.short_id,
            Some(assigned),
            "读回的会话必须带上列里的号（投影不能掉件）"
        );

        // 模拟重启：内存缓存与待落盘队列全部作废，只剩磁盘 shard + SQLite 列。
        {
            state
                .cached_conversation_metadata
                .lock()
                .expect("lock metadata cache")
                .clear();
            state
                .cached_conversation_mtimes
                .lock()
                .expect("lock mtime cache")
                .clear();
            state
                .cached_conversation_dirty_ids
                .lock()
                .expect("lock dirty ids")
                .clear();
            state
                .cached_deleted_conversation_ids
                .lock()
                .expect("lock deleted ids")
                .clear();
            *state
                .conversation_persist_pending
                .lock()
                .expect("lock pending persist") = None;
        }
        let restarted = state_read_conversation_cached(&state, "conv-short-id-e2e")
            .expect("read back after restart");
        assert_eq!(
            restarted.short_id,
            Some(assigned),
            "重启后必须从 short_id 列把号还原回来"
        );

        // 模拟后续保存（改标题、追加消息）：UPDATE 绝不改列。
        let mut updated = read_back.clone();
        updated.title = "改过标题".to_string();
        state_write_conversation_cached(&state, &updated).expect("write again");
        assert_eq!(
            conversation_short_id_of(&state, "conv-short-id-e2e"),
            Some(assigned),
            "再次写入不得改动已锁定的号"
        );

        // 模拟重启：号不重排、游标不跳。
        run_global_short_id_bootstrap(&state).expect("bootstrap");
        assert_eq!(
            conversation_short_id_of(&state, "conv-short-id-e2e"),
            Some(assigned),
            "启动自检不得覆盖已分配的号"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_CONVERSATION).expect("peek"),
            assigned + 1,
            "游标应停在已发号的下一个"
        );

        // 新会话继续向前取号，绝不回收。
        let mut another = test_chat_conversation("conv-short-id-e2e-2", "active", &now);
        another.short_id = None;
        assert_eq!(
            assign_conversation_short_id(&state, &mut another).expect("assign second"),
            assigned + 1,
            "新会话的号必须单调前进"
        );
    }

    /// 人格补号：全部未分配时按序补满，号唯一，重跑幂等。
    #[test]
    fn backfill_agent_short_ids_should_assign_and_stay_idempotent() {
        let state = test_chat_runtime_state();
        let mut agents = state_read_agents_cached(&state).expect("read agents");
        for agent in &mut agents {
            agent.short_id = None;
        }
        state_write_agents_cached(&state, &agents).expect("write agents");

        let assigned = backfill_agent_short_ids(&state).expect("backfill agents");
        assert_eq!(assigned, agents.len());
        let after = state_read_agents_cached(&state).expect("read agents again");
        assert!(
            after.iter().all(|agent| agent.short_id.is_some()),
            "补号之后每个人都该有号"
        );
        let numbers: std::collections::BTreeSet<u64> =
            after.iter().filter_map(|agent| agent.short_id).collect();
        assert_eq!(numbers.len(), after.len(), "号不得重复");
        assert_eq!(
            backfill_agent_short_ids(&state).expect("again"),
            0,
            "重跑不得再分配"
        );
        let again = state_read_agents_cached(&state).expect("read agents third time");
        assert_eq!(
            again
                .iter()
                .map(|agent| (agent.id.clone(), agent.short_id))
                .collect::<Vec<_>>(),
            after
                .iter()
                .map(|agent| (agent.id.clone(), agent.short_id))
                .collect::<Vec<_>>(),
            "重跑不得改动已分配的号"
        );
    }

    /// 保存人格时同 id 必须沿用旧号：前端回传丢了 shortId 也不能重发。
    #[test]
    fn inherit_agent_short_ids_should_keep_previous_number_for_same_agent() {
        let state = test_chat_runtime_state();
        let mut previous = state_read_agents_cached(&state).expect("read agents");
        assert!(!previous.is_empty(), "默认状态应至少内置一个人格");
        for (index, agent) in previous.iter_mut().enumerate() {
            agent.short_id = Some(100 + index as u64);
        }
        let expected = previous
            .iter()
            .map(|agent| (agent.id.clone(), agent.short_id))
            .collect::<Vec<_>>();
        let mut incoming = previous.clone();
        for agent in &mut incoming {
            // 模拟前端回传：结构里没有 shortId 字段。
            agent.short_id = None;
        }
        let assigned =
            inherit_or_assign_agent_short_ids(&state, &previous, &mut incoming).expect("inherit");
        assert_eq!(assigned, 0, "同 id 不该重新分配");
        assert_eq!(
            incoming
                .iter()
                .map(|agent| (agent.id.clone(), agent.short_id))
                .collect::<Vec<_>>(),
            expected,
            "每个人都必须沿用旧号"
        );
    }

    /// 配置补号：供应商、模型条目与远程渠道各自按现有顺序补号，重跑幂等。
    /// 号挂在持久的供应商与模型条目上，派生端点只带出，不再把号发给会蒸发的端点。
    #[test]
    fn backfill_app_config_short_ids_should_assign_in_order_and_be_idempotent() {
        let state = test_chat_runtime_state();
        let mut config = state_read_config_cached(&state).expect("read config");
        assert!(
            !config.api_providers.is_empty(),
            "默认配置应至少有一个供应商"
        );
        for provider in &mut config.api_providers {
            provider.short_id = None;
            for model in &mut provider.models {
                model.short_id = None;
            }
        }
        for channel in &mut config.remote_im_channels {
            channel.short_id = None;
        }
        let model_count: usize = config
            .api_providers
            .iter()
            .map(|provider| {
                provider
                    .models
                    .iter()
                    .filter(|model| !model.model.trim().is_empty())
                    .count()
            })
            .sum();
        let expected = config.api_providers.len() + model_count + config.remote_im_channels.len();
        state_write_config_cached(&state, &config).expect("write config");

        assert_eq!(
            backfill_app_config_short_ids(&state).expect("backfill config"),
            expected
        );
        let after = state_read_config_cached(&state).expect("read config again");
        for (index, provider) in after.api_providers.iter().enumerate() {
            assert_eq!(
                provider.short_id,
                Some(index as u64),
                "供应商按顺序补号"
            );
        }
        let mut next_model_id = 0u64;
        for provider in after.api_providers.iter() {
            for model in provider.models.iter().filter(|item| !item.model.trim().is_empty()) {
                assert_eq!(model.short_id, Some(next_model_id), "模型条目按顺序补号");
                next_model_id += 1;
            }
        }
        assert!(
            after
                .remote_im_channels
                .iter()
                .all(|channel| channel.short_id.is_some()),
            "远程渠道也要补上号"
        );
        assert_eq!(
            backfill_app_config_short_ids(&state).expect("backfill again"),
            0,
            "重跑不得再分配"
        );
    }

    /// 老数据首次补号的盘上回归锁：临时目录里写不带 `shortId` 的供应商文件，
    /// 按真实启动顺序读盘 → `run_global_short_id_bootstrap` → 写回 → 重新读盘。
    ///
    /// 第一遍：每个供应商与模型条目的号必须真写进 `providers/*.json`，且与读盘顺序
    /// （文件路径排序）一致；第二遍：号逐个不变、文件字节不变、两个域的游标不变；
    /// 手工删掉一个供应商的 `shortId` 再跑：只给它补一个新号（旧号作废、绝不回收），
    /// 其余供应商与全部模型条目原样不动。
    ///
    /// 已有的内存版用例只证明缓存里的号连续，这里锁的是老数据/新装的真实起点：
    /// 文件、回读、游标三处任何一处断链，都会让界面上的短 ID 再次静默变回 `-`。
    /// `run_global_short_id_bootstrap` 不回传各域 `assigned`（只写日志），第二、三遍
    /// 在它之后再调一次它内部的配置域补号量返回值，作为「确实分配了 0 / 只分配了 1」的探针。
    #[test]
    fn app_config_bootstrap_should_backfill_short_ids_on_disk_idempotently() {
        fn legacy_model(model_name: &str) -> ApiModelConfig {
            ApiModelConfig {
                model: model_name.to_string(),
                short_id: None,
                ..Default::default()
            }
        }
        fn legacy_provider(
            id: &str,
            name: &str,
            models: &[&str],
        ) -> ApiProviderConfig {
            ApiProviderConfig {
                id: id.to_string(),
                short_id: None,
                name: name.to_string(),
                api_keys: vec!["test-key".to_string()],
                cached_model_options: Vec::new(),
                models: models.iter().map(|model| legacy_model(model)).collect(),
                ..Default::default()
            }
        }
        fn read_json(path: &std::path::PathBuf) -> serde_json::Value {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|err| panic!("读取 {} 失败：{err}", path.display()));
            serde_json::from_str(&text)
                .unwrap_or_else(|err| panic!("解析 {} 失败：{err}", path.display()))
        }
        fn write_json(path: &std::path::PathBuf, value: &serde_json::Value) {
            let text = format!(
                "{}\n",
                serde_json::to_string_pretty(value).expect("serialize json")
            );
            std::fs::write(path, text)
                .unwrap_or_else(|err| panic!("写入 {} 失败：{err}", path.display()));
        }
        fn provider_file_snapshot(
            dir: &std::path::PathBuf,
        ) -> std::collections::BTreeMap<String, String> {
            let mut snapshot = std::collections::BTreeMap::new();
            for entry in std::fs::read_dir(dir).expect("read providers dir") {
                let entry = entry.expect("provider dir entry");
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                snapshot.insert(name, std::fs::read_to_string(&path).expect("read provider file"));
            }
            snapshot
        }
        fn invalidate_config_cache(state: &AppState) {
            *state
                .cached_config
                .lock()
                .expect("lock config cache") = None;
            *state
                .cached_config_mtime
                .lock()
                .expect("lock config mtime cache") = None;
        }
        fn provider_ids(config: &AppConfig) -> Vec<(String, Option<u64>)> {
            config
                .api_providers
                .iter()
                .map(|provider| (provider.id.clone(), provider.short_id))
                .collect()
        }
        fn model_ids(config: &AppConfig) -> Vec<(String, String, Option<u64>)> {
            let mut out = Vec::new();
            for provider in &config.api_providers {
                for model in &provider.models {
                    out.push((provider.id.clone(), model.model.clone(), model.short_id));
                }
            }
            out
        }

        let state = test_chat_runtime_state();
        let mut config = AppConfig::default();
        config.api_providers = vec![
            legacy_provider("provider-a", "供应商 A", &["a-model-1", "a-model-2"]),
            legacy_provider("provider-b", "供应商 B", &["b-model-1"]),
            legacy_provider("provider-c", "供应商 C", &["c-model-1", "c-model-2", "c-model-3"]),
        ];
        config.image_providers.clear();
        config.search_engines.clear();
        config.remote_im_channels.clear();
        config.api_configs.clear();
        write_config(&state.config_path, &config).expect("write legacy config");

        // 抹成老数据的形状：供应商与模型条目上都没有 shortId 键，不只是值为 null。
        let providers_dir = config_providers_dir(&state.config_path);
        for provider_id in ["provider-a", "provider-b", "provider-c"] {
            let path = providers_dir.join(format!("{provider_id}.json"));
            let mut value = read_json(&path);
            let object = value.as_object_mut().expect("provider file must be object");
            object.remove("shortId");
            if let Some(models) = object
                .get_mut("models")
                .and_then(serde_json::Value::as_object_mut)
            {
                for entry in models.values_mut() {
                    if let Some(entry_object) = entry.as_object_mut() {
                        entry_object.remove("shortId");
                    }
                }
            }
            write_json(&path, &value);
            let reread = read_json(&path);
            assert!(
                reread.get("shortId").is_none(),
                "老数据文件不许预带供应商 shortId：{reread}"
            );
            for (_, entry) in reread["models"].as_object().expect("models object") {
                assert!(
                    entry.get("shortId").is_none(),
                    "老数据文件不许预带模型 shortId：{entry}"
                );
            }
        }

        let initial = read_config(&state.config_path).expect("read legacy config from disk");
        assert_eq!(
            provider_ids(&initial),
            vec![
                ("provider-a".to_string(), None),
                ("provider-b".to_string(), None),
                ("provider-c".to_string(), None),
            ],
            "读盘顺序必须与供应商文件路径排序一致"
        );
        assert!(
            model_ids(&initial).iter().all(|(_, _, short_id)| short_id.is_none()),
            "老数据里模型条目必须全都没有号"
        );

        let expected_models_after_first: Vec<(String, String, Option<u64>)> = vec![
            ("provider-a".to_string(), "a-model-1".to_string(), Some(0)),
            ("provider-a".to_string(), "a-model-2".to_string(), Some(1)),
            ("provider-b".to_string(), "b-model-1".to_string(), Some(2)),
            ("provider-c".to_string(), "c-model-1".to_string(), Some(3)),
            ("provider-c".to_string(), "c-model-2".to_string(), Some(4)),
            ("provider-c".to_string(), "c-model-3".to_string(), Some(5)),
        ];
        let assert_model_file_ids = |expected: &[(String, String, Option<u64>)]| {
            for (provider_id, model_name, expected_id) in expected {
                let value = read_json(&providers_dir.join(format!("{provider_id}.json")));
                let actual = value
                    .get("models")
                    .and_then(|models| models.get(model_name.as_str()))
                    .and_then(|entry| entry.get("shortId"))
                    .and_then(serde_json::Value::as_u64);
                assert_eq!(actual, *expected_id, "盘上模型条目 {provider_id}/{model_name} 的号不对");
            }
        };

        // 第一遍：真实启动入口补号，号必须落盘且与读盘顺序一致。
        invalidate_config_cache(&state);
        run_global_short_id_bootstrap(&state).expect("first bootstrap");
        let after_first = read_config(&state.config_path).expect("reread config after first bootstrap");
        let expected_providers_after_first: Vec<(String, Option<u64>)> = vec![
            ("provider-a".to_string(), Some(0)),
            ("provider-b".to_string(), Some(1)),
            ("provider-c".to_string(), Some(2)),
        ];
        assert_eq!(
            provider_ids(&after_first),
            expected_providers_after_first,
            "第一遍补号必须按读盘顺序发供应商号"
        );
        assert_eq!(
            model_ids(&after_first),
            expected_models_after_first,
            "第一遍补号必须按读盘顺序发模型号"
        );
        for (provider_id, expected_id) in &expected_providers_after_first {
            let value = read_json(&providers_dir.join(format!("{provider_id}.json")));
            assert_eq!(
                value.get("shortId").and_then(serde_json::Value::as_u64),
                *expected_id,
                "盘上供应商文件 {provider_id} 必须真有 shortId"
            );
        }
        assert_model_file_ids(&expected_models_after_first);
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_PROVIDER).expect("peek provider"),
            3,
            "供应商域游标必须停在已发号的下一个"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_CONFIG).expect("peek api config"),
            6,
            "模型域游标必须停在已发号的下一个"
        );
        let files_after_first = provider_file_snapshot(&providers_dir);
        let app_config_after_first =
            std::fs::read_to_string(&state.config_path).expect("read app config after first");

        // 第二遍：号、文件字节与游标都不许动，配置域补号返回值必须为 0。
        invalidate_config_cache(&state);
        run_global_short_id_bootstrap(&state).expect("second bootstrap");
        assert_eq!(
            backfill_app_config_short_ids(&state).expect("backfill probe after second bootstrap"),
            0,
            "第二遍不得再分配任何号"
        );
        let after_second = read_config(&state.config_path).expect("reread config after second bootstrap");
        assert_eq!(provider_ids(&after_second), expected_providers_after_first, "第二遍供应商号不许变");
        assert_eq!(model_ids(&after_second), expected_models_after_first, "第二遍模型号不许变");
        assert_eq!(
            provider_file_snapshot(&providers_dir),
            files_after_first,
            "第二遍不许改写供应商文件"
        );
        assert_eq!(
            std::fs::read_to_string(&state.config_path).expect("read app config after second"),
            app_config_after_first,
            "第二遍不许改写主配置"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_PROVIDER).expect("peek provider"),
            3,
            "第二遍不许推进供应商域游标"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_CONFIG).expect("peek api config"),
            6,
            "第二遍不许推进模型域游标"
        );

        // 手工删掉 provider-b 的 shortId：只补这一个新号（旧号 1 作废不回收），其余原样不动。
        let provider_b_path = providers_dir.join("provider-b.json");
        let mut provider_b = read_json(&provider_b_path);
        provider_b
            .as_object_mut()
            .expect("provider-b file must be object")
            .remove("shortId");
        write_json(&provider_b_path, &provider_b);

        invalidate_config_cache(&state);
        run_global_short_id_bootstrap(&state).expect("third bootstrap");
        assert_eq!(
            backfill_app_config_short_ids(&state).expect("backfill probe after third bootstrap"),
            0,
            "第三遍之后不许还有待补的号"
        );
        let after_third = read_config(&state.config_path).expect("reread config after third bootstrap");
        assert_eq!(
            provider_ids(&after_third),
            vec![
                ("provider-a".to_string(), Some(0)),
                ("provider-b".to_string(), Some(3)),
                ("provider-c".to_string(), Some(2)),
            ],
            "删号后只给被删的那个供应商顺延新号，已发出去的旧号不回收"
        );
        assert_eq!(model_ids(&after_third), expected_models_after_first, "删供应商号不许影响模型号");
        let provider_b_after = read_json(&provider_b_path);
        assert_eq!(
            provider_b_after.get("shortId").and_then(serde_json::Value::as_u64),
            Some(3),
            "盘上只应给被删供应商补一个新号"
        );
        assert_model_file_ids(&expected_models_after_first);
        assert_eq!(
            provider_file_snapshot(&providers_dir)
                .get("provider-a.json")
                .cloned(),
            files_after_first.get("provider-a.json").cloned(),
            "未被删号的供应商文件不许动"
        );
        assert_eq!(
            provider_file_snapshot(&providers_dir)
                .get("provider-c.json")
                .cloned(),
            files_after_first.get("provider-c.json").cloned(),
            "未被删号的供应商文件不许动"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_PROVIDER).expect("peek provider"),
            4,
            "供应商域只应为被删的那个补发一个号"
        );
        assert_eq!(
            peek_next_short_id(&state.data_path, SHORT_ID_DOMAIN_API_CONFIG).expect("peek api config"),
            6,
            "模型域游标不许动"
        );
    }

    /// MCP 新建才分配：已有号原样保留，新服务按序取号。
    #[test]
    fn resolve_mcp_server_short_id_should_only_allocate_for_new_server() {
        let state = test_chat_runtime_state();
        assert_eq!(
            resolve_mcp_server_short_id(&state, "mcp-test-new-a", None).expect("resolve"),
            Some(0)
        );
        assert_eq!(
            resolve_mcp_server_short_id(&state, "mcp-test-new-b", None).expect("resolve"),
            Some(1)
        );
        // 已经带号（编辑既有服务）时原样沿用，不再取号。
        assert_eq!(
            resolve_mcp_server_short_id(&state, "mcp-test-new-a", Some(9)).expect("resolve"),
            Some(9)
        );
    }

    /// exec 前置改读会话元数据后，工作区与权限判定必须与整读版逐项一致。
    ///
    /// 风险点很具体：元数据视图若漏掉某个工作区字段（比如 `shell_workspaces` 的 access，
    /// 或 `shell_autonomous_mode`），判定会静默变宽松或变严格，而界面上看不出任何异常。
    /// 所以这里把同一份会话落盘，再从磁盘分别读两个视图，跑同一条判定链逐项比。
    #[test]
    fn terminal_workspace_judgement_matches_between_metadata_and_full_read() {
        let workspace_dir = std::env::temp_dir().join(format!(
            "easy-call-ai-meta-parity-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&workspace_dir).expect("创建工作区目录");
        let workspace_text = workspace_dir.to_string_lossy().to_string();

        let state = test_chat_runtime_state();
        let mut conversation = test_active_conversation_with_messages(Vec::new(), None);
        conversation.shell_work_mode = SHELL_WORK_MODE_DIRECTORY.to_string();
        conversation.shell_autonomous_mode = false;
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "parity-workspace".to_string(),
            name: "parity".to_string(),
            path: workspace_text.clone(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }];
        state_schedule_conversation_persist(&state, &conversation).expect("落盘会话");

        let conversation_id = conversation.id.clone();
        // 视图一：整读（含消息正文）。
        let full = conversation_service_v2()
            .try_read_persisted_conversation(&state, &conversation_id)
            .expect("整读会话")
            .expect("会话必须存在");
        // 视图二：元数据（exec 前置现在用的那条读法）。
        let meta = conversation_service_v2()
            .get_conversation_metadata_record(&state, &conversation_id)
            .expect("读会话元数据");

        let full_workspaces =
            terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&full))
                .expect("整读版工作区列表");
        let meta_workspaces =
            terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&meta))
                .expect("元数据版工作区列表");
        assert_eq!(
            full_workspaces.len(),
            meta_workspaces.len(),
            "两个视图的工作区数量必须一致"
        );
        for (full_ws, meta_ws) in full_workspaces.iter().zip(meta_workspaces.iter()) {
            assert_eq!(full_ws.id, meta_ws.id, "工作区 id 必须一致");
            assert_eq!(full_ws.name, meta_ws.name, "工作区名称必须一致");
            assert_eq!(full_ws.level, meta_ws.level, "工作区层级必须一致");
            assert_eq!(full_ws.access, meta_ws.access, "工作区权限必须一致");
            assert_eq!(full_ws.path, meta_ws.path, "工作区路径必须一致");
        }
        // 字段级：元数据视图不许丢工作区相关字段。
        assert_eq!(full.shell_work_mode, meta.shell_work_mode);
        assert_eq!(full.shell_autonomous_mode, meta.shell_autonomous_mode);
        assert_eq!(
            full.shell_workspaces.len(),
            meta.shell_workspaces.len(),
            "工作区条目数必须一致"
        );
        // 判定链：同一个目标路径必须落在同一个工作区、拿同一个权限。
        let target = PathBuf::from(&workspace_text);
        let full_match =
            terminal_match_workspace_for_target_in_conversation(&state, Some(&full), &target)
                .expect("整读版匹配");
        let meta_match =
            terminal_match_workspace_for_target_in_conversation(&state, Some(&meta), &target)
                .expect("元数据版匹配");
        assert_eq!(
            full_match.map(|workspace| workspace.access),
            meta_match.map(|workspace| workspace.access),
            "同一路径的权限判定必须一致"
        );
        let _ = std::fs::remove_dir_all(&workspace_dir);
    }

    /// exec 前置链路一次都不许整读会话消息。
    ///
    /// 这条锁的是 #256 的真实现场：单次 exec 前置曾因反复整读全部消息花掉 22.2 秒，
    /// 而子进程起来只要 7 毫秒。会话里塞进 800 条消息再跑前置链——如果哪天有人把
    /// 整读读法加回工作区判定，这里立刻会从 0 变正，不管消息有多长。
    #[test]
    fn terminal_preflight_must_not_read_whole_conversation() {
        let workspace_dir = std::env::temp_dir().join(format!(
            "easy-call-ai-preflight-no-full-read-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&workspace_dir).expect("创建工作区目录");
        let workspace_text = workspace_dir.to_string_lossy().to_string();

        let state = test_chat_runtime_state();
        let messages = (0..800)
            .map(|index| {
                let role = if index % 2 == 0 { "user" } else { "assistant" };
                test_text_message(role, &format!("第 {index} 条消息正文，用来把会话撑长。"), &now_iso())
            })
            .collect::<Vec<_>>();
        let mut conversation = test_active_conversation_with_messages(messages, None);
        conversation.shell_work_mode = SHELL_WORK_MODE_DIRECTORY.to_string();
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "preflight-workspace".to_string(),
            name: "preflight".to_string(),
            path: workspace_text.clone(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }];
        state_schedule_conversation_persist(&state, &conversation).expect("落盘会话");

        // 对照组：先把计数器校准一次——整读接口必须真的能让它动，否则下面的 0 是假绿。
        message_store::reset_read_all_messages_call_count();
        let _ = conversation_service_v2()
            .try_read_persisted_conversation(&state, &conversation.id)
            .expect("整读会话");
        assert!(
            message_store::read_all_messages_call_count() > 0,
            "计数器失效：整读接口调用后计数必须增加"
        );

        // 正题：元数据读法 + 整条工作区/权限判定链，不许触发任何整读。
        message_store::reset_read_all_messages_call_count();
        let chat_key = conversation.id.clone();
        let session_id = inflight_chat_key(DEFAULT_AGENT_ID, Some(chat_key.as_str()));
        let conversation_snapshot =
            terminal_session_conversation_meta(&state, &session_id).expect("读会话元数据");
        assert!(
            conversation_snapshot.is_some(),
            "会话必须能被元数据读法取到，否则下面的断言没有意义"
        );
        let _ = terminal_session_root_canonical(&state, &session_id).expect("会话根目录");
        let _ = resolve_terminal_cwd(&state, &session_id, None).expect("解析 cwd");
        let target = PathBuf::from(&workspace_text);
        let _ = terminal_match_workspace_for_session_target(&state, &session_id, &target)
            .expect("工作区匹配");
        let _ = terminal_allowed_project_roots_for_conversation_canonical(
            &state,
            conversation_snapshot.as_ref(),
        )
        .expect("工作区根列表");
        assert_eq!(
            message_store::read_all_messages_call_count(),
            0,
            "exec 前置链路整读了会话消息，这正是 #256 那 22 秒的来源"
        );
        let _ = std::fs::remove_dir_all(&workspace_dir);
    }



    /// 造一轮「用户提问 → 一次写文件的工具调用 → 工具结果」，工具结果挂在 assistant 消息的 tool_call 里。
    fn tool_review_test_round(label: &str) -> Vec<ChatMessage> {
        let now = now_iso();
        let call_id = format!("call_{label}");
        let path = format!("{label}.txt");
        let user = test_text_message("user", &format!("{label} 请求"), &now);
        let mut assistant = test_text_message("assistant", "", &now);
        assistant.tool_call = Some(vec![
            serde_json::json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": call_id,
                    "type": "function",
                    "function": {
                        "name": "write",
                        "arguments": serde_json::json!({"path": path, "content": "line\n"}).to_string(),
                    }
                }]
            }),
            serde_json::json!({
                "role": "tool",
                "tool_call_id": call_id,
                "content": serde_json::json!({
                    "ok": true,
                    "changed": [{"path": path, "op": "add"}],
                })
                .to_string(),
            }),
        ]);
        vec![user, assistant]
    }

    #[test]
    fn tool_review_recent_block_slice_matches_full_scan_on_last_batch() {
        let mut messages = tool_review_test_round("round1");
        messages.extend(tool_review_test_round("round2"));

        let full_batches = collect_tool_review_batches_internal(&messages);
        assert_eq!(full_batches.len(), 2, "两轮对话应产出两个批次");

        // 最近块切片：从最后一条 user 消息开始，前面更早的块不读。
        let last_user_index = messages
            .iter()
            .rposition(|message| message.role.trim().eq_ignore_ascii_case("user"))
            .expect("测试消息里必须有一条 user");
        let slice_batches = collect_tool_review_batches_internal(&messages[last_user_index..]);
        assert_eq!(slice_batches.len(), 1, "当前轮切片只能产出一个批次");

        let full_last = full_batches.last().expect("全量路径至少有一批");
        let slice_last = &slice_batches[0];
        assert_eq!(slice_last.batch_key, full_last.batch_key);
        assert_eq!(slice_last.user_message_id, full_last.user_message_id);
        assert_eq!(slice_last.items.len(), full_last.items.len());
        for (sliced, full) in slice_last.items.iter().zip(full_last.items.iter()) {
            assert_eq!(sliced.call_id, full.call_id);
            // 这一条是全部意义所在：审查会按 message_id 回写工具结果，
            // 两条读取路径必须指向同一条消息，否则审查会安静地写到另一轮上。
            assert_eq!(
                sliced.message_id, full.message_id,
                "最近块切片与全量读取的 message_id 必须逐条相等"
            );
            assert_eq!(sliced.tool_name, full.tool_name);
            assert_eq!(sliced.result_text, full.result_text);
        }
    }

    /// 块边界与轮次无关：切片可能从一个轮次中间开始，前导是上一轮的工具结果。
    /// 这些消息没有 user 起点，必须被丢掉；当前轮仍要正确成批，且不能凭空造出批次。
    #[test]
    fn tool_review_block_slice_drops_leading_messages_without_user_start() {
        let round1 = tool_review_test_round("round1");
        let round2 = tool_review_test_round("round2");
        let mut messages = round1.clone();
        messages.extend(round2.clone());

        let full_last = collect_tool_review_batches_internal(&messages)
            .last()
            .cloned()
            .expect("全量路径至少有一批");

        // 模拟块边界切在 round2 的 user 之后：切片以 round1 的 assistant 结果开头。
        let assistant_of_round1 = round1.get(1).expect("第一轮含 assistant 消息").clone();
        let mut slice = vec![assistant_of_round1];
        slice.extend(round2);

        let batches = collect_tool_review_batches_internal(&slice);
        assert_eq!(batches.len(), 1, "前导无 user 起点的消息不许造出额外批次");
        let last = &batches[0];
        assert_eq!(last.batch_key, full_last.batch_key);
        assert_eq!(last.items.len(), full_last.items.len());
        for (sliced, full) in last.items.iter().zip(full_last.items.iter()) {
            assert_eq!(sliced.call_id, full.call_id);
            assert_eq!(
                sliced.message_id, full.message_id,
                "丢弃前导后，当前轮的工具结果仍须指向同一条消息"
            );
        }
    }

    /// 主页卡这条读取路径（最近块）既不许整读全会话，也必须真的拿到当前轮的批次。
    ///
    /// 两条断言缺一不可：只断言 0 次整读时，把实现改成「什么都不读、直接返回空批次」也能绿；
    /// 只断言有批次时，改回整读也能绿。
    #[test]
    fn tool_review_recent_block_batch_avoids_full_scan_and_finds_current_turn() {
        let state = test_chat_runtime_state();
        let mut messages = Vec::new();
        for index in 0..40 {
            messages.extend(tool_review_test_round(&format!("round{index}")));
        }
        let conversation = test_active_conversation_with_messages(messages, None);
        state_schedule_conversation_persist(&state, &conversation).expect("落盘会话");
        // 后台落盘 worker 在测试里没跑，必须同步排空，否则块读只能读到空存储。
        flush_pending_persists_blocking(&state).expect("同步写盘");

        message_store::reset_read_all_messages_call_count();
        let output = get_tool_review_current_turn_batch_internal(
            &state,
            ToolReviewConversationInput {
                conversation_id: conversation.id.clone(),
            },
        )
        .expect("读取当前轮批次");
        assert_eq!(
            message_store::read_all_messages_call_count(),
            0,
            "主页卡读取路径整读了会话消息"
        );

        let batch = output.batch.expect("当前轮必须有一个批次");
        assert_eq!(
            batch.user_message_id, conversation.messages[conversation.messages.len() - 2].id,
            "批次起点必须落在最后一轮的 user 消息上"
        );
        assert_eq!(batch.items.len(), 1, "最后一轮只有一次工具调用");
        assert_eq!(
            batch.items[0].call_id, "call_round39",
            "取到的必须是最后一轮的工具调用"
        );

        // 摘要不带 message_id，锚点相等只能对着收集结果断：审查会按它回写工具结果。
        let collected = collect_tool_review_batches_internal(
            &read_tool_review_recent_block_messages(&state, &conversation.id).expect("读最近块"),
        );
        let last_collected = collected.last().expect("最近块里必须有批次");
        assert_eq!(
            last_collected.items[0].message_id,
            conversation.messages[conversation.messages.len() - 1].id,
            "审查锚点必须指向最后一轮的工具结果消息"
        );
    }
