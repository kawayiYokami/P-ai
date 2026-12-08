#[cfg(target_os = "windows")]
/// 把 canonicalize 产物（`\\?\C:\...` / `\\?\UNC\...`）还原成进程可直接使用的普通路径。
/// 复用 policy 层的 UTF-16 归一化，避免 to_string_lossy 引入 U+FFFD 替换。
fn exec_windows_process_compatible_path(path: &std::path::Path) -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt as _;

    let wide = normalize_extended_prefix_wide(path);
    if wide.len() == 0 {
        return path.to_path_buf();
    }
    std::path::PathBuf::from(std::ffi::OsString::from_wide(&wide))
}

#[cfg(target_os = "windows")]
fn exec_windows_wrap_command_for_shell(
    shell: &TerminalShellProfile,
    command: &str,
) -> String {
    if matches!(shell.kind.as_str(), "powershell7" | "powershell5") {
        return format!(
            "$ErrorActionPreference='Continue'; try {{ [Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false); [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [Console]::OutputEncoding; chcp.com 65001 > $null; $env:PYTHONUTF8='1'; $env:PYTHONIOENCODING='utf-8'; {command} }} catch {{ Write-Error $_; $global:LASTEXITCODE = 1 }}; exit $(if ($null -eq $LASTEXITCODE) {{ 0 }} else {{ $LASTEXITCODE }})"
        );
    }
    if shell.kind == "git-bash" {
        return format!("chcp.com 65001 > /dev/null 2>&1; export LANG=en_US.UTF-8; export LC_ALL=en_US.UTF-8; export PYTHONUTF8=1; export PYTHONIOENCODING=utf-8; {command}");
    }
    command.to_string()
}

/// 唤醒 CREATE_SUSPENDED 创建的子进程主线程。
/// 进程入 job 前处于挂起状态，杜绝「先执行再入 job」的竞态；入 job 成功后恢复执行。
#[cfg(target_os = "windows")]
fn exec_windows_resume_primary_thread(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD,
        THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err("CreateToolhelp32Snapshot failed".to_string());
    }
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
    let mut thread_id = None;
    if unsafe { Thread32First(snapshot, &mut entry) } != 0 {
        loop {
            if entry.th32OwnerProcessID == pid {
                thread_id = Some(entry.th32ThreadID);
                break;
            }
            if unsafe { Thread32Next(snapshot, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe {
        CloseHandle(snapshot);
    }
    let Some(thread_id) = thread_id else {
        return Err(format!("找不到 pid={pid} 的主线程"));
    };
    let thread_handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id) };
    if thread_handle.is_null() {
        return Err(format!("OpenThread 失败 pid={pid} tid={thread_id}"));
    }
    let resume_count = unsafe { ResumeThread(thread_handle) };
    unsafe {
        CloseHandle(thread_handle);
    }
    if resume_count == u32::MAX {
        return Err(format!("ResumeThread 失败 pid={pid} tid={thread_id}"));
    }
    Ok(())
}

/// 有界等待 Windows reader 线程结束并取回输出；读取失败、join 失败都转成终端执行错误。
/// 带 deadline：调用方已尝试关闭管道后仍不结束（后代进程持有句柄）时，超时返回错误，
/// 避免超时路径自身永久挂起。
#[cfg(target_os = "windows")]
fn join_windows_reader(
    handle: std::thread::JoinHandle<Result<Vec<u8>, std::io::Error>>,
    name: &str,
    deadline: std::time::Instant,
) -> Result<Vec<u8>, String> {
    while !handle.is_finished() {
        if std::time::Instant::now() >= deadline {
            // reader 线程仍阻塞在 read_to_end（后代进程持有管道写端），无法强制取消。
            // 不能直接 drop JoinHandle 让线程脱离：把句柄交给收割线程去 join，
            // 收割线程与 reader 生命周期绑定——调用方已 kill 进程树，管道写端终会关闭，
            // reader EOF 后收割线程退出，不会跨调用累积。
            let reaper = std::thread::spawn(move || {
                let _ = handle.join();
            });
            let _ = reaper;
            return Err(format!("Join {name} reader thread timed out"));
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    match handle.join() {
        Ok(Ok(buf)) => Ok(buf),
        Ok(Err(err)) => Err(format!("terminal_exec read {name} failed: {err}")),
        Err(_) => Err(format!("Join {name} reader thread failed")),
    }
}

/// 装配 Windows 后端：挂起创建子进程 → 入 job → 恢复主线程 → 起 reader 线程。
/// 进程入 job 前不执行任何代码，从根上消除「先派生后代再入 job」的竞态。
#[cfg(target_os = "windows")]
struct SpawnedWindowsJob {
    child: std::process::Child,
    job: WindowsJobGuard,
    stdout_reader: std::thread::JoinHandle<Result<Vec<u8>, std::io::Error>>,
    stderr_reader: std::thread::JoinHandle<Result<Vec<u8>, std::io::Error>>,
    started: std::time::Instant,
}

#[cfg(target_os = "windows")]
fn exec_windows_spawn_and_assign_job(
    shell: &TerminalShellProfile,
    request: &ExecutionRequest,
) -> Result<SpawnedWindowsJob, String> {
    use std::io::Read as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

    let mut command_builder = std::process::Command::new(&shell.path);
    let cwd = exec_windows_process_compatible_path(&request.cwd);
    let wrapped_command = exec_windows_wrap_command_for_shell(shell, &request.command);
    command_builder.current_dir(&cwd);
    command_builder.stdout(std::process::Stdio::piped());
    command_builder.stderr(std::process::Stdio::piped());
    command_builder.stdin(std::process::Stdio::null());
    // 挂起创建：进程入 job 前不执行任何代码，从根上消除「先派生后代再入 job」的竞态
    command_builder.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    terminal_apply_windows_utf8_env(&mut command_builder);
    for arg in &shell.args_prefix {
        command_builder.arg(arg);
    }
    command_builder.arg(&wrapped_command);

    let mut child = command_builder
        .spawn()
        .map_err(|err| format!("terminal_exec windows command backend spawn failed: {err}"))?;

    // 进程尚处挂起，先入 job 再恢复：保证整棵进程树都受 kill-on-close 管辖
    // Keep process tree cleanup on timeout/exit, but do not cap child process count:
    // Git Bash bootstrap may spawn helper processes during startup.
    let job = WindowsJobGuard::create_kill_on_close()?;
    if let Err(err) = job.assign_raw_process_handle(
        child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE,
    ) {
        let _ = child.kill();
        return Err(format!("{}: pid={}", err, child.id()));
    }
    if let Err(err) = exec_windows_resume_primary_thread(child.id()) {
        let _ = child.kill();
        return Err(err);
    }

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "Capture child stdout failed.".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "Capture child stderr failed.".to_string())?;

    // 读取失败必须传播，不能静默忽略：调用方需要知道输出不完整
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::<u8>::new();
        stdout_pipe.read_to_end(&mut buf).map(|_| buf)
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = Vec::<u8>::new();
        stderr_pipe.read_to_end(&mut buf).map(|_| buf)
    });

    Ok(SpawnedWindowsJob {
        child,
        job,
        stdout_reader,
        stderr_reader,
        started: std::time::Instant::now(),
    })
}

