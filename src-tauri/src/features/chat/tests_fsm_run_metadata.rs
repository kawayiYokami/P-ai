    // ==================== 调度状态机：Run 头运行元数据 ====================

    /// Run 头必须记录本轮真实可用的工具清单与请求头。
    ///
    /// 旧链由 `call_model_dispatch` 返回的 `log_parts` 写入收口处的
    /// `last_execution_log_parts`；状态机接管后那条写入没了，Run 头的 tools 只能靠
    /// `model_round_start` 事件里的 `availableTools` 合并进来。这条用例钉住「合并这条路
    /// 真的把 tools 落到了 Run 头」，避免以后有人把 round_start 的 availableTools 去掉，
    /// 而 LogTab 的「可用工具」页签静默变空。
    #[test]
    fn run_metadata_should_record_tools_and_headers() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(run_metadata_should_record_tools_and_headers_inner)
            .expect("spawn dispatch test thread")
            .join()
            .expect("dispatch test thread panicked");
    }

    fn run_metadata_should_record_tools_and_headers_inner() {
        use httpmock::prelude::*;

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-run-metadata";
        let server = MockServer::start();
        let mut api = test_model_api_config("mock::gpt-4o-mini");
        api.base_url = format!("{}/v1", server.base_url());
        let config = test_model_config(vec![api.clone()], "mock::gpt-4o-mini");
        state_write_config_cached(&state, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

        // 本轮真实装配出来的工具清单：用装配结果做断言口径，不猜。
        let chat_session_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));
        let agent = default_agent();
        let assembly = test_runtime().block_on(assemble_runtime_tools(
            &config,
            &api,
            &agent,
            Some(&state),
            &chat_session_key,
        ));
        let expected_tools = assembly
            .tool_definitions
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        assert!(
            !expected_tools.is_empty(),
            "本轮没有装配出任何工具，Run 头 tools 用例无法成立"
        );

        let body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{
                    "index": 0,
                    "delta": {"role": "assistant", "content": "单轮正文"},
                    "finish_reason": null
                }]
            }),
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7}
            }),
        );
        let round_mock = server.mock(|when, then| {
            when.method(POST).path("/v1/chat/completions");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(body.clone());
        });

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-fsm-run-metadata".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));
        assert_eq!(
            outcome.as_ref().ok(),
            Some(&true),
            "单轮调度必须真的跑完一轮助理回复，结果={outcome:?}"
        );
        assert_eq!(round_mock.hits(), 1, "单轮请求必须真的发出过一次");

        let store = state.schedule_events.lock().expect("lock schedule events");
        let run = store
            .runs_by_conversation
            .get(conversation_id)
            .and_then(|deque| deque.back())
            .expect("本轮必须留下一条调度 run 记录");
        let tools = run
            .tools
            .as_ref()
            .unwrap_or_else(|| panic!("Run 头的 tools 不允许为空，run={run:?}"));
        let logged_names = tools
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        item.as_str()
                            .map(str::to_string)
                            .or_else(|| item.get("name").and_then(serde_json::Value::as_str).map(str::to_string))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for name in &expected_tools {
            assert!(
                logged_names.iter().any(|logged| logged == name),
                "Run 头 tools 必须包含本轮装配出的工具 {name}，实际={logged_names:?}"
            );
        }
        assert!(
            !run.headers.is_empty(),
            "Run 头的 headers 不允许为空，run={run:?}"
        );
    }
