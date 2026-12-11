/// 执行层错误：调用方按变体分流，不解析文案。
///
/// 变体就是判据（R6）：`Cancelled` 交给工具层走「被用户打断」收口，`TimedOut` 如实回报超时，
/// `Failed` 是命令压根没跑成。文案只在 `message()` 里生成一次。
#[derive(Debug)]
enum ExecutionError {
    /// 调用方主动取消（用户点了停止）。
    Cancelled,
    /// 超时终止。
    TimedOut { duration_ms: u64 },
    /// 命令没有产出结果：拉起失败、管道失败、或 cwd 未通过会话工作区校验。
    Failed(String),
}

impl ExecutionError {
    /// 面向用户的错误文案。判据在变体上，文案只在这里生成一次（R6）。
    fn message(&self) -> String {
        match self {
            Self::Cancelled => "terminal_exec 已被用户取消".to_string(),
            Self::TimedOut { duration_ms } => {
                format!("terminal_exec timed out after {duration_ms}ms")
            }
            Self::Failed(detail) => detail.clone(),
        }
    }
}

/// 把 crate 的失败原因接到工具层的口径上。
fn execution_error_from(error: pai_exec::ExecError) -> ExecutionError {
    match error {
        pai_exec::ExecError::Cancelled => ExecutionError::Cancelled,
        pai_exec::ExecError::TimedOut { duration_ms } => ExecutionError::TimedOut { duration_ms },
        pai_exec::ExecError::Failed(detail) => ExecutionError::Failed(detail),
    }
}

tokio::task_local! {
    /// 当前异步任务链上生效的取消令牌：一次前台工具调用一个。
    ///
    /// 由工具循环用 `EXEC_CANCELLATION_TOKEN.scope(...)` 挂上，前台 exec 读到它才构造出
    /// `ExecExpiration::TimeoutOrCancellation`；读不到（内部 helper、单测）就退化成纯超时。
    ///
    /// `task_local` 不跨 `tokio::spawn`：这条调用链里禁止 spawn 出需要取消的子任务，
    /// 需要跨任务就把 `token.clone()` 显式传过去，别指望它自己跟着走。
    static EXEC_CANCELLATION_TOKEN: tokio_util::sync::CancellationToken;
}

tokio::task_local! {
    /// 当前这一轮进程树的强杀句柄集合：与上面那个令牌**必须同一处挂载、同进同出**。
    ///
    /// 令牌只负责让 `pai_exec` 的 select 看到取消；而那个 select 要等持有它的 future
    /// 被调度到才会跑（真机上观测到过 26 秒只被 poll 3 次）。这个句柄集合是停止侧
    /// 直接下手的通道，不依赖任何协程配合。
    static EXEC_TOOL_KILLER: std::sync::Arc<pai_exec::ProcessTreeKiller>;
}

/// 取当前作用域的取消令牌；不在作用域内返回 `None`。
fn current_exec_cancellation_token() -> Option<tokio_util::sync::CancellationToken> {
    EXEC_CANCELLATION_TOKEN.try_with(|token| token.clone()).ok()
}

/// 取当前作用域的进程树强杀句柄集合；不在作用域内返回 `None`。
fn current_exec_tool_killer() -> Option<std::sync::Arc<pai_exec::ProcessTreeKiller>> {
    EXEC_TOOL_KILLER.try_with(|killer| killer.clone()).ok()
}

/// 纯超时：内部 helper（自检、review 的 git 读命令）用这一种。
fn exec_expiration_timeout_ms(timeout_ms: u64) -> pai_exec::ExecExpiration {
    pai_exec::ExecExpiration::Timeout(std::time::Duration::from_millis(timeout_ms.max(1)))
}

#[derive(Debug, Clone)]
struct ExecutionRequest {
    session_id: String,
    command: String,
    cwd: std::path::PathBuf,
    /// 终止条件：纯超时，或超时与取消先到先得。
    expiration: pai_exec::ExecExpiration,
    /// 本轮进程树的强杀句柄集合：给了就登记进 `pai_exec`，让停止方不必等协程被调度。
    tool_killer: Option<std::sync::Arc<pai_exec::ProcessTreeKiller>>,
    cwd_policy_exempt: bool,
}

type ExecutionResult = pai_exec::ExecResult;
