//! JSON-RPC over 行流：请求-应答、对端反向请求、取消宽限。
//!
//! ACP 与 MSP 是同族协议：帧形状（`jsonrpc` / `id` / `method` / `params` /
//! `result` / `error`）一样，生命周期也一样——发请求、等应答、等的过程里消化对端
//! 推来的通知与反向请求；取消要先请对端自己收尾，宽限到点再杀整棵进程树。
//! 差的只是方法词汇与通知怎么翻译。
//!
//! 所以这一层按协议族放在共享层：两个协议族各实现一份 [`JsonRpcHandler`]，
//! 互不依赖。`AcpWire` / `Connection` 原先写在 `acp.rs` 里，现在只是换了归属与名字。

use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::{ExternalStopReason, ExternalTurnOutput};

/// 一行一行的双向通道：一次执行里与对端唯一的接触面。
#[async_trait]
pub trait JsonRpcWire: Send {
    /// 写一行（实现负责补换行）。
    async fn send(&mut self, line: &str) -> std::io::Result<()>;
    /// 读一行。EOF 返回 `Ok(None)`。
    async fn recv(&mut self) -> std::io::Result<Option<String>>;
    /// 杀掉整棵进程树。重复调用安全。
    fn kill(&mut self);
}

/// 走到终局之前出的岔子。
pub enum JsonRpcFault {
    /// 取消：进程树已杀，已推出的事件保留。
    Cancelled,
    /// 跑不下去，附带可读原因。
    Failed(String),
}

/// 等下一行时先到来的另一件事。
pub enum PeerStep {
    Line(std::io::Result<Option<String>>),
    Cancelled,
}

/// 协议族各自的那部分：通知怎么翻、反向请求怎么答、取消发什么。
///
/// 骨架只认 JSON-RPC 帧的形状，不认识 `session/update` 这类具体方法名。
#[async_trait]
pub trait JsonRpcHandler: Send {
    /// 对端反向请求（带 id 的 `method`）要回给它的完整帧；`None` 表示不回。
    ///
    /// 认不出的方法应当回一个 error 帧，让对端自己改路——静默不回会让对端一直等。
    fn answer_frame(&mut self, request_id: &Value, method: &str, params: &Value) -> Option<Value>;

    /// 对端通知（不带 id 的 `method`）。在这里把帧翻成事件推给调用方。
    async fn on_notification(&mut self, method: &str, value: &Value);

    /// 取消时先发给对端的帧（请它自己收尾）；`None` 表示不请，直接杀树。
    fn cancel_frame(&self) -> Option<Value>;

    /// 这一轮拿到的会话 id，用于交终局。
    fn session_id(&self) -> Option<String>;
}

/// 一次执行的连接状态。
pub struct JsonRpcConnection<W: JsonRpcWire, H: JsonRpcHandler> {
    pub wire: W,
    pub handler: H,
    pub cancel: CancellationToken,
    /// 发出取消请求之后等对端自己收尾的宽限。
    pub grace: Duration,
    next_id: u64,
}

impl<W: JsonRpcWire, H: JsonRpcHandler> JsonRpcConnection<W, H> {
    pub fn new(wire: W, handler: H, cancel: CancellationToken, grace: Duration) -> Self {
        Self {
            wire,
            handler,
            cancel,
            grace,
            next_id: 1,
        }
    }

    /// 这一轮拿到的会话 id。
    pub fn session_id(&self) -> Option<String> {
        self.handler.session_id()
    }

