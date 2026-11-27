    // ==================== 调度状态机：实例标识 ====================

    /// 重开调度的契约：换新实例 id，且日志先于新实例启动、两个 id 都写清楚。
    ///
    /// 端到端触发工具中途压缩需要模型返回工具调用 + 上下文超限 + 压缩流水线，
    /// 那部分由 `chat_round_should_run_in_one_fsm_instance` 之外的路径覆盖；
    /// 这条钉住的是「重开时 id 必须换、日志必须带两个 id」这条不变量。
    #[test]
    fn reopen_should_switch_instance_and_log_both_ids() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-reopen-contract";
        let mut round = DispatchRound::new(&state, conversation_id, Vec::new());
        let first = round.fsm_instance_id.clone();

        let previous = round.reopen_fsm_instance();
        assert_eq!(previous, first, "重开必须回传上一实例 id");
        assert_ne!(
            round.fsm_instance_id, first,
            "重开是新的状态机实例，id 必须换"
        );

        log_dispatch_reopen(conversation_id, &previous, &round.fsm_instance_id);

        let logs = fsm_reopen_logs_for(conversation_id);
        assert_eq!(logs.len(), 1, "重开必须留一条可分辨的日志");
        assert!(
            logs[0].contains(&previous) && logs[0].contains(&round.fsm_instance_id),
            "日志要同时写出上一实例与新实例：{}",
            logs[0]
        );
    }

    /// 某个会话在内存日志里出现过的状态机实例 id，按出现顺序去重。
    fn fsm_instance_ids_for(conversation_id: &str) -> Vec<String> {
        let needle = format!("conversation_id={conversation_id}");
        let mut ids: Vec<String> = Vec::new();
        for message in runtime_log_messages_snapshot() {
            if !message.contains("[调度状态机] 实例启动") || !message.contains(&needle) {
                continue;
            }
            let Some(rest) = message.split("instance=").nth(1) else {
                continue;
            };
            let id = rest.split_whitespace().next().unwrap_or("").to_string();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// 某个会话的重开调度日志（压缩重开）。
    fn fsm_reopen_logs_for(conversation_id: &str) -> Vec<String> {
        let needle = format!("会话={conversation_id}");
        runtime_log_messages_snapshot()
            .into_iter()
            .filter(|message| {
                message.contains("[调度状态机] 重开调度") && message.contains(&needle)
            })
            .collect()
    }

    /// 正常一轮（无压缩、无引导截断）：状态机实例 id 全程只有一个值。
    ///
    /// 这条覆盖 chat 入口的轮次穿透：状态 1/2 在 scheduler 侧、3/4 在核心执行器里跑，
    /// 但必须复用同一个轮次。出现第二个 id 又没有「重开调度」日志，就是断裂。
    ///
    /// 假象警示：第一版只断言「实例只有一个」，测试是通过的——因为没配 provider，
    /// 整轮在发请求之前就失败了，一个实例都没真正跑完。`mock.assert()` 与
    /// `outcome == Ok(true)` 两条断言加上之后才算证据：验收断言必须落在最终消费方。
    ///
    /// 真实调度链路过深，默认 2MB 测试线程栈会溢出，所以放大栈另起线程跑。
    #[test]
    fn chat_round_should_run_in_one_fsm_instance() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(chat_round_should_run_in_one_fsm_instance_inner)
            .expect("spawn dispatch test thread")
            .join()
            .expect("dispatch test thread panicked");
    }

    fn chat_round_should_run_in_one_fsm_instance_inner() {
        use httpmock::prelude::*;

        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST).path("/v1/chat/completions");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(concat!(
                    "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"收到\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
                    "data: [DONE]\n\n",
                ));
        });

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-single-instance";
        let base_url = format!("{}/v1", server.base_url());
        let mut api = test_model_api_config("mock::gpt-4o-mini");
        api.base_url = base_url;
        let config = test_model_config(vec![api], "mock::gpt-4o-mini");
        state_write_config_cached(&state, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-fsm-single".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));

        let ids = fsm_instance_ids_for(conversation_id);
        assert_eq!(
            outcome.as_ref().ok(),
            Some(&true),
            "本轮必须真的跑完一轮助理回复，结果={outcome:?} 实例={ids:?}"
        );
        // 这条断言是上面的前提：模型请求真的发出并被 mock 接住了，
        // 否则「实例只有一个」只能说明本轮什么都没跑。
        mock.assert();
        assert_eq!(
            ids.len(),
            1,
            "正常一轮只允许一个状态机实例，实际={ids:?} 结果={outcome:?}"
        );
        assert!(
            fsm_reopen_logs_for(conversation_id).is_empty(),
            "没有压缩时不许出现重开调度日志"
        );
    }
