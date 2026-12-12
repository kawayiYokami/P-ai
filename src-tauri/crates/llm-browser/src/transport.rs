//! CDP 管道传输：JSON + `\0` 分帧，id 请求/响应配对，其余消息作为事件广播。
//!
//! 读线程只做分帧与 JSON 解析（不占 Tokio worker），写入也交给独立线程；
//! 分发器跑在 Tokio 上，只做配对和广播。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::error::BrowserError;

/// 单条 CDP 命令默认等待上限；`Page.captureScreenshot` 等大响应也用这个值。
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// 广播事件：带 sessionId 的是某个页面会话的事件。
#[derive(Debug, Clone)]
pub struct CdpEvent {
    pub method: String,
    pub params: Value,
    pub session_id: Option<String>,
}

struct Pending {
    method: String,
    sender: oneshot::Sender<Result<Value, BrowserError>>,
}

struct Inner {
    pending: Mutex<HashMap<u64, Pending>>,
    events: broadcast::Sender<CdpEvent>,
    writer: std::sync::mpsc::Sender<Vec<u8>>,
    closed: AtomicBool,
    closed_notify: tokio::sync::Notify,
}

/// 一条与浏览器进程相连的 CDP 连接；可跨任务共享。
pub struct CdpConnection {
    inner: Arc<Inner>,
    next_id: AtomicU64,
}

impl CdpConnection {
    pub fn connect(
        mut reader: Box<dyn Read + Send>,
        mut writer: Box<dyn Write + Send>,
    ) -> Arc<Self> {
        let (raw_tx, raw_rx) = mpsc::unbounded_channel::<Result<Value, String>>();
        let _ = std::thread::Builder::new()
            .name("llm-browser-pipe-read".to_string())
            .spawn(move || read_loop(&mut reader, raw_tx));
        let (writer_tx, writer_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let _ = std::thread::Builder::new()
            .name("llm-browser-pipe-write".to_string())
            .spawn(move || write_loop(&mut writer, writer_rx));

        // 事件缓冲按整条连接共享：一次跨域导航会产生上千条 Network.* 事件，
        // 256 很容易被冲垮并连带丢掉推流的 screencastFrame。4096 只是把水位抬高，
        // 真正的解法是按域分流（未做），但至少常规导航不再溢出。
        let (events, _) = broadcast::channel(4096);
        let inner = Arc::new(Inner {
            pending: Mutex::new(HashMap::new()),
            events,
            writer: writer_tx,
            closed: AtomicBool::new(false),
            closed_notify: tokio::sync::Notify::new(),
        });
        let connection = Arc::new(Self {
            inner: inner.clone(),
            next_id: AtomicU64::new(1),
        });
        tokio::spawn(dispatch_loop(inner, raw_rx));
        connection
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CdpEvent> {
        self.inner.events.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::SeqCst)
    }

    pub async fn wait_closed(&self) {
        if self.is_closed() {
            return;
        }
        let notified = self.inner.closed_notify.notified();
        if self.is_closed() {
            return;
        }
        notified.await;
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, BrowserError> {
        self.request(method, params, None, REQUEST_TIMEOUT).await
    }

    pub async fn call_session(
        &self,
        session_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Value, BrowserError> {
        self.request(method, params, Some(session_id), REQUEST_TIMEOUT)
            .await
    }

    pub async fn request(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, BrowserError> {
        if self.is_closed() {
            return Err(BrowserError::Closed);
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = oneshot::channel();
        lock_pending(&self.inner).insert(
            id,
            Pending {
                method: method.to_string(),
                sender,
            },
        );

        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session_id {
            message["sessionId"] = json!(session);
        }
        let mut bytes = serde_json::to_vec(&message)
            .expect("CDP 请求由 JSON 值序列化，不会失败");
        bytes.push(0);
        if self.inner.writer.send(bytes).is_err() {
            lock_pending(&self.inner).remove(&id);
            return Err(BrowserError::Closed);
        }

        match tokio::time::timeout(timeout, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(BrowserError::Closed),
            Err(_) => {
                lock_pending(&self.inner).remove(&id);
                Err(BrowserError::Timeout {
                    operation: method.to_string(),
                })
            }
        }
    }
}

fn read_loop(reader: &mut Box<dyn Read + Send>, sink: mpsc::UnboundedSender<Result<Value, String>>) {
    let mut buffer = Vec::<u8>::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => {
                let _ = sink.send(Err("浏览器管道已关闭".to_string()));
                return;
            }
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                while let Some(position) = buffer.iter().position(|byte| *byte == 0) {
                    let frame: Vec<u8> = buffer.drain(..=position).collect();
                    let payload = &frame[..frame.len() - 1];
                    if payload.is_empty() {
                        continue;
                    }
                    match serde_json::from_slice::<Value>(payload) {
                        Ok(value) => {
                            let _ = sink.send(Ok(value));
                        }
                        Err(err) => {
                            let _ = sink.send(Err(format!("CDP 返回无法解析：{err}")));
                            return;
                        }
                    }
                }
                if buffer.len() > 64 * 1024 * 1024 {
                    let _ = sink.send(Err("CDP 消息超过 64 MiB，连接视为损坏".to_string()));
                    return;
                }
            }
            Err(err) => {
                let _ = sink.send(Err(format!("读取浏览器管道失败：{err}")));
                return;
            }
        }
    }
}

fn write_loop(writer: &mut Box<dyn Write + Send>, receiver: std::sync::mpsc::Receiver<Vec<u8>>) {
    while let Ok(bytes) = receiver.recv() {
        if let Err(err) = writer.write_all(&bytes) {
            log::warn!("[LLM 浏览器] 失败 任务=写 CDP 管道 原因={err}");
            return;
        }
    }
}

async fn dispatch_loop(
    inner: Arc<Inner>,
    mut source: mpsc::UnboundedReceiver<Result<Value, String>>,
) {
    while let Some(message) = source.recv().await {
        match message {
            Ok(value) => dispatch_message(&inner, value),
            Err(reason) => {
                close(&inner, reason);
                return;
            }
        }
    }
    close(&inner, "CDP 分发通道已关闭".to_string());
}

fn dispatch_message(inner: &Inner, value: Value) {
    if let Some(id) = value.get("id").and_then(Value::as_u64) {
        let pending = lock_pending(inner).remove(&id);
        let Some(pending) = pending else {
            return;
        };
        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("未知协议错误")
                .to_string();
            let _ = pending.sender.send(Err(BrowserError::Cdp {
                method: pending.method,
                message,
            }));
        } else {
            let result = value.get("result").cloned().unwrap_or(Value::Null);
            let _ = pending.sender.send(Ok(result));
        }
        return;
    }
    let Some(method) = value.get("method").and_then(Value::as_str) else {
        return;
    };
    let event = CdpEvent {
        method: method.to_string(),
        params: value.get("params").cloned().unwrap_or(Value::Null),
        session_id: value
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    let _ = inner.events.send(event);
}

fn lock_pending(inner: &Inner) -> std::sync::MutexGuard<'_, HashMap<u64, Pending>> {
    inner
        .pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn close(inner: &Inner, reason: String) {
    if inner.closed.swap(true, Ordering::SeqCst) {
        return;
    }
    log::warn!("[LLM 浏览器] 完成 任务=关闭 CDP 连接 原因={reason}");
    let pending: Vec<Pending> = lock_pending(inner)
        .drain()
        .map(|(_, pending)| pending)
        .collect();
    for pending in pending {
        let _ = pending.sender.send(Err(BrowserError::Closed));
    }
    inner.closed_notify.notify_waiters();
}