/// 超时清理：drop job → kill 子进程 → 限时等待退出 → 有界回收 reader。
/// kill 后管道写端关闭，reader 线程应读到 EOF 结束；仍有后代持有句柄
/// 时线程不结束，用有界等待兜底并显式收集错误，避免自身永久挂起。
#[cfg(target_os = "windows")]
fn exec_windows_kill_and_collect_readers(
    spawned: SpawnedWindowsJob,
    timeout_ms: u64,
) -> Result<(), String> {
    let SpawnedWindowsJob {
        mut child,
        job,
        stdout_reader,
        stderr_reader,
        ..
    } = spawned;
    drop(job);
    let _ = child.kill();
    let cleanup_started = std::time::Instant::now();
    while cleanup_started.elapsed().as_millis() < READER_CLEANUP_TIMEOUT_MS as u128 {
        if child
            .try_wait()
            .map_err(|err| format!("terminal_exec cleanup try_wait failed: {err}"))?
            .is_some()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_millis(READER_CLEANUP_TIMEOUT_MS);
    let mut read_errors = Vec::<String>::new();
    if let Err(err) = join_windows_reader(stdout_reader, "stdout", deadline) {
        read_errors.push(err);
    }
    if let Err(err) = join_windows_reader(stderr_reader, "stderr", deadline) {
        read_errors.push(err);
    }
    let mut message = format!("terminal_exec timed out after {}ms", timeout_ms);
    if !read_errors.is_empty() {
        message.push_str(&format!("（{}）", read_errors.join("; ")));
    }
    Err(message)
}

/// 正常收尾：wait 子进程 → 关闭 job → 有界回收 reader → 构造结果。
/// 耗时包含两个 reader 的收尾等待：命令"完成"以输出收齐为准。
#[cfg(target_os = "windows")]
fn exec_windows_finish_normal_exit(
    spawned: SpawnedWindowsJob,
) -> Result<ExecutionResult, String> {
    let SpawnedWindowsJob {
        mut child,
        job,
        stdout_reader,
        stderr_reader,
        started,
    } = spawned;
    let status = child
        .wait()
        .map_err(|err| format!("terminal_exec wait failed: {err}"))?;
    // Important: close the job as soon as the root process exits so descendant
    // processes do not keep inherited stdout/stderr handles alive forever.
    drop(job);
    // 正常路径同样有界回收：保证在调用方视角 read 已完成，出错时给出明确错误
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_millis(READER_CLEANUP_TIMEOUT_MS);
    let stdout = join_windows_reader(stdout_reader, "stdout", deadline)?;
    let stderr = join_windows_reader(stderr_reader, "stderr", deadline)?;
    let duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;

    Ok(ExecutionResult {
        ok: status.success(),
        exit_code: status.code().unwrap_or(-1),
        stdout,
        stderr,
        duration_ms,
    })
}

#[cfg(target_os = "windows")]
fn exec_run_with_windows_job_backend_blocking(
    shell: &TerminalShellProfile,
    request: &ExecutionRequest,
    state: &AppState,
) -> Result<ExecutionResult, String> {
    let mut spawned = exec_windows_spawn_and_assign_job(shell, request)?;
    let timeout_ms = request.timeout_ms.max(1);
    loop {
        if let Some(_status) = spawned
            .child
            .try_wait()
            .map_err(|err| format!("terminal_exec try_wait failed: {err}"))?
        {
            break;
        }
        // 用户打断：阻塞循环自己比对本轮号。spawn_blocking 不可取消，轮次侧的赛跑
        // 只能丢弃 JoinHandle，停不了这里；号是启动时随身带走的，轮次收尾摘登记也不影响。
        if !request.stop_request_ids.is_empty()
            && round_stop_requested(state, &request.stop_request_ids)
        {
            let _ = exec_windows_kill_and_collect_readers(spawned, timeout_ms);
            return Err(TERMINAL_EXEC_ABORTED.to_string());
        }
        if spawned.started.elapsed().as_millis() >= timeout_ms as u128 {
            return Err(match exec_windows_kill_and_collect_readers(spawned, timeout_ms) {
                Ok(()) => format!("terminal_exec timed out after {}ms", timeout_ms),
                Err(err) => err,
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    exec_windows_finish_normal_exit(spawned)
}

#[cfg(target_os = "windows")]
async fn exec_run_with_windows_job_backend(
    shell: &TerminalShellProfile,
    request: &ExecutionRequest,
    state: AppState,
) -> Result<ExecutionResult, String> {
    let shell = shell.clone();
    let request = request.clone();
    tokio::task::spawn_blocking(move || {
        exec_run_with_windows_job_backend_blocking(&shell, &request, &state)
    })
    .await
    .map_err(|err| format!("Join windows command backend worker failed: {err}"))?
}

#[cfg(all(test, target_os = "windows"))]
mod exec_windows_backend_tests {
    use super::*;

    #[test]
    fn powershell_wrapper_should_enable_utf8_before_user_command() {
        let shell = TerminalShellProfile {
            kind: "powershell7".to_string(),
            path: "pwsh.exe".to_string(),
            args_prefix: vec!["-NoProfile".to_string(), "-Command".to_string()],
        };
        let wrapped = exec_windows_wrap_command_for_shell(&shell, "Write-Output 'hi'");
        assert!(wrapped.contains("InputEncoding"));
        assert!(wrapped.contains("OutputEncoding"));
        assert!(wrapped.contains("chcp.com 65001"));
        assert!(wrapped.contains("PYTHONUTF8"));
        assert!(wrapped.contains("PYTHONIOENCODING"));
        assert!(wrapped.contains("Write-Output 'hi'"));
    }

    #[test]
    fn git_bash_wrapper_should_export_utf8_locale() {
        let shell = TerminalShellProfile {
            kind: "git-bash".to_string(),
            path: "bash.exe".to_string(),
            args_prefix: vec!["-lc".to_string()],
        };
        let wrapped = exec_windows_wrap_command_for_shell(&shell, "echo hi");
        assert!(wrapped.contains("chcp.com 65001"));
        assert!(wrapped.contains("LANG=en_US.UTF-8"));
        assert!(wrapped.contains("LC_ALL=en_US.UTF-8"));
        assert!(wrapped.contains("PYTHONUTF8=1"));
        assert!(wrapped.contains("PYTHONIOENCODING=utf-8"));
        assert!(wrapped.ends_with("echo hi"));
    }

    #[tokio::test]
    async fn user_interrupt_kills_exec_child_and_returns_promptly() {
        // 回归：前台 exec 跑在不可取消的 spawn_blocking 里，轮次赛跑丢弃 JoinHandle
        // 停不了它。后端阻塞循环必须自己查停止信号，命中即 kill 进程树并立刻返回，
        // 绝不等命令跑到 timeout。
        let state = crate::tests::test_chat_runtime_state();
        let conversation_id = "conversation-exec-abort";
        let chat_key = format!("agent-exec::{conversation_id}");
        register_inflight_chat_abort_handle(
            &state,
            &chat_key,
            "req-exec-abort",
            "assistant-exec-abort",
        )
        .expect("登记本轮");

        // 命令若跑完会写 marker；打断必须让进程在写出它之前就被杀。
        let marker =
            std::env::temp_dir().join(format!("pai-exec-abort-marker-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&marker);

        let stop_state = state.clone();
        let stop_key = chat_key.clone();
        let stop_conversation = conversation_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            request_stop_inflight_chat_round(&stop_state, &stop_key, &stop_conversation)
                .expect("发送结束信号");
        });

        let shell = TerminalShellProfile {
            kind: "cmd".to_string(),
            path: "cmd.exe".to_string(),
            args_prefix: vec!["/C".to_string()],
        };
        // ping -n 4 制造约 3 秒阻塞；结束后才写 marker。
        let request = ExecutionRequest {
            session_id: chat_key.clone(),
            command: format!(
                "ping -n 4 127.0.0.1 >nul & echo done > \"{}\"",
                marker.to_string_lossy()
            ),
            cwd: std::env::temp_dir(),
            timeout_ms: 60_000,
            cwd_policy_exempt: true,
            stop_request_ids: vec!["req-exec-abort".to_string()],
        };

        let started = std::time::Instant::now();
        let result = exec_run_with_windows_job_backend(&shell, &request, state.clone()).await;
        let elapsed = started.elapsed();

        let err = result.expect_err("打断必须提前返回错误");
        assert_eq!(err, TERMINAL_EXEC_ABORTED, "必须返回打断哨兵，实际: {err}");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "打断应在 2 秒内生效，实际 {elapsed:?}"
        );

        // 必须等 ping 自然跑完的时间再断言，否则「命令还在跑」与「命令已被杀」都看不到 marker。
        tokio::time::sleep(std::time::Duration::from_millis(3_500)).await;
        assert!(!marker.exists(), "命令不应跑到写出 marker");
        let _ = std::fs::remove_file(&marker);
    }

    #[tokio::test]
    async fn interrupt_still_works_after_round_is_unregistered() {
        // 回归：判据必须是「本轮自己带的号」，不能按会话反查在跑登记。
        // 轮次收尾会先摘登记再走完收尾，那之后按会话已经查不到任何号——
        // 旧写法在这里恒为「没被要求停」，命令一路跑到超时。
        let state = crate::tests::test_chat_runtime_state();
        let chat_key = "agent-exec::conv-unregistered";
        register_inflight_chat_abort_handle(&state, chat_key, "req-u1", "assistant-u1")
            .expect("登记本轮");
        let round_ids = inflight_round_request_ids(&state, chat_key);
        assert!(!round_ids.is_empty(), "必须取到本轮号");

        // 模拟轮次收尾：摘掉在跑登记（收尾不再清停号），此后按会话反查必为空。
        unregister_inflight_chat_round(&state, chat_key, &round_ids);
        assert!(
            inflight_round_request_ids_by_conversation(&state, "conv-unregistered").is_empty(),
            "前提：摘登记后按会话已查不到号"
        );

        // 停止方仍然把这一轮的号记进待停列表。
        mark_round_stop_requested(&state, &round_ids).expect("记下停止号");

        let marker = std::env::temp_dir().join(format!(
            "pai-exec-abort-unregistered-{}.txt",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&marker);
        let shell = TerminalShellProfile {
            kind: "cmd".to_string(),
            path: "cmd.exe".to_string(),
            args_prefix: vec!["/C".to_string()],
        };
        let request = ExecutionRequest {
            session_id: chat_key.to_string(),
            command: format!(
                "ping -n 4 127.0.0.1 >nul & echo done > \"{}\"",
                marker.to_string_lossy()
            ),
            cwd: std::env::temp_dir(),
            timeout_ms: 60_000,
            cwd_policy_exempt: true,
            stop_request_ids: round_ids,
        };

        let started = std::time::Instant::now();
        let err = exec_run_with_windows_job_backend(&shell, &request, state.clone())
            .await
            .expect_err("摘登记之后仍然必须能打断");
        assert_eq!(err, TERMINAL_EXEC_ABORTED, "实际: {err}");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "应在 2 秒内生效，实际 {:?}",
            started.elapsed()
        );
        tokio::time::sleep(std::time::Duration::from_millis(3_500)).await;
        assert!(!marker.exists(), "命令不应跑到写出 marker");
        let _ = std::fs::remove_file(&marker);
    }
}