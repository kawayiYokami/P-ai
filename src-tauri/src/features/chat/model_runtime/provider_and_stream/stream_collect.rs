fn send_reasoning_delta_event(
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    reasoning: &str,
) {
    if reasoning.is_empty() {
        return;
    }
    let _ = on_delta.send(AssistantDeltaEvent {
        delta: reasoning.to_string(),
        kind: Some("activity_reasoning_delta".to_string()),
        request_id: None,
        activation_id: None,
        phase_id: None,
        reason: None,
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: None,
        stream_cache: None,
    });
}

fn join_model_text_blocks<'a, I>(texts: I) -> String
where
    I: IntoIterator<Item = &'a str>,
{
    let mut joined = Vec::<String>::new();
    let mut previous: Option<String> = None;
    for text in texts {
        if text.is_empty() {
            continue;
        }
        if previous.as_deref() == Some(text) {
            continue;
        }
        joined.push(text.to_string());
        previous = Some(text.to_string());
    }
    joined.join("\n")
}

#[cfg(test)]
async fn collect_streaming_model_reply_genai<S>(
    stream: S,
    on_delta: Option<&tauri::ipc::Channel<AssistantDeltaEvent>>,
    app_state: Option<&AppState>,
    usage_conversation_id: Option<&str>,
    usage_provider_key: Option<&str>,
    usage_model_name: Option<&str>,
    stream_guard: Option<&StreamFailureGuard>,
    // 零 delta 门禁的上报口：只要向 on_delta 推送过任何事件（含空文本块）就置 true。
    // collect 复用方（provider_calls 的流式入口）把它透给 retry_request_once。
    pushed_any: &mut bool,
) -> Result<ModelReply, String>
where
    S: futures_util::Stream<Item = Result<genai::chat::ChatStreamEvent, genai::Error>> + Unpin,
{
    collect_chat_stream_redacted(
        stream, None, on_delta, app_state, usage_conversation_id, usage_provider_key,
        usage_model_name, stream_guard, pushed_any,
    ).await
}

