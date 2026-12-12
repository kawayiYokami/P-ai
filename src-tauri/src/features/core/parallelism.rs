// 进程级并发上限口径。
//
// 各处并发池（会话调度认领、记忆检索 worker）共用同一个上限：逻辑处理器（含超线程）× 2。
// 只读一次机器信息，之后走缓存——`available_parallelism` 每次调用都要问一次系统。

/// 并发上限：逻辑处理器数（含超线程）× 2。
///
/// 取线程数而不是物理核心数：8 核 16 线程的机器按 8 算会砍掉一半。
pub(crate) fn cpu_concurrency_limit() -> usize {
    static LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(4)
            .saturating_mul(2)
    })
}
