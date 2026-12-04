// ==================== 增量事件攒批 ====================

// 模型逐 token 产生的正文/思考增量先攒在这里，按窗口或体积发出去。
// 泵装在产生侧与所有下游之间：只要调用方都走 `push`，将来接第二个传输也不需要改。
//
// 顺序只靠一条规则保证：非纯文本增量（工具事件、round_completed 等控制事件）进来时，
// 先把已攒的文本 flush 掉，再原样发送。不引入序号机制。

/// 攒批窗口：距上次 flush 超过它就随下一次 push 惰性触发，不起后台线程。
const DELTA_FLUSH_WINDOW: std::time::Duration = std::time::Duration::from_millis(24);
/// 攒批体积上限：再加这一条会超过它就先发，避免单条事件无限膨胀。
const DELTA_FLUSH_BYTES: usize = 8 * 1024;

struct PendingDelta {
    /// 首条完整事件：续接用的 `request_id` / `activation_id` 等元数据都留在这里。
    event: AssistantDeltaEvent,
    text: String,
}

struct DeltaBuffer {
    pending: Vec<PendingDelta>,
    last_flush_at: std::time::Instant,
}

impl DeltaBuffer {
    fn take(&mut self) -> Vec<PendingDelta> {
        self.last_flush_at = std::time::Instant::now();
        std::mem::take(&mut self.pending)
    }
}

struct DeltaBatcher<'a> {
    sink: &'a tauri::ipc::Channel<AssistantDeltaEvent>,
    buffer: std::sync::Mutex<DeltaBuffer>,
}

impl<'a> DeltaBatcher<'a> {
    fn new(sink: &'a tauri::ipc::Channel<AssistantDeltaEvent>) -> Self {
        Self {
            sink,
            buffer: std::sync::Mutex::new(DeltaBuffer {
                pending: Vec::new(),
                last_flush_at: std::time::Instant::now(),
            }),
        }
    }

    /// 与 `Channel::send` 同义：增量攒着，控制事件先 flush 再原样发。
    fn push(&self, event: AssistantDeltaEvent) {
        if !is_batchable_delta(&event) {
            self.flush();
            let _ = self.sink.send(event);
            return;
        }
        let pending_to_send = {
            let mut buffer = self.lock();
            // 惰性触发放在这里而不是另起线程：有事件进来时顺手看一次时钟。
            let buffered_bytes: usize = buffer.pending.iter().map(|item| item.text.len()).sum();
            let window_elapsed =
                buffer.last_flush_at.elapsed() >= DELTA_FLUSH_WINDOW;
            let exceeds_bytes = buffered_bytes + event.delta.len() >= DELTA_FLUSH_BYTES;
            let flush_first = !buffer.pending.is_empty() && (window_elapsed || exceeds_bytes);
            let pending = if flush_first {
                buffer.take()
            } else {
                Vec::new()
            };
            match buffer.pending.last_mut() {
                Some(last) if same_delta_metadata(&last.event, &event) => {
                    last.text.push_str(&event.delta);
                }
                // 空 delta 也照常收进来：零 delta 门禁看的是「推过」这个动作本身。
                _ => buffer.pending.push(PendingDelta {
                    text: event.delta.clone(),
                    event,
                }),
            }
            pending
        };
        Self::send_pending(self.sink, pending_to_send);
    }

