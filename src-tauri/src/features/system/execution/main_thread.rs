// 本文件被 `execution.rs` 以 include! 拼进 main.rs 同一作用域，不要再重复 `use`
// 已在 crate 根导入的类型（例如 `OnceLock`），否则 E0252。

/// 主线程（Windows 上即 Tauri 的 OS 消息循环线程）的 id。
///
/// 只用于运行时守卫：`offload_blocking` 在 debug 构建里断言自己没跑在主线程上，
/// 这是「某个命令漏改、仍在主线程做阻塞 IO」唯一能被机械发现的时机。
static MAIN_THREAD_ID: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// 记录当前线程为主线程。只在 `main()` 的最开头调用一次；重复调用无副作用。
fn record_main_thread() {
    let _ = MAIN_THREAD_ID.set(std::thread::current().id());
}

/// 把一段阻塞工作交给 blocking 线程池，主线程只等结果。
///
/// 所有迁移后的命令统一走这里，不直接裸写 `spawn_blocking`：线程守卫与 `JoinError`
/// 映射只维护这一处（R10）。闭包必须 `'static + Send`，不能借用 `State`；需要
/// `AppState` 时 move `state.inner().clone()` 进来，std 锁 guard 不能跨 `.await`。
async fn offload_blocking<T, F>(name: &'static str, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    offload_blocking_with_error(name, f).await
}

/// 同 `offload_blocking`，但错误类型由调用方指定。
///
/// 结构化错误命令走这里：`offload_blocking` 把错误固定成 `String`，结构化错误为了穿过
/// 这层只能先转成文案、分类随之丢失。线程守卫与 `JoinError` 映射仍只维护在这一处。
async fn offload_blocking_with_error<T, E, F>(name: &'static str, f: F) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + 'static + From<String>,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        // 运行时正证：debug 构建下一次错漏调用即报出命令名，验收时 grep 该关键字必须为 0。
        if let Some(main_thread) = MAIN_THREAD_ID.get() {
            let current = std::thread::current().id();
            if *main_thread == current {
                runtime_log_error(format!(
                    "[线程守卫] 违规 命令={name} 线程=main：阻塞任务仍在主线程执行"
                ));
                debug_assert_ne!(
                    current, *main_thread,
                    "offload_blocking 的阻塞任务不能跑在主线程上：{name}"
                );
            }
        }
        f()
    })
    .await
    // panic 被限制在 blocking 线程，任务异常归到调用方错误类型的内部缺陷一类。
    .map_err(|err| E::from(format!("{name} 任务异常：{err}")))?
}