    /// 发一个请求并等它的应答；取消与失败都翻成终局原因。
    pub async fn call(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<Value, ExternalStopReason> {
        match self.request(method, params).await {
            Ok(result) => Ok(result),
            Err(JsonRpcFault::Cancelled) => Err(ExternalStopReason::Cancelled),
            Err(JsonRpcFault::Failed(message)) => Err(ExternalStopReason::Failed(message)),
        }
    }

    /// 发一个请求：失败只翻成 [`JsonRpcFault`]，由调用方决定「这算不算这一轮的终局」。
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value, JsonRpcFault> {
        let id = self.next_id;
        self.next_id += 1;
        let frame = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.wire
            .send(&frame.to_string())
            .await
            .map_err(|err| JsonRpcFault::Failed(format!("写 {method} 到对端失败: {err}")))?;
        self.await_response(id, method).await
    }

    async fn await_response(&mut self, id: u64, method: &str) -> Result<Value, JsonRpcFault> {
        loop {
            match self.next_step().await {
                PeerStep::Cancelled => return Err(self.abort(Some(id)).await),
                PeerStep::Line(Ok(Some(text))) => match self.consume(&text, Some(id)).await {
                    Ok(Some(result)) => return Ok(result),
                    Ok(None) => {}
                    Err(message) => {
                        return Err(JsonRpcFault::Failed(format!("{method} 失败: {message}")))
                    }
                },
                PeerStep::Line(Ok(None)) => {
                    return Err(JsonRpcFault::Failed(format!(
                        "{method} 的应答还没到，对端就断开了"
                    )))
                }
                PeerStep::Line(Err(err)) => {
                    self.wire.kill();
                    return Err(JsonRpcFault::Failed(format!("读对端输出失败: {err}")));
                }
            }
        }
    }

    /// 等下一行。取消优先——已经不要这一轮了，别再多读。
    async fn next_step(&mut self) -> PeerStep {
        let cancel = self.cancel.clone();
        tokio::select! {
            biased;
            _ = cancel.cancelled() => PeerStep::Cancelled,
            line = self.wire.recv() => PeerStep::Line(line),
        }
    }

    /// 消化一行。`Ok(Some(result))` 表示这就是 `expected` 的应答。
    ///
    /// 通知与反向请求在这里就地处理，它们不阻塞请求-应答。
    pub async fn consume(
        &mut self,
        line: &str,
        expected: Option<u64>,
    ) -> Result<Option<Value>, String> {
        let text = line.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            log::debug!(target: "p_ai", "收到非 JSON 行，已丢弃: {text}");
            return Ok(None);
        };

        // 带 method：通知（无 id）或对端的反向请求（有 id，必须当场应答）。
        if let Some(method) = value.get("method").and_then(Value::as_str) {
            match value.get("id") {
                Some(request_id) if !request_id.is_null() => {
                    let params = value.get("params").cloned().unwrap_or(Value::Null);
                    if let Some(frame) = self.handler.answer_frame(request_id, method, &params) {
                        if let Err(err) = self.wire.send(&frame.to_string()).await {
                            log::debug!(target: "p_ai", "回应 {method} 失败: {err}");
                        }
                    }
                }
                _ => self.handler.on_notification(method, &value).await,
            }
            return Ok(None);
        }

        let Some(expected) = expected else {
            return Ok(None);
        };
        if !id_matches(value.get("id"), expected) {
            log::debug!(target: "p_ai", "收到不属于当前请求的应答，已丢弃: {text}");
            return Ok(None);
        }
        match value.get("error").filter(|error| !error.is_null()) {
            Some(error) => {
                let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("对端没有给出错误说明");
                Err(format!("对端返回错误（{code}）: {message}"))
            }
            None => Ok(Some(value.get("result").cloned().unwrap_or(Value::Null))),
        }
    }

    /// 取消：先请对端自己收尾，宽限到点再杀树。终局固定是 `Cancelled`。
    async fn abort(&mut self, expected: Option<u64>) -> JsonRpcFault {
        if let Some(frame) = self.handler.cancel_frame() {
            if let Err(err) = self.wire.send(&frame.to_string()).await {
                log::debug!(target: "p_ai", "发送取消请求失败，直接杀树: {err}");
                self.wire.kill();
                return JsonRpcFault::Cancelled;
            }

            let deadline = tokio::time::sleep(self.grace);
            tokio::pin!(deadline);
            loop {
                let line = tokio::select! {
                    biased;
                    _ = &mut deadline => break,
                    line = self.wire.recv() => line,
                };
                match line {
                    Ok(Some(text)) => {
                        // 应答到了说明对端已经收尾，不必等满宽限。
                        if !matches!(self.consume(&text, expected).await, Ok(None)) {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(err) => {
                        log::debug!(target: "p_ai", "宽限期内读对端输出失败: {err}");
                        break;
                    }
                }
            }
        }
        self.wire.kill();
        JsonRpcFault::Cancelled
    }

    /// 杀树并交出终局。
    pub fn finish(mut self, stop: ExternalStopReason) -> ExternalTurnOutput {
        self.wire.kill();
        ExternalTurnOutput::new(self.handler.session_id(), stop)
    }
}

/// 应答 id 是否就是 `expected`。数字是标准形状，字符串是兜底。
pub fn id_matches(value: Option<&Value>, expected: u64) -> bool {
    match value {
        Some(Value::Number(number)) => number.as_u64() == Some(expected),
        Some(Value::String(text)) => *text == expected.to_string(),
        _ => false,
    }
}
