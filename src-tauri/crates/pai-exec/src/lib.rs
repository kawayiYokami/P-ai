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

static TRACE_HANDLER: OnceLock<fn(&str)> = OnceLock::new();

/// 接上宿主的日志出口。不接也能跑，只是丢弃告警。
pub fn set_warn_handler(handler: fn(&str)) {
    let _ = WARN_HANDLER.set(handler);
}

/// 接上宿主的观测出口（信息级）。
///
/// 与告警分开：观测是用来定位「这几十秒花在哪」的，不该出现在只筛告警的通道里，
/// 也不该让宿主把它当异常处理。
pub fn set_trace_handler(handler: fn(&str)) {
    let _ = TRACE_HANDLER.set(handler);
}

pub(crate) fn warn(message: &str) {
    if let Some(handler) = WARN_HANDLER.get() {
        handler(message);
    }
}

fn trace(message: &str) {
    if let Some(handler) = TRACE_HANDLER.get() {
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

/// 一轮里在飞进程树的强杀句柄集合。
///
/// **为什么需要它：「杀进程」不能依赖 async 链被调度到。** 取消令牌那条路要等持有它的
/// future 被 poll 一次才会走到 `terminate()`；一旦那个 future 被饿住（真机上观测到过
/// 26 秒只被 poll 3 次），进程就一直活到命令自己结束。这里把强杀句柄单独交出去：停止方
/// 拿 `terminate_all()` 直接下手，不需要任何协程配合。
///
/// 归属是「一轮一个实例」，不做全局键表：调用方把它挂在轮次登记上，停止侧按轮次取。
/// 这样不存在「身份算错、杀到别的会话」的可能。
#[derive(Debug)]
pub struct ProcessTreeKiller {
    handles: std::sync::Mutex<Vec<usize>>,
}

impl ProcessTreeKiller {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            handles: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// 强杀名下所有进程树。
    ///
    /// 幂等：打空不致命。Windows 上对已空的 Job 调 `TerminateJobObject` 仍返回成功，
    /// Unix 上 `ESRCH` 也只是「这一组已经没了」。所以停止侧可以无条件、重复地打。
    pub fn terminate_all(&self) {
        // 锁外执行系统调用：遍历期间不该握着这把锁。
        let handles: Vec<usize> = match self.handles.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        for raw in handles {
            terminate_raw(raw);
        }
    }

    fn register(self: &std::sync::Arc<Self>, raw: usize) -> TreeRegistration {
        if let Ok(mut guard) = self.handles.lock() {
            guard.push(raw);
        }
        TreeRegistration {
            killer: self.clone(),
            raw,
        }
    }
}

/// 从注册表摘掉一份强杀句柄，并关掉这份副本。
///
/// **必须真的 Drop。** Windows 上作业对象只在最后一个句柄关闭时才按
/// `KILL_ON_JOB_CLOSE` 杀掉残余后代；注册表若留着一份没关的副本，正常结束的路径就会
/// 漏杀还握着管道的后代。
pub struct TreeRegistration {
    killer: std::sync::Arc<ProcessTreeKiller>,
    raw: usize,
}

impl Drop for TreeRegistration {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.killer.handles.lock() {
            guard.retain(|handle| *handle != self.raw);
        }
        release_raw(self.raw);
    }
}

#[cfg(windows)]
fn terminate_raw(raw: usize) {
    use windows_sys::Win32::System::JobObjects::TerminateJobObject;
    if unsafe { TerminateJobObject(raw as windows_sys::Win32::Foundation::HANDLE, 1) } == 0 {
        let err = std::io::Error::last_os_error();
        warn(&format!("[系统] 强杀作业对象失败 error={err}"));
    }
}

#[cfg(unix)]
fn terminate_raw(raw: usize) {
    let pid = raw as i32;
    if unsafe { libc::kill(-pid, libc::SIGKILL) } != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::ESRCH) {
            warn(&format!("[系统] 强杀进程组失败 进程组={pid}: {err}"));
        }
    }
}