    /// 把已攒的增量立刻发出去。取缓冲与发送分两步：锁内不发，防重入死锁。
    fn flush(&self) {
        let pending = {
            let mut buffer = self.lock();
            buffer.take()
        };
        Self::send_pending(self.sink, pending);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, DeltaBuffer> {
        self.buffer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn send_pending(
        sink: &tauri::ipc::Channel<AssistantDeltaEvent>,
        pending: Vec<PendingDelta>,
    ) {
        for mut item in pending {
            item.event.delta = item.text;
            let _ = sink.send(item.event);
        }
    }
}

/// release 下也要把尾巴发出去：断言不生效，丢了就是「测试全绿、发版丢字」。
impl Drop for DeltaBatcher<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

fn is_batchable_delta(event: &AssistantDeltaEvent) -> bool {
    match event.kind.as_deref() {
        // `kind = None` 是正文增量，`activity_reasoning_delta` 是思考增量，两者都按文本攒。
        None | Some("activity_reasoning_delta") => event.stream_cache.is_none(),
        _ => false,
    }
}

/// 只比较文本之外的元数据：任何一项不同都不能合并，否则会把不同轮次/不同块的字段搞混。
fn same_delta_metadata(left: &AssistantDeltaEvent, right: &AssistantDeltaEvent) -> bool {
    left.kind == right.kind
        && left.request_id == right.request_id
        && left.activation_id == right.activation_id
        && left.phase_id == right.phase_id
        && left.reason == right.reason
        && left.tool_name == right.tool_name
        && left.tool_call_id == right.tool_call_id
        && left.tool_status == right.tool_status
        && left.tool_args == right.tool_args
        && left.message == right.message
}

fn text_delta_event(text: String) -> AssistantDeltaEvent {
    AssistantDeltaEvent {
        delta: text,
        kind: None,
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
    }
}

fn reasoning_delta_event(text: String) -> AssistantDeltaEvent {
    AssistantDeltaEvent {
        delta: text,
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
    }
}

/// 推正文增量。与原来的 `send_text_delta_event` 一样过滤空内容。
fn push_text_delta_event(batcher: &DeltaBatcher<'_>, text: &str) {
    if text.is_empty() {
        return;
    }
    batcher.push(text_delta_event(text.to_string()));
}

/// 推思考增量。与原来的 `send_reasoning_delta_event` 一样过滤空内容。
fn push_reasoning_delta_event(batcher: &DeltaBatcher<'_>, text: &str) {
    if text.is_empty() {
        return;
    }
    batcher.push(reasoning_delta_event(text.to_string()));
}

#[cfg(test)]
mod delta_batcher_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn collecting_channel() -> (
        tauri::ipc::Channel<AssistantDeltaEvent>,
        Arc<Mutex<Vec<AssistantDeltaEvent>>>,
    ) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let channel = tauri::ipc::Channel::new(move |body| {
            let parsed = match body {
                tauri::ipc::InvokeResponseBody::Json(json) => {
                    serde_json::from_str::<AssistantDeltaEvent>(&json).ok()
                }
                tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                    serde_json::from_slice::<AssistantDeltaEvent>(&bytes).ok()
                }
            };
            if let Some(event) = parsed {
                if let Ok(mut guard) = captured.lock() {
                    guard.push(event);
                }
            }
            Ok(())
        });
        (channel, events)
    }

    fn with_request_id(mut event: AssistantDeltaEvent, request_id: &str) -> AssistantDeltaEvent {
        event.request_id = Some(request_id.to_string());
        event.activation_id = Some(request_id.to_string());
        event
    }

    #[test]
    fn consecutive_text_deltas_batch_into_one_event() {
        let (channel, events) = collecting_channel();
        let batcher = DeltaBatcher::new(&channel);
        for index in 0..100 {
            batcher.push(text_delta_event(format!("{index},")));
        }
        batcher.flush();

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 1, "连续的正文增量必须合成一条");
        let expected = (0..100).map(|i| format!("{i},")).collect::<String>();
        assert_eq!(captured[0].delta, expected);
        assert!(captured[0].kind.is_none());
    }

    #[test]
    fn alternating_text_and_reasoning_keep_their_order() {
        let (channel, events) = collecting_channel();
        let batcher = DeltaBatcher::new(&channel);
        batcher.push(text_delta_event("正文甲".to_string()));
        batcher.push(reasoning_delta_event("思考".to_string()));
        batcher.push(text_delta_event("正文乙".to_string()));
        batcher.flush();

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 3, "正文/思考交替必须分开，不能被并成一条");
        assert_eq!(captured[0].delta, "正文甲");
        assert!(captured[0].kind.is_none());
        assert_eq!(captured[1].delta, "思考");
        assert_eq!(captured[1].kind.as_deref(), Some("activity_reasoning_delta"));
        assert_eq!(captured[2].delta, "正文乙");
        assert!(captured[2].kind.is_none());
    }

    #[test]
    fn deltas_with_different_metadata_are_not_merged() {
        let (channel, events) = collecting_channel();
        let batcher = DeltaBatcher::new(&channel);
        batcher.push(with_request_id(
            text_delta_event("轮一".to_string()),
            "req-a",
        ));
        batcher.push(with_request_id(
            text_delta_event("轮二".to_string()),
            "req-b",
        ));
        // 回到第一条的元数据也不能并进上一轮：只有紧邻且元数据相同才合并。
        batcher.push(with_request_id(
            text_delta_event("又一轮一".to_string()),
            "req-a",
        ));
        batcher.push(with_request_id(
            text_delta_event("同轮续写".to_string()),
            "req-a",
        ));
        batcher.flush();

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 3, "元数据不同必须各成一条");
        assert_eq!(captured[0].delta, "轮一");
        assert_eq!(captured[0].request_id.as_deref(), Some("req-a"));
        assert_eq!(captured[1].delta, "轮二");
        assert_eq!(captured[1].request_id.as_deref(), Some("req-b"));
        assert_eq!(captured[2].delta, "又一轮一同轮续写");
        assert_eq!(captured[2].request_id.as_deref(), Some("req-a"));
    }

    #[test]
    fn empty_text_delta_is_not_dropped() {
        let (channel, events) = collecting_channel();
        let batcher = DeltaBatcher::new(&channel);
        batcher.push(text_delta_event(String::new()));
        batcher.flush();

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 1, "空 delta 也要发出去，零 delta 门禁靠它");
        assert_eq!(captured[0].delta, "");
    }

    #[test]
    fn control_event_flushes_pending_text_first() {
        let (channel, events) = collecting_channel();
        let batcher = DeltaBatcher::new(&channel);
        batcher.push(text_delta_event("先到的正文".to_string()));
        batcher.push(AssistantDeltaEvent {
            delta: String::new(),
            kind: Some("round_completed".to_string()),
            request_id: None,
            activation_id: None,
            phase_id: None,
            reason: None,
            tool_name: None,
            tool_call_id: None,
            tool_status: None,
            tool_args: None,
            message: Some("{}".to_string()),
            stream_cache: None,
        });

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 2, "控制事件必须紧跟在已 flush 的正文之后");
        assert_eq!(captured[0].delta, "先到的正文");
        assert_eq!(captured[1].kind.as_deref(), Some("round_completed"));
    }

    #[test]
    fn drop_flushes_pending_text() {
        let (channel, events) = collecting_channel();
        {
            let batcher = DeltaBatcher::new(&channel);
            batcher.push(text_delta_event("尾巴".to_string()));
        }

        let captured = events.lock().expect("events");
        assert_eq!(captured.len(), 1, "Drop 必须把尾巴发出去");
        assert_eq!(captured[0].delta, "尾巴");
    }
}
