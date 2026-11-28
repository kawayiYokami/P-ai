// ==================== 空回复 / 只有思维链的回复不许当成功收口 ====================
//
// 旧实现用 `model_reply_content_state` 把 `Empty` 与 `ReasoningOnly` 判成失败：
// 给明确文案、记候选失败，绝不落盘一条空助手消息。状态机接管后状态 5 的完成分支
// 无条件按成功收口，于是模型只吐思维链时用户会看到一条空白回复。

use httpmock::prelude::*;

/// 只有思维链、没有正文的一轮。
fn reasoning_only_stream_body() -> String {
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::json!({
            "id": "c1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant", "reasoning_content": "我在想，但没打算说"},
                "finish_reason": null
            }]
        }),
        serde_json::json!({
            "id": "c1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
        }),
    )
}

/// 完全没有正文的一轮。
fn empty_stream_body() -> String {
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::json!({
            "id": "c1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant"},
                "finish_reason": null
            }]
        }),
        serde_json::json!({
            "id": "c1",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "mock",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
        }),
    )
}

fn run_empty_reply_round(conversation_id: &str, body: String) -> Result<bool, String> {
    let state = test_chat_runtime_state();
    let server = MockServer::start();
    let mut api = test_model_api_config("mock::gpt-4o-mini");
    api.base_url = format!("{}/v1", server.base_url());
    let config = test_model_config(vec![api.clone()], "mock::gpt-4o-mini");
    state_write_config_cached(&state, &config).expect("write config");
    state_write_agents_cached(&state, &[default_agent(), default_user_persona()])
        .expect("write agents");
    persist_session_with_model(&state, conversation_id, "chat", "mock::gpt-4o-mini");

    let mock = server.mock(|when, then| {
        when.method(POST).path("/v1/chat/completions");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(body);
    });

    let mut event = test_pending_event(conversation_id);
    let mut runtime_context = runtime_context_new("user_message", "user_send");
    runtime_context.request_id = Some(format!("req-{conversation_id}"));
    event.runtime_context = Some(runtime_context);

    let outcome = test_runtime().block_on(process_conversation_batch(
        &state,
        conversation_id,
        vec![event],
    ));
    // 前提：请求真的发出去了，否则「没有空回复落盘」什么也证明不了。
    assert!(mock.hits() >= 1, "模型请求必须真的发出过");

    let messages = state_read_conversation_cached(&state, conversation_id)
        .expect("read conversation")
        .messages;
    // 空壳（流式开始时创建的占位 assistant）留着是既有行为：失败轮次不回收占位，
    // 所以「有没有占位消息」不能当判据。判据是这一轮有没有被当成成功收口：
    // 落盘时被标记 streamFinalCommitted，就说明它被当成了最终回复。
    let committed: Vec<String> = messages
        .iter()
        .filter(|message| message.role == "assistant")
        .filter(|message| {
            message
                .provider_meta
                .as_ref()
                .and_then(|meta| meta.get("streamFinalCommitted"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
        })
        .map(|message| message.id.clone())
        .collect();
    assert!(
        committed.is_empty(),
        "空回复 / 只有思维链的回复不许按成功收口落盘，已收口消息={committed:?} 全部消息={messages:?}"
    );
    outcome
}

/// 只有思维链的回复必须被判失败并给出明确文案，不许当成功收口。
#[test]
fn reasoning_only_reply_should_fail_the_round() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let outcome =
                run_empty_reply_round("conversation-empty-reasoning-only", reasoning_only_stream_body());
            let err = match outcome {
                Ok(flag) => panic!("只有思维链的回复不许当成功收口，实际 Ok({flag})"),
                Err(err) => err,
            };
            assert!(
                err.contains("思维链") || err.contains("推理"),
                "失败文案必须说清「只返回了思维链」，实际={err}"
            );
        })
        .expect("spawn dispatch test thread")
        .join()
        .expect("dispatch test thread panicked");
}

/// 完全空回复同理。
#[test]
fn empty_reply_should_fail_the_round() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let outcome = run_empty_reply_round("conversation-empty-empty", empty_stream_body());
            let err = match outcome {
                Ok(flag) => panic!("空回复不许当成功收口，实际 Ok({flag})"),
                Err(err) => err,
            };
            assert!(
                err.contains("空") || err.contains("没有正文"),
                "失败文案必须说清「模型返回空内容」，实际={err}"
            );
        })
        .expect("spawn dispatch test thread")
        .join()
        .expect("dispatch test thread panicked");
}