#[cfg(windows)]
fn release_raw(raw: usize) {
    use windows_sys::Win32::Foundation::CloseHandle;
    unsafe {
        let _ = CloseHandle(raw as windows_sys::Win32::Foundation::HANDLE);
    }
}

/// Unix 上「强杀句柄」就是进程组 id，没有内核句柄可关。
#[cfg(unix)]
fn release_raw(_raw: usize) {}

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
pub(crate) trait ProcessTree: Send {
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

/// 交互式子进程：三路 stdio 都是管道，由调用方接管读写与退出等待。
///
/// 与 [`run`] 的区别：`run` 会接管 stdio 并在命令结束时收齐输出；需要双向管道
/// （NDJSON 协议驱动的长驻子进程）时用 [`spawn_tree_process`]。
/// 取消/超时路径先调 [`TreeProcess::terminate`]，正常结束调 [`TreeProcess::release`]；
/// 未显式 `release` 就被丢弃时，`Drop` 会兜底 `terminate` + `release` 清掉整棵树。
pub struct TreeProcess {
    pub child: tokio::process::Child,
    tree: Box<dyn ProcessTree>,
    released: bool,
}

impl TreeProcess {
    /// 强杀整棵进程树（超时或取消路径用）。
    pub fn terminate(&mut self) {
        if self.released {
            return;
        }
        self.tree.terminate();
    }

    /// 先礼后兵的第一步：让认信号的进程自己收尾。返回 `false` 表示该平台只能硬杀。
    pub fn terminate_gracefully(&mut self) -> bool {
        if self.released {
            return false;
        }
        self.tree.terminate_gracefully()
    }

    /// 正常结束后的收尾：释放作业对象或摘除进程组登记，让残余后代被一起带走。
    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.tree.release();
        self.released = true;
    }
}

impl Drop for TreeProcess {
    fn drop(&mut self) {
        // 正常路径会先调 `release()`；没走正常路径（future 被丢弃/panic）时
        // 必须连后代一起杀，不能只让 `kill_on_drop` 杀直接子进程。
        if !self.released {
            self.tree.terminate();
            self.tree.release();
        }
    }
}

/// 以交互式 stdio（stdin/stdout/stderr 全管道）启动子进程，并接入轮次强杀表。
///
/// 不等待退出、不收齐输出：管道由调用方自行读写。`killer` 给了就把整棵树的
/// 强杀句柄登记进去，停止方不必等 future 被调度到也能直接杀掉。
pub fn spawn_tree_process(
    command: Command,
    killer: Option<&std::sync::Arc<ProcessTreeKiller>>,
) -> Result<TreeProcess, ExecError> {
    #[cfg(unix)]
    let (child, tree) = unix::spawn_interactive(command, killer)?;
    #[cfg(windows)]
    let (child, tree) = windows::spawn_interactive(command, killer)?;
    Ok(TreeProcess {
        child,
        tree: Box::new(tree),
        released: false,
    })
}

/// 执行一次命令。管道由本模块接管；调用方只管准备命令行。
///
/// `killer` 是轮次级的强杀句柄集合：给了就在起进程后把整棵树的强杀句柄登记进去，
/// 让停止方不必等这个 future 被调度到也能杀掉进程树。给了 `None` 就只有「超时/取消
/// 令牌」这一条路。
pub async fn run(
    command: Command,
    expiration: ExecExpiration,
    killer: Option<std::sync::Arc<ProcessTreeKiller>>,
) -> Result<ExecResult, ExecError> {
    let started = std::time::Instant::now();
    let (child, tree) = spawn(command, killer.as_ref())?;
    // 观测：这一行与「exec 进入」之间若隔着秒级，说明慢在子进程起来之前（同步准备），
    // 不是慢在调度，也不是慢在命令本身。
    trace("exec 子进程已启动");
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
