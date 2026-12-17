//! 程序化工具调用（PTC）：模型写一段 Python，Python 在子进程里运行，需要调宿主工具时
//! 经 NDJSON 协议回到宿主执行。
//!
//! 本 crate 不依赖主仓类型：宿主工具清单以 [`PtcTool`] 传入，嵌套工具调用只经过
//! [`protocol`] 的消息往返与 [`session::ToolDispatcher`] 回调。包含协议编解码、Python 包装
//! 函数生成、系统 Python 探测、子进程管理与事件循环。

pub mod interpreter;
pub mod process;
pub mod protocol;
pub mod session;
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
    /// 用户代码抛异常或运行时错误；`traceback` 是 Python 格式化后的完整栈。
    PythonExecution {
        message: String,
        traceback: String,
        prints: String,
    },
    /// 子进程拉起失败（解释器不可执行、Job 登记失败等）。
    Spawn(String),
    /// 子进程非零退出且没有收到 `error` 事件（语法错误、崩溃等）。
    ProcessExited {
        code: Option<i32>,
        stderr: String,
        prints: String,
    },
    /// 执行总超时：宿主已终止整棵进程树。
    TimedOut { timeout_ms: u64 },
    /// 用户停止：宿主已终止整棵进程树。
    Cancelled,
    /// 临时脚本文件或管道读写出错。
    Io(String),
}

impl std::fmt::Display for PtcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Protocol(detail) => write!(formatter, "PTC 协议错误：{detail}"),
            Self::Wrapper { tool, reason } => {
                write!(formatter, "PTC 工具包装生成失败 工具={tool}：{reason}")
            }
            Self::PythonExecution {
                message,
                traceback,
                prints,
            } => {
                write_prints(formatter, prints)?;
                if traceback.trim().is_empty() {
                    write!(formatter, "Python 执行失败：{message}")
                } else {
                    write!(formatter, "Python 执行失败：{message}\n{traceback}")
                }
            }
            Self::Spawn(detail) => write!(formatter, "Python 子进程启动失败：{detail}"),
            Self::ProcessExited {
                code,
                stderr,
                prints,
            } => {
                write_prints(formatter, prints)?;
                let code_text = code
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                if stderr.trim().is_empty() {
                    write!(formatter, "Python 子进程异常退出：exit={code_text}")
                } else {
                    write!(
                        formatter,
                        "Python 子进程异常退出：exit={code_text}\n{}",
                        stderr.trim()
                    )
                }
            }
            Self::TimedOut { timeout_ms } => {
                let seconds = *timeout_ms as f64 / 1000.0;
                write!(
                    formatter,
                    "Python 执行超时：已运行 {seconds:.1} 秒（上限 {} 毫秒），进程树已终止",
                    timeout_ms
                )
            }
            Self::Cancelled => write!(formatter, "Python 执行已取消，进程树已终止"),
            Self::Io(detail) => write!(formatter, "PTC 运行失败：{detail}"),
        }
    }
}

impl std::error::Error for PtcError {}

fn write_prints(formatter: &mut std::fmt::Formatter<'_>, prints: &str) -> std::fmt::Result {
    if prints.is_empty() {
        return Ok(());
    }
    write!(formatter, "Python 输出（失败前）：\n{prints}")?;
    if !prints.ends_with('\n') {
        writeln!(formatter)?;
    }
    Ok(())
}
