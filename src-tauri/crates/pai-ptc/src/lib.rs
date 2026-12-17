//! 程序化工具调用（PTC）：模型写一段 Python，Python 在子进程里运行，需要调宿主工具时
//! 经 NDJSON 协议回到宿主执行。
//!
//! 本 crate 不依赖主仓类型：宿主工具清单以 [`PtcTool`] 传入，嵌套工具调用只经过
//! [`protocol`] 的消息往返。本阶段（S1）包含协议编解码、Python 包装函数生成与嵌入的
//! Python 侧脚本；子进程生命周期与解释器探测在后续切片接入（`interpreter.rs`、`process.rs`）。

pub mod protocol;
pub mod wrapper;

/// 嵌入的 Python 侧 RPC 客户端源码。拼装执行脚本时放在最前面（包装函数依赖它提供的
/// `_rpc_call` 与 `ToolError`）。
pub const PYTHON_RPC_CLIENT_SOURCE: &str = include_str!("runtime_src/rpc.py");

/// 嵌入的 Python 侧执行运行时源码。拼装执行脚本时放在包装函数之后、用户代码之前。
pub const PYTHON_RUNTIME_SOURCE: &str = include_str!("runtime_src/runtime.py");

/// 一个可由 Python 包装函数调用的宿主工具。
///
/// `parameters` 即该工具的 JSON Schema（`{"type":"object","properties":{...},"required":[...]}`），
/// 与宿主发给模型的工具 schema 同源；包装生成不另建工具清单。
#[derive(Debug, Clone, PartialEq)]
pub struct PtcTool {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

impl PtcTool {
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: serde_json::Value,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }
}

/// PTC crate 的错误。判据在变体上，面向用户的文案由上层映射（AGENTS R6）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtcError {
    /// Python 与宿主之间的协议行不合法：JSON 结构声明了已知 `type`，但字段缺失或类型不符。
    Protocol(String),
    /// 工具定义无法生成 Python 包装函数。
    Wrapper { tool: String, reason: String },
}

impl std::fmt::Display for PtcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Protocol(detail) => write!(formatter, "PTC 协议错误：{detail}"),
            Self::Wrapper { tool, reason } => {
                write!(formatter, "PTC 工具包装生成失败 工具={tool}：{reason}")
            }
        }
    }
}

impl std::error::Error for PtcError {}
