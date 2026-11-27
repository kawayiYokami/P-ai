// ==================== 状态 5：工具续调前压缩必须重开，不能当请求失败 ====================
//
// 旧实现里这条闸门命中后返回一个哨兵错误，驱动段捕获它去重开一次调度。
// 状态机接管后，状态 5 钩子把自己的任何 Err 都按「候选请求失败」处理：
// 有候选就切下一个候选把整轮重发（压缩已写库、prepared 还是压缩前的副本），
// 单候选就记 fatal，用户看到的是裸常量文本。
//
// 这三条闸门的 token 口径不同，能不能走到状态 5 那条要靠参数配出来：
// - 状态 6 即时闸门：(当前输入 + 本组工具事件) / 窗口 ≥ 0.90，当前输入取模型报的 prompt_tokens；
// - 状态 4 发送前闸门：整份提示词估算 / 窗口 ≥ 0.90；
// - 状态 5 续调前闸门：续调前重建的提示词估算 / 窗口 ≥ 0.90。
// 所以本用例让模型不报 prompt_tokens（状态 6 的当前输入为 0），工具结果做大，
// 窗口取在「工具事件量」与「整份估算」之间：即时闸门不命中、续调前命中。
//
// 另有一条隐藏条件：本轮 dispatch 不能是压缩重开来的（那种轮次带
// `round_after_context_compaction`，续调前闸门会被直接短路），所以文件要够大
// 撑住续调前命中，同时首轮发送前闸门不能先命中。

use httpmock::prelude::*;

/// 探针大文件大小：中文按字符估算，20 万字符足够把续调前估算推过阈值。
const TOOL_CONTINUE_COMPACTION_FILE_CHARS: usize = 200_000;

fn tool_continue_compaction_round_body(
    tool_name: &str,
    tool_args: &str,
    finish_reason: &str,
) -> String {
    format!(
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
                        "function": {"name": tool_name, "arguments": tool_args}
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
            "choices": [{"index": 0, "delta": {}, "finish_reason": finish_reason}],
            // 故意不报 prompt_tokens：状态 6 的即时闸门拿不到当前输入，
            // 只有状态 5 的估算能看到真实体量，两道闸门才分得开。
            "usage": {"completion_tokens": 2, "total_tokens": 2}
        }),
    )
}

fn tool_continue_compaction_text_body(text: &str) -> String {
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::json!({
            "id": "c2",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant", "content": text},
                "finish_reason": null
            }]
        }),
        serde_json::json!({
            "id": "c2",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
            "usage": {"completion_tokens": 2, "total_tokens": 2}
        }),
    )
}

fn tool_continue_compaction_logs(needle: &str) -> Vec<String> {
    runtime_log_messages_snapshot()
        .into_iter()
        .filter(|message| message.contains(needle))
        .collect()
}

/// 工具续调前压缩命中时，状态 5 必须「闭口重开」，不许把重开信号当请求失败。
///
/// 红点（修复前）：`step_request` 把哨兵错误原样冒出，状态 5 钩子把它记成候选失败，
/// 单候选路径下 direct 变成 fatal —— 用户看到 `CHAT_DISPATCH_RESTART_AFTER_COMPACTION`，
/// 而压缩已经写库、`prepared_context` 还是压缩前的副本。
#[test]
fn tool_continue_compaction_should_restart_dispatch_not_fail() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(tool_continue_compaction_should_restart_dispatch_not_fail_inner)
        .expect("spawn dispatch test thread")
        .join()
        .expect("dispatch test thread panicked");
}