async fn collect_chat_stream_redacted<S>(
    mut stream: S,
    mut redaction: Option<pai_redaction::Session>,
    on_delta: Option<&tauri::ipc::Channel<AssistantDeltaEvent>>,
    app_state: Option<&AppState>,
    usage_conversation_id: Option<&str>,
    usage_provider_key: Option<&str>,
    usage_model_name: Option<&str>,
    stream_guard: Option<&StreamFailureGuard>,
    // 零 delta 门禁的上报口：只要向 on_delta 推送过任何事件（含空文本块）就置 true。
    // collect 复用方（provider_calls 的流式入口）把它透给 retry_request_once。
    pushed_any: &mut bool,
) -> Result<ModelReply, String>
where
    S: futures_util::Stream<Item = Result<genai::chat::ChatStreamEvent, genai::Error>> + Unpin,
{
    let mut received_text = false;
    let mut assistant_text = String::new();
    let mut activity_reasoning_text = String::new();
    let mut trusted_input_tokens: Option<u64> = None;
    let mut usage = None;
    let mut assistant_provider_meta = None::<Value>;
    let batcher = on_delta.map(DeltaBatcher::new);
    // 这一轮是否已被要求停止。命中就按「流已结束」处理：已收到的增量就是本轮正文，
    // 继续往下走，不抛错、不取消。
    //
    // 判据是待停列表里的调度号：按本轮会话取自己用过的号（取不到就当这一轮不会被打断）。
    let stop_request_ids = match (app_state, usage_conversation_id) {
        (Some(state), Some(conversation_id)) => {
            inflight_round_request_ids_by_conversation(state, conversation_id)
        }
        _ => Vec::new(),
    };
    let stop_check_conversation_id = app_state
        .and(usage_conversation_id)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    loop {
        // 模型停顿时分片的增量不能一直卡在缓冲里：等下一个分片超时就先发出去。
        let chunk = match tokio::time::timeout(DELTA_FLUSH_WINDOW, stream.next()).await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(_) => {
                if let Some(batcher) = batcher.as_ref() {
                    batcher.flush();
                }
                continue;
            }
        };
        if let (Some(state), Some(conversation_id)) = (app_state, stop_check_conversation_id) {
            if round_stop_requested(state, &stop_request_ids) {
                runtime_log_info(format!(
                    "[聊天] 流式读到本轮被点名，按流结束处理 会话={}",
                    conversation_id
                ));
                break;
            }
        }
        match chunk {
            Ok(genai::chat::ChatStreamEvent::Start) => {}
            Ok(genai::chat::ChatStreamEvent::Heartbeat) => {}
            Ok(genai::chat::ChatStreamEvent::Chunk(mut text)) => {
                received_text |= !text.content.is_empty();
                if let Some(session) = &mut redaction {
                    text.content = session.push(&text.content);
                    if text.content.is_empty() {
                        continue;
                    }
                }
                assistant_text.push_str(&text.content);
                if let Some(batcher) = batcher.as_ref() {
                    // 文本块不过滤空内容：只要推过就算推过（零 delta 门禁看推送动作本身）。
                    *pushed_any = true;
                    batcher.push(text_delta_event(text.content));
                }
            }
            Ok(genai::chat::ChatStreamEvent::ReasoningChunk(reasoning)) => {
                if !reasoning.content.is_empty() {
                    activity_reasoning_text.push_str(&reasoning.content);
                    if let Some(batcher) = batcher.as_ref() {
                        *pushed_any = true;
                        push_reasoning_delta_event(batcher, &reasoning.content);
                    }
                }
            }
            Ok(genai::chat::ChatStreamEvent::ThoughtSignatureChunk(_)) => {}
            Ok(genai::chat::ChatStreamEvent::ToolCallChunk(_)) => {}
            Ok(genai::chat::ChatStreamEvent::End(end)) => {
                if !received_text && assistant_text.is_empty() {
                    if let Some(captured_texts) = end
                        .captured_content
                        .as_ref()
                        .map(|content| content.texts())
                        .filter(|texts| !texts.is_empty())
                    {
                        let joined = restore_chat_text(&redaction, join_model_text_blocks(captured_texts));
                        assistant_text = joined.clone();
                        if let Some(batcher) = batcher.as_ref() {
                            *pushed_any = true;
                            batcher.push(text_delta_event(joined));
                        }
                    }
                }
                if activity_reasoning_text.is_empty() {
                    if let Some(captured_reasoning) = end
                        .captured_reasoning_content
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        activity_reasoning_text = captured_reasoning.to_string();
                        if let Some(batcher) = batcher.as_ref() {
                            *pushed_any = true;
                            push_reasoning_delta_event(batcher, captured_reasoning);
                        }
                    }
                }
                trusted_input_tokens = end
                    .captured_usage
                    .as_ref()
                    .and_then(|usage| usage.prompt_tokens)
                    .and_then(|value| u64::try_from(value).ok())
                    .filter(|value| *value > 0);
                usage = end.captured_usage.as_ref().and_then(genai_usage_to_log_value);
                assistant_provider_meta =
                    genai_response_id_provider_meta(end.captured_response_id.as_deref());
                if let Some(usage) = usage.as_ref() {
                    add_provider_usage_delta_to_conversation(
                        app_state,
                        usage_conversation_id,
                        usage_provider_key,
                        usage_model_name,
                        usage,
                    );
                }
            }
            Err(err) => {
                if let Some(guard) = stream_guard {
                    guard.note_stream_error(&err);
                }
                // 传输中断 / 块解析失败多半是供应商不规范：当作流正常结束，
                // 已收到的增量照常保留，只留 warning；空回复会由既有重试接住。
                if is_stream_anomaly(&err) {
                    runtime_log_warn(format!(
                        "[聊天] 流式异常，按正常结束收口 任务=stream_collect 已收正文长度={} 原因={}",
                        assistant_text.len(),
                        err
                    ));
                    break;
                }
                runtime_log_error(format!(
                    "[聊天] GenAI 流式收集失败 原因={}",
                    err
                ));
                return Err(format!("GenAI 流式收集失败：{:?}", err));
            }
        }
    }
    if let Some(session) = &mut redaction {
        let tail = session.finish();
        if !tail.is_empty() {
            assistant_text.push_str(&tail);
            if let Some(batcher) = &batcher {
                *pushed_any = true;
                batcher.push(text_delta_event(tail));
            }
        }
    }
    if let Some(batcher) = batcher.as_ref() {
        batcher.flush();
    }
    Ok(ModelReply {
        assistant_text: assistant_text.clone(),
        final_response_text: assistant_text,
        activity_reasoning_text,
        assistant_provider_meta,
        tool_history_events: Vec::new(),
        suppress_assistant_message: false,
        trusted_input_tokens,
        usage,
    })
}

