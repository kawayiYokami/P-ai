//! 浏览器域的结构化错误：调用方按变体决定重试、提示还是放弃。

use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum BrowserError {
    /// 一个候选可执行文件都没找到；`searched` 用于直接展示给用户。
    NoBrowserFound { searched: Vec<PathBuf> },
    /// 所有发现的候选都启动失败；`reasons` 逐条保留现场。
    AllCandidatesFailed { reasons: Vec<String> },
    /// 当前平台没有实现独立 Chromium 的拉起路径。
    UnsupportedPlatform,
    /// 进程拉起失败（参数、权限、文件损坏）。
    Launch { path: PathBuf, reason: String },
    /// 管道读写失败；连接已不可用。
    Pipe { reason: String },
    /// 浏览器进程已退出或连接被关闭；重新 `ensure` 可恢复。
    Closed,
    /// 没有存活实例，且当前入口只读、不负责拉起；模型侧重试一次即可恢复。
    NotRunning,
    /// 单条 CDP 命令等待超时。
    Timeout { operation: String },
    /// 浏览器返回协议错误。
    Cdp { method: String, message: String },
    /// 浏览器配置目录无法准备。
    Profile { reason: String },
    /// 设备档已下发但截图尺寸没跟上：回执不能报目标档，如实报期望与实际。
    Viewport {
        device: String,
        expected: String,
        actual: String,
    },
    /// 导航还没发出就失败了（判据基线取不到）。页面保持原样，下一步是直接重试导航。
    NavigationNotStarted { reason: String },
}

impl fmt::Display for BrowserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBrowserFound { searched } => {
                writeln!(
                    f,
                    "无可用浏览器，请安装 Microsoft Edge 或 WebView2 Runtime。已探测："
                )?;
                for path in searched {
                    writeln!(f, "  - {}", path.display())?;
                }
                Ok(())
            }
            Self::AllCandidatesFailed { reasons } => {
                writeln!(f, "浏览器启动失败，所有候选均不可用：")?;
                for reason in reasons {
                    writeln!(f, "  - {reason}")?;
                }
                Ok(())
            }
            Self::UnsupportedPlatform => write!(f, "当前平台不支持独立浏览器进程"),
            Self::Launch { path, reason } => {
                write!(f, "启动浏览器失败（{}）：{reason}", path.display())
            }
            Self::Pipe { reason } => write!(f, "浏览器通信管道异常：{reason}"),
            Self::Closed => write!(f, "浏览器连接已关闭"),
            Self::NotRunning => write!(f, "内置浏览器未在运行（该入口不负责拉起）"),
            Self::Timeout { operation } => write!(f, "浏览器操作超时：{operation}"),
            Self::Cdp { method, message } => write!(f, "浏览器命令 {method} 失败：{message}"),
            Self::Profile { reason } => write!(f, "浏览器配置目录准备失败：{reason}"),
            Self::Viewport {
                device,
                expected,
                actual,
            } => write!(
                f,
                "设备档 {device} 未生效：期望截图 {expected}，实际 {actual}（已重设 emulation 仍未跟随，回执不报目标档）"
            ),
            Self::NavigationNotStarted { reason } => write!(
                f,
                "导航未发出：页面保持原样（判据基线取不到：{reason}）"
            ),
        }
    }
}

impl std::error::Error for BrowserError {}
