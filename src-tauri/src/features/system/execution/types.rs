/// reader 清理的共享超时（毫秒）：进程被终止后等待输出管道 EOF 的上限。
/// Windows 与 Unix 后端共用，防止后代进程持有管道写端时 reader 永久挂起。
const READER_CLEANUP_TIMEOUT_MS: u64 = 2_000;

/// 前台 exec 因用户打断被提前终止时后端返回的哨兵。
/// 工具层据此把它映射成 `CHAT_ABORTED_BY_USER_ERROR` 走「被打断」收口。
const TERMINAL_EXEC_ABORTED: &str = "terminal_exec aborted by user";

#[derive(Debug, Clone)]
struct ExecutionRequest {
    session_id: String,
    command: String,
    cwd: std::path::PathBuf,
    timeout_ms: u64,
    cwd_policy_exempt: bool,
    /// 本轮调度用过的请求号（本轮自己的那一串）。
    /// 阻塞型后端带着它自己比对「我这轮是否已被叫停」，不去查会话或登记表（空 = 不检查）。
    stop_request_ids: Vec<String>,
}

#[derive(Debug, Clone)]
struct ExecutionResult {
    ok: bool,
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    duration_ms: u64,
}