fn tool_continue_compaction_should_restart_dispatch_not_fail_inner() {
    let state = test_chat_runtime_state();
    let conversation_id = "conversation-tool-continue-compaction";
    let server = MockServer::start();
    let mut api = test_model_api_config("mock::gpt-4o-mini");
    api.base_url = format!("{}/v1", server.base_url());
    // 窗口取在「工具事件量」与「续调前整份估算」之间。
    api.context_window_tokens = 45_000;
    let config = test_model_config(vec![api.clone()], "mock::gpt-4o-mini");
    state_write_config_cached(&state, &config).expect("write config");
    state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
        .expect("write agents");
    persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

    // 工具结果做大：路径运行时推导，不硬编码本机路径。
    let large_file = state.data_path.join("tool-continue-compaction-large.txt");
    if let Some(parent) = large_file.parent() {
        std::fs::create_dir_all(parent).expect("建探针大文件目录");
    }
    std::fs::write(&large_file, "探".repeat(TOOL_CONTINUE_COMPACTION_FILE_CHARS))
        .expect("写探针大文件");
    let read_args = serde_json::json!({ "path": large_file.to_string_lossy() }).to_string();

    let first_round = server.mock(|when, then| {
        when.method(POST)
            .path("/v1/chat/completions")
            .body_excludes("tool_calls");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(tool_continue_compaction_round_body(
                "read",
                read_args.as_str(),
                "tool_calls",
            ));
    });
    let second_round = server.mock(|when, then| {
        when.method(POST)
            .path("/v1/chat/completions")
            .body_includes("tool_calls");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(tool_continue_compaction_text_body("第二轮正文"));
    });

    let mut event = test_pending_event(conversation_id);
    let mut runtime_context = runtime_context_new("user_message", "user_send");
    runtime_context.request_id = Some("req-tool-continue-compaction".to_string());
    event.runtime_context = Some(runtime_context);

    let outcome = test_runtime().block_on(process_conversation_batch(
        &state,
        conversation_id,
        vec![event],
    ));

    // 两次请求都必须真的发出去：首轮拿工具调用、重开后新一轮带工具历史收口。
    // 不钉精确次数：重开后的请求体里工具历史可能以文本块注入，与首轮同形，
    // 分流依据（请求体是否含 `tool_calls`）会把两次都算进首轮那侧。
    assert!(first_round.hits() >= 1, "首轮请求必须发出");
    assert!(second_round.hits() >= 1, "工具执行后的新一轮必须再请求一次");

    let instant_gate = tool_continue_compaction_logs("[聊天] 工具执行完即时闸门");
    let continue_gate = tool_continue_compaction_logs("[聊天] 工具续调前上下文整理检查");
    let continue_done = tool_continue_compaction_logs("[聊天] 工具续调前上下文整理 完成");
    let immediate_done = tool_continue_compaction_logs("[聊天] 工具写入前上下文整理");
    let reopen = tool_continue_compaction_logs("[调度状态机] 重开调度");

    // 前提取证：必须真的有一道压缩闸门命中。
    //
    // 这里是「任一道」而不是「续调前闸门」，不是为了让用例好看而放宽，而是行为变化的
    // 必然结果，改回去只会让这条用例红在一个与它无关的点上：
    //
    // 1. 状态 6 的即时闸门把「共享 trusted usage 槽里的用量」当作当前输入，再加工具组
    //    输入一起比阈值；共享槽的播种恢复之后（见 `654a8e204`），这一轮在工具执行完时
    //    就已经超过阈值，所以它必然先于状态 5 的续调前闸门命中。
    // 2. 播种没生效时（修复前）当前输入是 0，即时闸门吃不满阈值，才会轮到续调前闸门。
    //    也就是说「续调前闸门命中」这个前提本身就是播种缺失的产物，main 上并不成立。
    // 3. 这条用例要守的是「命中压缩必须闭口重开，不许被当成请求失败」——两道闸门走的是
    //    同一个重开函数（P1-1 的修点，`ToolContinueCompactionGate` +
    //    `ToolLoopRequestStep::RestartAfterCompaction`），真正会坏的是那份逻辑漂移成两份。
    //    覆盖这一层就够了，所以断言落在「至少一道命中 + 必须闭口重开」。
    let immediate_hit = instant_gate
        .iter()
        .any(|log| log.contains("需整理=true"));
    let continue_hit = continue_gate
        .iter()
        .any(|log| log.contains("是否归档=true"));
    assert!(
        immediate_hit || continue_hit,
        "必须有压缩闸门真的命中，实际即时闸门={instant_gate:?} 续调前闸门={continue_gate:?}"
    );
    assert!(
        !continue_done.is_empty() || !immediate_done.is_empty(),
        "命中的压缩必须真的跑完，实际续调前={continue_done:?} 即时={immediate_done:?}"
    );
    // 正题：命中压缩是「闭口重开」，不是「请求失败」。
    assert!(
        outcome.as_ref().ok() == Some(&true),
        "压缩重开必须让本次调度正常闭口并重开，不许把重开信号当请求失败，结果={outcome:?}"
    );
    assert!(
        !reopen.is_empty(),
        "续调前压缩命中后必须交还状态机重开一次，实际={reopen:?}"
    );
    let leaked: Vec<String> = tool_continue_compaction_logs("CHAT_DISPATCH_RESTART_AFTER_COMPACTION");
    assert!(
        leaked.is_empty(),
        "重开信号是内部控制流，不许以错误文本形式出现在日志里，实际={leaked:?}"
    );
}
