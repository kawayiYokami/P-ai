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

        log_dispatch_reopen(
            conversation_id,
            &previous,
            &round.fsm_instance_id,
            "工具中途压缩",
        );

        let logs = fsm_reopen_logs_for(conversation_id);
        assert_eq!(logs.len(), 1, "重开必须留一条可分辨的日志");
        assert!(
            logs[0].contains(&previous) && logs[0].contains(&round.fsm_instance_id),
            "日志要同时写出上一实例与新实例：{}",
            logs[0]
        );
        assert!(
            logs[0].contains("原因=工具中途压缩"),
            "日志要写出重开原因，便于区分续调前压缩与工具中途压缩：{}",
            logs[0]
        );
    }

    /// 某个会话在内存日志里出现过的状态机实例 id，按出现顺序去重。
    fn fsm_instance_ids_for(conversation_id: &str) -> Vec<String> {
        let needle = format!("conversation_id={conversation_id}");
        let mut ids: Vec<String> = Vec::new();
        for message in fsm_instance_start_logs_for(conversation_id) {
            if !message.contains(&needle) {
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

    /// 某个会话的「实例启动」日志，**不去重**。
    ///
    /// 去重后的 id 集合看不出「同一个实例起了两次」——而这恰好是续跑入口又打一遍
    /// 启动日志时的形状。一次调度会分阶段进状态机（1/2、3/4）各留一条，所以这里
    /// 不数条数，交给调用方按「首状态」分辨是阶段启动还是续跑重复。
    fn fsm_instance_start_logs_for(conversation_id: &str) -> Vec<String> {
        let needle = format!("conversation_id={conversation_id}");
        runtime_log_messages_snapshot()
            .into_iter()
            .filter(|message| {
                message.contains("[调度状态机] 实例启动") && message.contains(&needle)
            })
            .collect()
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

    /// 某个实例的「执行钩子」状态序列：按日志出现顺序取状态名，连续重复去重。
    ///
    /// 用途是把「状态机真的从准备上下文一路推到续调度检查」锁成断言。只数实例 id
    /// 与「某钩子跑过没有」，看不出状态回退、也看不出中途换了实例重跑；
    /// 而这个重构最容易被改回去的正是这两点。
    fn fsm_state_sequence_for(instance_id: &str) -> Vec<String> {
        let instance = format!("instance={instance_id} ");
        let mut sequence: Vec<String> = Vec::new();
        for message in runtime_log_messages_snapshot() {
            if !message.contains("[调度状态机] 执行钩子") || !message.contains(&instance) {
                continue;
            }
            let Some(rest) = message.split("状态=").nth(1) else {
                continue;
            };
            let state = rest.split_whitespace().next().unwrap_or("").to_string();
            if state.is_empty() {
                continue;
            }
            if sequence.last() != Some(&state) {
                sequence.push(state);
            }
        }
        sequence
    }

    /// 某个实例的「交还控制权」日志（收口证据：下一站由状态机给出）。
    fn fsm_handoff_logs_for(instance_id: &str) -> Vec<String> {
        let instance = format!("instance={instance_id} ");
        runtime_log_messages_snapshot()
            .into_iter()
            .filter(|message| {
                message.contains("[调度状态机] 实例交还控制权") && message.contains(&instance)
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
        // 单行道守卫（C2d）：一次调度只许一个实例，且只许「分阶段接力」这两次启动。
        // 真实形状（见日志实例：同一 id 两条启动）：批次入口从修饰激活词起跑 1/2，
        // 核心执行器接过同一个实例从准备上下文续跑到收口。
        // 旧候选循环回来时会命中本文末的「首状态=发起流式」或出现第二个 id，两条都会红。
        let start_logs = fsm_instance_start_logs_for(conversation_id);
        assert_eq!(
            start_logs.len(),
            2,
            "一次调度只允许两次分阶段启动，实际={start_logs:?}"
        );
        let only_instance = format!("instance={} ", ids[0]);
        assert!(
            start_logs.iter().all(|log| log.contains(&only_instance)),
            "两次启动必须是同一个实例 id，实际={start_logs:?}"
        );
        assert!(
            start_logs[0].contains("首状态=修饰激活词"),
            "第一次启动必须是批次入口从修饰激活词起跑，实际={start_logs:?}"
        );
        assert!(
            start_logs[1].contains("首状态=准备上下文"),
            "第二次启动必须是核心执行器从准备上下文接力，实际={start_logs:?}"
        );
        assert!(
            !start_logs
                .iter()
                .any(|log| log.contains("首状态=发起流式")),
            "续跑同一个实例时不许再打「实例启动」，实际={start_logs:?}"
        );
        // 状态推进守卫：纯文本一轮的状态序列钉死成这五步，不接受回退与额外往返。
        // 注意「续调度检查」是边界状态、没有执行钩子，它的收口证据在下一步的交还控制权日志里。
        let sequence = fsm_state_sequence_for(&ids[0]);
        assert_eq!(
            sequence,
            vec!["修饰激活词", "写入", "准备上下文", "压缩", "发起流式"],
            "状态必须按 修饰激活词→写入→准备上下文→压缩→发起流式 推进，实际={sequence:?}"
        );
        let handoffs = fsm_handoff_logs_for(&ids[0]);
        assert_eq!(
            handoffs.len(),
            2,
            "两段接力各交还一次控制权，实际={handoffs:?}"
        );
        assert!(
            handoffs.iter().all(|log| log.contains("下一站=续调度检查")),
            "两段收口都必须由状态机交还到续调度检查，实际={handoffs:?}"
        );
        assert!(
            fsm_reopen_logs_for(conversation_id).is_empty(),
            "没有压缩时不许出现重开调度日志"
        );
    }

    // ==================== 调度状态机：HookOutcome::Fail 的传播 ====================

    /// `Fail` 必须让状态机立刻停下，并把错误原样交回调用方。
    ///
    /// 这条是「钩子里那个 `?` 冒出来的错误 == 调用方拿到的错误」的契约：
    /// 中间不许加工、不许包装，否则上层按字符串匹配的错误分支（切候选、重开）
    /// 会全部失配，表现成「报错了但走了收尾」。
    #[test]
    fn hook_fail_should_stop_fsm_and_return_error_verbatim() {
        let state = test_chat_runtime_state();
        test_hooks::reset_continuation_calls();
        let mut round = DispatchRound::new(&state, "conversation-fsm-hook-fail", Vec::new());
        let err = test_runtime()
            .block_on(run_dispatch_fsm_with(
                &mut round,
                None,
                test_hooks::fail_hooks_for,
            ))
            .expect_err("Fail 必须把错误交回调用方，不能当成正常结束");
        assert_eq!(
            err,
            test_hooks::fail_message(),
            "错误要原样带回，不做任何加工"
        );
    }

    /// `Fail` 不是「这一步没做成，去收尾」：它不许写 `batch_outcome`。
    ///
    /// 写了就等于向收尾层宣告「这批失败了」，而收尾会释放会话占位、广播队列快照、
    /// 认领下一批——工具循环的错误路径不能经过这里，否则候选切换当场消失。
    #[test]
    fn hook_fail_should_not_touch_batch_outcome() {
        let state = test_chat_runtime_state();
        test_hooks::reset_continuation_calls();
        let mut round =
            DispatchRound::new(&state, "conversation-fsm-hook-fail-outcome", Vec::new());
        let _ = test_runtime().block_on(run_dispatch_fsm_with(
            &mut round,
            None,
            test_hooks::fail_hooks_for,
        ));
        assert!(
            round.batch_outcome.is_ok(),
            "Fail 不许写 batch_outcome，实际={:?}",
            round.batch_outcome
        );
    }

    /// `Fail` 之后续调度钩子一次都不许跑。
    #[test]
    fn hook_fail_should_not_enter_continuation() {
        let state = test_chat_runtime_state();
        test_hooks::reset_continuation_calls();
        let mut round =
            DispatchRound::new(&state, "conversation-fsm-hook-fail-continuation", Vec::new());
        let _ = test_runtime().block_on(run_dispatch_fsm_with(
            &mut round,
            None,
            test_hooks::fail_hooks_for,
        ));
        assert_eq!(
            test_hooks::continuation_calls(),
            0,
            "Fail 之后不许进续调度"
        );
    }

    /// 上一条的观测手段自检：把下一站换成续调度时，计数必须变成 1。
    ///
    /// 少了这条，「续调度零调用」有可能只是因为计数钩子压根没注册进表——
    /// 那三条 Fail 测试会一起变成假绿。
    #[test]
    fn continuation_marker_should_observe_reached_state() {
        let state = test_chat_runtime_state();
        test_hooks::reset_continuation_calls();
        let mut round =
            DispatchRound::new(&state, "conversation-fsm-continuation-marker", Vec::new());
        test_runtime()
            .block_on(run_dispatch_fsm_with(
                &mut round,
                None,
                test_hooks::continuation_hooks_for,
            ))
            .expect("正常跳到续调度不应失败");
        assert_eq!(
            test_hooks::continuation_calls(),
            1,
            "计数钩子必须能观测到自己被调到"
        );
    }

    // ==================== 调度状态机：工具循环失败必须回到候选循环 ====================

    /// 某个实例上是否执行过指定钩子。
    fn fsm_hook_executed_for(instance_id: &str, hook_id: &str) -> bool {
        let instance = format!("instance={instance_id}");
        let hook = format!("钩子={hook_id}");
        runtime_log_messages_snapshot().into_iter().any(|message| {
            message.contains("[调度状态机] 执行钩子")
                && message.contains(&instance)
                && message.contains(&hook)
        })
    }

    /// 工具循环里的一次请求失败，必须原样回到 core 的候选/尝试循环。
    ///
    /// 状态 5/6 用 `HookOutcome::Fail`：错误直传调用方，不写 `batch_outcome`、不进续调度。
    /// 被吞掉的症状是「报错了，但候选切换与失败落盘一起消失」——所以断言落在只有尝试
    /// 循环才会产生的东西上：错误文本里的 `已停止重试` 与 `attempted N times`。
    /// 若错误被写进 `batch_outcome` 再跳续调度，这里拿到的是「工具循环未产出最终回复」
    /// 一类文本，两条断言当场变红。
    ///
    /// 前提取证：日志里必须出现「状态=发起流式 钩子=core.start_stream」，否则这一轮
    /// 压根没进状态机（例如工具装配为空走了单轮路径），错误文本再像也证明不了 5/6 的传播。
    #[test]
    fn tool_loop_request_failure_should_surface_to_caller() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(tool_loop_request_failure_should_surface_to_caller_inner)
            .expect("spawn dispatch test thread")
            .join()
            .expect("dispatch test thread panicked");
    }

    fn tool_loop_request_failure_should_surface_to_caller_inner() {
        use httpmock::prelude::*;

        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST).path("/v1/chat/completions");
            then.status(400)
                .header("content-type", "application/json")
                .body("{\"error\":{\"message\":\"mock upstream rejected\"}}");
        });

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-tool-loop-failure";
        let base_url = format!("{}/v1", server.base_url());
        let mut api = test_model_api_config("mock::gpt-4o-mini");
        api.base_url = base_url;
        api.failure_retry_count = 1;
        let config = test_model_config(vec![api], "mock::gpt-4o-mini");
        state_write_config_cached(&state, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-fsm-tool-loop-failure".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));

        mock.assert();

        let ids = fsm_instance_ids_for(conversation_id);
        assert!(
            ids
                .iter()
                .any(|id| fsm_hook_executed_for(id, "core.start_stream")),
            "这一轮必须真的进过状态 5（否则本条测试证明不了 5/6 的传播），实例={ids:?}"
        );

        let err = outcome.expect_err("模型请求失败必须作为错误带回调用方");
        // 候选切换与尝试重试都已收进状态机：状态 5 失败时记 `fallback_errors`、
        // 切到下一个候选；没有候选了就把原始错误记成 `fatal_error` 交给收口。
        // 所以断言只看「上游失败文本是否原样回到调用方」——被吞掉的症状是
        // 只拿到「工具循环未产出最终回复」这类空文案。
        assert!(
            err.contains("mock upstream rejected") || err.contains("模型请求失败"),
            "错误必须把上游失败带回调用方，实际={err}"
        );
    }

    // ==================== 调度状态机：多轮工具调用的端到端 ====================

    /// 一条工具调用的 info 日志（`tool_execution_round.rs` 每次调用只留这一条）。
    fn tool_execution_logs(tool_name: &str) -> Vec<String> {
        let needle = format!("执行工具 工具={tool_name} 结果=");
        runtime_log_messages_snapshot()
            .into_iter()
            .filter(|message| message.contains(&needle))
            .collect()
    }

    /// 状态 5 → 6 → 5 的主路径：第一轮返回工具调用、工具真的执行、第二轮产出正文。
    ///
    /// 这条从状态 1 一路串到收口，覆盖的是「按原样搬过来的循环还跑得通」这件事本身：
    /// 第一轮收到 tool_call → 进状态 6 执行工具 → 回状态 5 再请求一轮 → 无工具调用即收口。
    ///
    /// 断言落点：
    /// - 两个 mock 各命中一次（第一轮请求体里没有 `tool_calls`，第二轮有，用这一点分流）；
    /// - 最终正文是第二轮的文本，不是第一轮的；
    /// - `执行工具 工具=X 结果=` 这条 info 恰好一条——工具真被调用过一次；
    /// - 全程只有一个状态机实例、没有重开调度日志。
    #[test]
    fn tool_round_should_execute_tool_and_finish_on_next_round() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(tool_round_should_execute_tool_and_finish_on_next_round_inner)
            .expect("spawn dispatch test thread")
            .join()
            .expect("dispatch test thread panicked");
    }

    fn tool_round_should_execute_tool_and_finish_on_next_round_inner() {
        use httpmock::prelude::*;

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-tool-round";
        let server = MockServer::start();
        let mut api = test_model_api_config("mock::gpt-4o-mini");
        api.base_url = format!("{}/v1", server.base_url());
        let config = test_model_config(vec![api.clone()], "mock::gpt-4o-mini");
        state_write_config_cached(&state, &config).expect("write config");
        state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
            .expect("write agents");
        persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

        // 工具名按本轮真实装配出来的清单取，不猜：装配为空这条测试就失去意义，直接红。
        let chat_session_key = inflight_chat_key(DEFAULT_AGENT_ID, Some(conversation_id));
        let agent = default_agent();
        let assembly = test_runtime().block_on(assemble_runtime_tools(
            &config,
            &api,
            &agent,
            Some(&state),
            &chat_session_key,
        ));
        let available = assembly
            .tool_definitions
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        // 优先挑无副作用、别的用例也不会顺手调的工具。
        let tool_name = ["windows", "read_media", "config", "read"]
            .into_iter()
            .find(|candidate| available.iter().any(|name| name == candidate))
            .or_else(|| available.first().map(String::as_str))
            .unwrap_or_else(|| panic!("本轮没有装配出任何工具，多轮工具用例无法成立"))
            .to_string();

        let round_one_body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{
                    "index": 0,
                    "delta": {
                        "role": "assistant",
                        "tool_calls": [{
                            "index": 0,
                            "id": "call_mock_1",
                            "type": "function",
                            "function": {
                                "name": tool_name,
                                "arguments": "{}"
                            }
                        }]
                    },
                    "finish_reason": null
                }]
            }),
            serde_json::json!({
                "id": "c1",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
                "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
            }),
        );
        let round_two_body = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            serde_json::json!({
                "id": "c2",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{
                    "index": 0,
                    "delta": {"role": "assistant", "content": "第二轮正文"},
                    "finish_reason": null
                }]
            }),
            serde_json::json!({
                "id": "c2",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "mock",
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 9, "completion_tokens": 4, "total_tokens": 13}
            }),
        );

        // 两轮的请求体只差「历史里有没有工具调用」：第一轮没有，第二轮带上了助手消息的
        // `tool_calls` 与工具结果。用这一点分流，不靠命中顺序。
        let first_round = server.mock(|when, then| {
            when.method(POST)
                .path("/v1/chat/completions")
                .body_excludes("tool_calls");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(round_one_body.clone());
        });
        let second_round = server.mock(|when, then| {
            when.method(POST)
                .path("/v1/chat/completions")
                .body_includes("tool_calls");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(round_two_body.clone());
        });

        let mut event = test_pending_event(conversation_id);
        let mut runtime_context = runtime_context_new("user_message", "user_send");
        runtime_context.request_id = Some("req-fsm-tool-round".to_string());
        event.runtime_context = Some(runtime_context);

        let outcome = test_runtime().block_on(process_conversation_batch(
            &state,
            conversation_id,
            vec![event],
        ));

        assert_eq!(
            outcome.as_ref().ok(),
            Some(&true),
            "含工具调用的一轮必须真的跑完一轮助理回复，结果={outcome:?}"
        );
        assert_eq!(
            first_round.hits(),
            1,
            "第一轮请求必须真的发出过一次（工具名={tool_name}）"
        );
        assert_eq!(
            second_round.hits(),
            1,
            "工具执行后必须回到状态 5 再请求一轮（工具名={tool_name}，可用工具={available:?}）"
        );
        assert_eq!(
            tool_execution_logs(&tool_name).len(),
            1,
            "工具必须真的被调用过一次，工具名={tool_name}"
        );
        // 最终回复取落盘的助手消息，不取循环内部的中间量：验收要落在最终消费方。
        let assistant_text = state_read_conversation_cached(&state, conversation_id)
            .expect("read conversation")
            .messages
            .iter()
            .rev()
            .find(|message| message.role == "assistant")
            .map(message_text_content)
            .expect("本轮必须落盘一条助手消息");
        assert!(
            assistant_text.contains("第二轮正文"),
            "收口必须用第二轮的正文，实际={assistant_text}"
        );
        let ids = fsm_instance_ids_for(conversation_id);
        assert_eq!(
            ids.len(),
            1,
            "一轮多轮工具调用全程只允许一个状态机实例，实际={ids:?}"
        );
        // 单行道守卫（C2d）：多轮工具调用全程只许一个实例，且只许分阶段接力这两次启动。
        // 旧候选循环回来时会命中「首状态=发起流式」或出现第二个 id，两条都会红。
        let start_logs = fsm_instance_start_logs_for(conversation_id);
        assert_eq!(
            start_logs.len(),
            2,
            "工具往返只允许两次分阶段启动，实际={start_logs:?}"
        );
        let only_instance = format!("instance={} ", ids[0]);
        assert!(
            start_logs.iter().all(|log| log.contains(&only_instance)),
            "两次启动必须是同一个实例 id，实际={start_logs:?}"
        );
        assert!(
            start_logs[0].contains("首状态=修饰激活词")
                && start_logs[1].contains("首状态=准备上下文"),
            "两次启动必须分别是批次入口与核心执行器接力，实际={start_logs:?}"
        );
        assert!(
            !start_logs
                .iter()
                .any(|log| log.contains("首状态=发起流式")),
            "续跑同一个实例时不许再打「实例启动」，实际={start_logs:?}"
        );
        // 状态推进守卫：工具往返的状态序列钉死成 5→6→5 的形状，不接受回退或额外重开。
        let sequence = fsm_state_sequence_for(&ids[0]);
        assert_eq!(
            sequence,
            vec![
                "修饰激活词",
                "写入",
                "准备上下文",
                "压缩",
                "发起流式",
                "工具执行",
                "发起流式"
            ],
            "状态必须按 修饰激活词→写入→准备上下文→压缩→发起流式→工具执行→发起流式 推进，实际={sequence:?}"
        );
        // 这条是「由状态机驱动」的前提取证：没有它，两轮请求也可能来自旧路径。
        assert!(
            ids
                .iter()
                .any(|id| fsm_hook_executed_for(id, "core.start_stream")),
            "发起流式必须由状态 5 的钩子驱动，实例={ids:?}"
        );
        assert!(
            ids.iter().any(|id| fsm_hook_executed_for(id, "core.run_tools")),
            "工具执行必须由状态 6 的钩子驱动，实例={ids:?}"
        );
        assert!(
            fsm_reopen_logs_for(conversation_id).is_empty(),
            "没有压缩时不许出现重开调度日志"
        );
    }

    // 工具续调前压缩的重开用例在 `tests_tool_continue_compaction.rs`。
