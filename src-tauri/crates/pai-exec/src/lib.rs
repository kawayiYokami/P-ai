//! 前台命令执行：起进程、等退出，超时或取消时杀掉整棵进程树。
//!
//! 形制照 codex：`tokio::process::Command` 起进程，`ExecExpiration` 持超时与取消令牌，
//! 主循环用 `select!` 同时等「子进程退出」和「终止条件」，命中后杀整棵树。
//! 平台差异只留在两处：怎么起（Windows 挂起后入作业、Unix 自成进程组）和怎么杀。
//!
//! 命令的准备（shell 选择、UTF-8 包装、工作目录、环境变量）留在宿主一侧，
//! 这里只接受一个备好的 [`Command`]。

mod capture;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::sync::OnceLock;
use std::time::Duration;

use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// 单个流保留的字节上限。超限后继续读到 EOF 丢弃：提前停读会让子进程阻塞在写调用上。
pub const OUTPUT_BYTES_CAP: usize = 1024 * 1024;

/// 进程结束后等输出管道关闭的上限。后代进程继承写端时，reader 可能一直等不到 EOF。
const IO_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// 取消时给「认 SIGTERM 的进程」自己收尾的宽限。
///
/// 只为让 git / cargo 这类会写 lock 与临时文件的进程干净退出；不响应信号的进程
/// 在这个窗口结束后照样被硬杀，用户感知不到这几十毫秒。
const CANCELLATION_GRACE: Duration = Duration::from_millis(50);

static WARN_HANDLER: OnceLock<fn(&str)> = OnceLock::new();

/// 接上宿主的日志出口。不接也能跑，只是丢弃告警。
pub fn set_warn_handler(handler: fn(&str)) {
    let _ = WARN_HANDLER.set(handler);
}

pub(crate) fn warn(message: &str) {
    if let Some(handler) = WARN_HANDLER.get() {
        handler(message);
    }
}

/// 执行结果。`stdout` / `stderr` 超过 [`OUTPUT_BYTES_CAP`] 时只保留前缀，
/// 长度会比上限多一个字节，调用方据此判断是否被截断。
#[derive(Debug, Clone)]
pub struct ExecResult {
    pub ok: bool,
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub duration_ms: u64,
}

/// 执行失败的原因。判据在变体上，文案由调用方按自己的口径生成。
#[derive(Debug)]
pub enum ExecError {
    /// 调用方主动取消（用户点了停止）。已读输出随取消丢弃。
    Cancelled,
    /// 超时终止。
    TimedOut { duration_ms: u64 },
    /// 命令压根没跑成，或等待/读管道失败。
    Failed(String),
}

/// 终止条件：只等超时，或「超时与取消先到先得」。
#[derive(Debug, Clone)]
pub enum ExecExpiration {
    Timeout(Duration),
    TimeoutOrCancellation {
        timeout: Duration,
        cancellation: CancellationToken,
    },
}

/// 终止条件里先满足的那一项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecExpirationOutcome {
    TimedOut,
    Cancelled,
}

impl ExecExpiration {
    pub fn timeout(&self) -> Duration {
        match self {
            Self::Timeout(timeout) | Self::TimeoutOrCancellation { timeout, .. } => *timeout,
        }
    }

    /// 等终止条件满足。取消优先于超时：用户点了停止就以取消收口。
    pub async fn wait_with_outcome(self) -> ExecExpirationOutcome {
        match self {
            Self::Timeout(timeout) => {
                tokio::time::sleep(timeout).await;
                ExecExpirationOutcome::TimedOut
            }
            Self::TimeoutOrCancellation {
                timeout,
                cancellation,
            } => {
                tokio::select! {
                    biased;
                    _ = cancellation.cancelled() => ExecExpirationOutcome::Cancelled,
                    _ = tokio::time::sleep(timeout) => ExecExpirationOutcome::TimedOut,
                }
            }
        }
    }
}