#[cfg(test)]
mod stream_collect_tests {
    use super::*;

    /// 流式阶段也必须能被结束：慢流（10ms 一块）读到结束信号就按流结束处理。
    ///
    /// 钉的是「已收到的增量完整保留 + 一百毫秒内收口」，不是零毫秒——
    /// 检查点在每块之间，这是这一阶段的物理粒度。
    #[test]
    fn stop_during_stream_breaks_within_100ms() {
        use crate::tests::test_chat_runtime_state;
        use std::time::{Duration, Instant};

        let state = test_chat_runtime_state();
        let conversation_id = "conversation-stop-stream";
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime");

        runtime.block_on(async {
            let stream = futures_util::stream::unfold(0usize, |index| async move {
                // 最多推 60 块（约 600ms）：修复被摘掉时用例会在这之后收口并因超时断言变红，
                // 而不是永远挂着。
                if index >= 60 {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
                let chunk = genai::chat::ChatStreamEvent::Chunk(genai::chat::StreamChunk {
                    content: format!("第{index}块"),
                });
                Some((Ok(chunk), index + 1))
            });
            let stream = Box::pin(stream);

            // 先按真实链路登记这一轮：停止方按这一轮自己的号记进待停列表。
            let chat_key = format!("agent-a::{conversation_id}");
            register_inflight_chat_abort_handle(
                &state,
                &chat_key,
                "req-stop-stream",
                "assistant-stop-stream",
            )
            .expect("登记本轮");

            // 20ms 后按下停止：此时流已经推过一两块。
            let stopper_state = state.clone();
            let stopper_key = chat_key.clone();
            let stopper_conversation_id = conversation_id.to_string();
            let stopper = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                request_stop_inflight_chat_round(
                    &stopper_state,
                    &stopper_key,
                    &stopper_conversation_id,
                )
                .expect("request stop");
            });

            let mut pushed_any = false;
            let started = Instant::now();
            let reply = collect_streaming_model_reply_genai(
                stream,
                None,
                Some(&state),
                Some(conversation_id),
                None,
                None,
                None,
                &mut pushed_any,
            )
            .await
            .expect("打断不是错误：流式收集必须正常返回");
            let elapsed = started.elapsed();
            stopper.await.expect("stopper");

            assert!(
                elapsed < Duration::from_millis(100),
                "结束信号命中后必须立刻收口，实测 {elapsed:?}"
            );
            assert!(
                reply.assistant_text.starts_with("第0块"),
                "已收到的增量必须完整保留，实测 {:?}",
                reply.assistant_text
            );
        });
    }

    #[test]
    fn join_model_text_blocks_should_drop_consecutive_duplicate_blocks() {
        let table = "三并发，都在1秒内返回：\n\n| 工具 | 版本 |\n|---|---|\n| Node | v24.2.0 |";

        let joined = join_model_text_blocks([table, table]);

        assert_eq!(joined, table);
    }

    #[test]
    fn join_model_text_blocks_should_keep_distinct_blocks() {
        let joined = join_model_text_blocks(["第一段", "第二段"]);

        assert_eq!(joined, "第一段\n第二段");
    }

    #[tokio::test]
    async fn captured_reasoning_at_stream_end_should_emit_reasoning_delta() {
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<AssistantDeltaEvent>::new()));
        let events_for_channel = events.clone();
        let channel = tauri::ipc::Channel::new(move |body| {
            let parsed_event = match body {
                tauri::ipc::InvokeResponseBody::Json(json) => {
                    serde_json::from_str::<AssistantDeltaEvent>(&json).ok()
                }
                tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                    serde_json::from_slice::<AssistantDeltaEvent>(&bytes).ok()
                }
            };
            if let Some(event) = parsed_event {
                if let Ok(mut guard) = events_for_channel.lock() {
                    guard.push(event);
                }
            }
            Ok(())
        });
        let stream = futures_util::stream::iter(vec![Ok(genai::chat::ChatStreamEvent::End(
            genai::chat::StreamEnd {
                captured_reasoning_content: Some("先判断工具是否需要执行".to_string()),
                ..Default::default()
            },
        ))]);

        let mut pushed_any = false;
        let reply = collect_streaming_model_reply_genai(
            stream,
            Some(&channel),
            None,
            None,
            None,
            None,
            None,
            &mut pushed_any,
        )
            .await
            .expect("stream collection should succeed");

        assert_eq!(reply.activity_reasoning_text, "先判断工具是否需要执行");
        let guard = events.lock().expect("events should be readable");
        assert_eq!(guard.len(), 1);
        assert_eq!(
            guard[0].kind.as_deref(),
            Some("activity_reasoning_delta")
        );
        assert_eq!(guard[0].delta, "先判断工具是否需要执行");
    }

    /// 链路验收：多个文本块必须攒成一条事件发出去。
    ///
    /// 只测 `DeltaBatcher` 自己不够——攒批器写得再对，链路里只要有一处绕开它直接 send，
    /// 单测照样全绿，而线上仍是一条 token 一个事件。这条断的是「接进链路之后事件数真的降了」：
    /// 把 `is_batchable_delta` 强制返回 false 时它会变红，光靠 batcher 的单测不会。
    #[test]
    fn many_text_chunks_should_arrive_as_one_batched_event() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime");

        runtime.block_on(async {
            let events = std::sync::Arc::new(std::sync::Mutex::new(
                Vec::<AssistantDeltaEvent>::new(),
            ));
            let events_for_channel = events.clone();
            let channel = tauri::ipc::Channel::new(move |body| {
                let parsed_event = match body {
                    tauri::ipc::InvokeResponseBody::Json(json) => {
                        serde_json::from_str::<AssistantDeltaEvent>(&json).ok()
                    }
                    tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                        serde_json::from_slice::<AssistantDeltaEvent>(&bytes).ok()
                    }
                };
                if let Some(event) = parsed_event {
                    if let Ok(mut guard) = events_for_channel.lock() {
                        guard.push(event);
                    }
                }
                Ok(())
            });

            let expected_text: String = (0..50).map(|index| format!("块{index}")).collect();
            let mut chunks: Vec<Result<genai::chat::ChatStreamEvent, genai::Error>> =
                (0..50)
                    .map(|index| {
                        Ok(genai::chat::ChatStreamEvent::Chunk(
                            genai::chat::StreamChunk {
                                content: format!("块{index}"),
                            },
                        ))
                    })
                    .collect();
            chunks.push(Ok(genai::chat::ChatStreamEvent::End(
                genai::chat::StreamEnd::default(),
            )));

            let mut pushed_any = false;
            let reply = collect_streaming_model_reply_genai(
                futures_util::stream::iter(chunks),
                Some(&channel),
                None,
                None,
                None,
                None,
                None,
                &mut pushed_any,
            )
            .await
            .expect("stream collection should succeed");

            assert_eq!(reply.assistant_text, expected_text, "正文不许被攒批改坏");
            assert!(pushed_any, "推过事件，零 delta 门禁要放行");
            let guard = events.lock().expect("events should be readable");
            assert_eq!(
                guard.len(),
                1,
                "50 个文本块必须攒成 1 条事件，实际 {} 条",
                guard.len()
            );
            assert_eq!(guard[0].delta, expected_text, "合并后的正文要完整且有序");
        });
    }

    /// 空文本块不许在攒批里被吃掉：零 delta 门禁看的是「推过」这个动作本身。
    #[test]
    fn empty_text_chunk_should_still_count_as_pushed() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime");

        runtime.block_on(async {
            let events = std::sync::Arc::new(std::sync::Mutex::new(
                Vec::<AssistantDeltaEvent>::new(),
            ));
            let events_for_channel = events.clone();
            let channel = tauri::ipc::Channel::new(move |body| {
                let parsed_event = match body {
                    tauri::ipc::InvokeResponseBody::Json(json) => {
                        serde_json::from_str::<AssistantDeltaEvent>(&json).ok()
                    }
                    tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                        serde_json::from_slice::<AssistantDeltaEvent>(&bytes).ok()
                    }
                };
                if let Some(event) = parsed_event {
                    if let Ok(mut guard) = events_for_channel.lock() {
                        guard.push(event);
                    }
                }
                Ok(())
            });

            let chunks: Vec<Result<genai::chat::ChatStreamEvent, genai::Error>> = vec![
                Ok(genai::chat::ChatStreamEvent::Chunk(
                    genai::chat::StreamChunk {
                        content: String::new(),
                    },
                )),
                Ok(genai::chat::ChatStreamEvent::End(
                    genai::chat::StreamEnd::default(),
                )),
            ];

            let mut pushed_any = false;
            let _ = collect_streaming_model_reply_genai(
                futures_util::stream::iter(chunks),
                Some(&channel),
                None,
                None,
                None,
                None,
                None,
                &mut pushed_any,
            )
            .await
            .expect("stream collection should succeed");

            assert!(
                pushed_any,
                "空文本块也是「推过」：门禁只看动作，不看内容"
            );
        });
    }

    fn sample_model_iden() -> genai::ModelIden {
        genai::ModelIden::new(genai::adapter::AdapterKind::OpenAI, "gpt-test")
    }

    /// 流中途断流或数据块解析失败：当作流正常结束，已收到的正文必须完整保留，不能向上报错。
    #[tokio::test]
    async fn stream_anomaly_keeps_partial_text_and_returns_ok() {
        let chunks: Vec<Result<genai::chat::ChatStreamEvent, genai::Error>> = vec![
            Ok(genai::chat::ChatStreamEvent::Chunk(
                genai::chat::StreamChunk {
                    content: "已经说了一半".to_string(),
                },
            )),
            Err(genai::Error::WebStream {
                model_iden: sample_model_iden(),
                cause: "unexpected eof".to_string(),
                error: Box::new(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "unexpected eof",
                )),
            }),
        ];

        let mut pushed_any = false;
        let reply = collect_streaming_model_reply_genai(
            futures_util::stream::iter(chunks),
            None,
            None,
            None,
            None,
            None,
            None,
            &mut pushed_any,
        )
        .await
        .expect("流式异常不应再变成失败");

        assert_eq!(reply.assistant_text, "已经说了一半");
    }

    /// 非流式异常（对端在流里返回标准错误）仍按失败处理，不能被一并吞掉。
    #[tokio::test]
    async fn non_anomaly_stream_error_still_returns_err() {
        let chunks: Vec<Result<genai::chat::ChatStreamEvent, genai::Error>> = vec![Err(
            genai::Error::ChatResponse {
                model_iden: sample_model_iden(),
                body: serde_json::json!({ "error": "rate limited" }),
            },
        )];

        let mut pushed_any = false;
        let outcome = collect_streaming_model_reply_genai(
            futures_util::stream::iter(chunks),
            None,
            None,
            None,
            None,
            None,
            None,
            &mut pushed_any,
        )
        .await;

        assert!(outcome.is_err());
    }
}
