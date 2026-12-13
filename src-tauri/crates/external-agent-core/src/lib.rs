//! 外部 agent 适配器的共享层：一次执行的数据形状、适配器 trait，以及 JSON-RPC 骨架。
//!
//! 各家协议族（ACP / claude stream-json / codex / pi / dsh / MSP …）只实现
//! [`ExternalAgentClient`]，彼此不依赖；这里只放它们都要用的那一份。
//!
//! # 一次 run_turn = 一条消息 = 一次执行
//!
//! 起进程 → 写这一条 → 读流直到对面完结 → 关进程 → 返回终局。
//! 轮次、队列、引导、什么时候发下一条，全部归 PAI 调度层；这里不判断。
//!
//! # 打断
//!
//! `ExternalTurnRequest::cancel` 触发时强杀整个进程树，返回 `Cancelled`。
//! 已经推给通道的事件保留——它们是真的发生过的。

pub mod jsonrpc;

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// 一次执行的全部输入。用户原话直接放进去，不注入任何上下文。
#[derive(Debug, Clone)]
pub struct ExternalTurnRequest {
    /// 用户原话。
    pub prompt: String,
    /// 工作目录。
    pub cwd: String,
    /// 非空表示续接这个会话。
    pub resume_session_id: Option<String>,
    /// 用户在这个外部智能体的清单里选的模型；空表示用它自己的默认。
    ///
    /// 只对 ACP 一类生效：它在会话建立之后用 `session/set_config_option` 写进去，
    /// 不靠命令行参数，所以续接同一会话时也能改。
    pub model: Option<String>,
    /// 用户选的思考档位；空表示**不覆盖**，让外部智能体自己的配置决定。
    pub thinking_level: Option<String>,
    /// 取消信号：触发时强杀整个进程树，已推出的事件保留。
    pub cancel: CancellationToken,
    /// 挂给对端的 MCP 服务条目（ACP 的 `session/new` / `session/load` 参数 `mcpServers`）。
    ///
    /// 只对 ACP 一类生效：其余适配器根本没有这个参数通道，带了也只是空转。
    /// 空数组表示这一轮不挂任何 MCP 服务。
    pub mcp_servers: Vec<Value>,
}

/// 执行过程中推出的事件。
#[derive(Debug, Clone)]
pub enum ExternalStreamEvent {
    /// 对面分配或确认的会话 id，PAI 存下来供下次续接。
    SessionId(String),
    /// 正文增量。
    TextDelta(String),
    /// 思考增量。
    ThinkingDelta(String),
    /// 工具调用。
    ToolCall {
        id: String,
        name: String,
        input: Value,
    },
    /// 工具结果。
    ToolResult {
        id: String,
        output: String,
        is_error: bool,
    },
    /// 对端上报的上下文占用：`used` 已用 token、`size` 上下文窗口。
    ///
    /// 与 `session/prompt` 应答里的 `usage` 是两回事：后者是这一轮的
    /// 输入 / 输出 / 缓存分项，这里只有一个累计水位。别拿它当本轮用量。
    Usage {
        used: u64,
        size: u64,
    },
}

/// 一次执行怎么结束的。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalStopReason {
    /// 对面正常完结。
    Completed,
    /// 被取消，进程树已杀。
    Cancelled,
    /// 失败，附带原因。
    Failed(String),
}

/// 一次执行的终局。
#[derive(Debug, Clone)]
pub struct ExternalTurnOutput {
    pub session_id: Option<String>,
    pub stop_reason: ExternalStopReason,
    /// `session/prompt` 应答里的原始 `usage`。
    ///
    /// 各家字段名与分项口径不一定一致（ACP 是 `inputTokens` / `outputTokens` /
    /// `cachedReadTokens` / `cachedWriteTokens`，且输入不含缓存读），解释权在调用方，
    /// 这里原样带走、不猜也不改。
    pub usage: Option<Value>,
}

impl ExternalTurnOutput {
    pub fn new(session_id: Option<String>, stop_reason: ExternalStopReason) -> Self {
        Self {
            session_id,
            stop_reason,
            // 只有能把用量读出来的协议族才填；读不出来就是没有，不补 0。
            usage: None,
        }
    }
}

/// 适配器错误。只在「根本跑不起来」时用；模型或工具层面的失败走 `stop_reason`。
#[derive(Debug, Clone)]
pub struct ExternalAgentError {
    pub message: String,
}

impl ExternalAgentError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ExternalAgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExternalAgentError {}

/// 一个外部智能体的适配器。一次调用只处理一条消息。
#[async_trait]
pub trait ExternalAgentClient: Send + Sync {
    /// 跑这一条消息。事件推到 `tx`，返回这次执行怎么结束的。
    ///
    /// 实现约束：
    /// - 进程必须在返回前关掉，包括取消路径。
    /// - 不允许在一次调用里等第二条消息。
    /// - `tx` 关闭不视为错误——调用方不关心后续事件时可以直接丢掉接收端。
    async fn run_turn(
        &self,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError>;

    /// 请对端清掉这条会话。不支持的后端返回 `Ok(false)`，不报错。
    ///
    /// 能办到的后端也只做它自己的最强语义——对 codex 就是归档。
    /// 返回 `true` 表示对端确实办了，`false` 表示这家没有会话清理能力。
    async fn delete_session(&self, session_id: &str) -> Result<bool, ExternalAgentError>;
}