/// 进程树的收口方式。两个平台各一份：Windows 是作业对象，Unix 是进程组。
pub(crate) trait ProcessTree {
    /// 超时或取消时调用：杀掉整棵树。
    fn terminate(&mut self);
    /// 先礼后兵的第一步：发一个可被捕获的信号，让认信号的进程自己收尾。
    ///
    /// 返回 `false` 表示这个平台或这份实现发不出这种信号（Windows 作业对象没有对应概念），
    /// 调用方应当直接硬杀。
    fn terminate_gracefully(&mut self) -> bool {
        false
    }
    /// 根进程正常退出后调用：释放持有物，让还活着却持着管道写端的后代被一起带走。
    /// 默认什么都不做，只有 Windows 需要在这里关作业句柄。
    fn release(&mut self) {}
}

/// 执行一次命令。管道由本模块接管；调用方只管准备命令行。
pub async fn run(command: Command, expiration: ExecExpiration) -> Result<ExecResult, ExecError> {
    let started = std::time::Instant::now();
    let (child, tree) = spawn(command)?;
    drive(child, tree, expiration, started).await
}

#[cfg(unix)]
use unix::spawn;
#[cfg(windows)]
use windows::spawn;

/// 等子进程退出，正常退出后收齐输出。
async fn drive<T: ProcessTree>(
    mut child: tokio::process::Child,
    mut tree: T,
    expiration: ExecExpiration,
    started: std::time::Instant,
) -> Result<ExecResult, ExecError> {
    let stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| ExecError::Failed("取子进程 stdout 管道失败".to_string()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| ExecError::Failed("取子进程 stderr 管道失败".to_string()))?;
    let mut stdout_task = tokio::spawn(capture::read_stream(stdout_pipe, OUTPUT_BYTES_CAP));
    let mut stderr_task = tokio::spawn(capture::read_stream(stderr_pipe, OUTPUT_BYTES_CAP));

    let timeout = expiration.timeout();
    let expiration_wait = expiration.wait_with_outcome();
    tokio::pin!(expiration_wait);

    let status = tokio::select! {
        status = child.wait() => status
            .map_err(|err| ExecError::Failed(format!("等待子进程退出失败：{err}")))?,
        outcome = &mut expiration_wait => {
            // 取消先礼后兵：给认 SIGTERM 的进程一点时间自己清理（lock 文件、临时文件），
            // 超时则不再等——用户已经等满整个上限了。
            let cancelled = matches!(outcome, ExecExpirationOutcome::Cancelled);
            if cancelled && tree.terminate_gracefully() {
                match tokio::time::timeout(CANCELLATION_GRACE, child.wait()).await {
                    Ok(status) => {
                        status.map_err(|err| {
                            ExecError::Failed(format!("等待子进程退出失败：{err}"))
                        })?;
                        // 根进程自己退了，但组内后代可能还活着：补一刀整组。
                        tree.terminate();
                    }
                    Err(_) => {
                        tree.terminate();
                        let _ = child.start_kill();
                        let _ = child.wait().await;
                    }
                }
            } else {
                tree.terminate();
                let _ = child.start_kill();
                let _ = child.wait().await;
            }
            // 丢下已读输出是有意的：为了保留它去等 reader 收尾，会把「立刻取消」拖成两秒。
            stdout_task.abort();
            stderr_task.abort();
            return Err(match outcome {
                ExecExpirationOutcome::TimedOut => ExecError::TimedOut {
                    duration_ms: timeout.as_millis().min(u64::MAX as u128) as u64,
                },
                ExecExpirationOutcome::Cancelled => ExecError::Cancelled,
            });
        }
    };

    // 根进程已退出：先释放作业对象，杀掉还持着继承管道的后代，读任务才能读到 EOF。
    tree.release();
    let stdout = capture::await_output(&mut stdout_task, IO_DRAIN_TIMEOUT)
        .await
        .map_err(|err| ExecError::Failed(format!("读取 stdout 失败：{err}")))?;
    let stderr = capture::await_output(&mut stderr_task, IO_DRAIN_TIMEOUT)
        .await
        .map_err(|err| ExecError::Failed(format!("读取 stderr 失败：{err}")))?;

    Ok(ExecResult {
        ok: status.success(),
        exit_code: status.code().unwrap_or(-1),
        stdout,
        stderr,
        duration_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
    })
}
