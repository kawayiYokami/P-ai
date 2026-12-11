#[derive(Debug, Clone, Copy)]
struct ExecutionManager;

impl ExecutionManager {
    fn from_state(_state: &AppState) -> Self {
        Self
    }

    async fn run(
        &self,
        state: &AppState,
        request: ExecutionRequest,
    ) -> Result<ExecutionResult, ExecutionError> {
        // Defense in depth: backend entrance re-checks cwd policy unless the
        // request is explicitly exempt. The exempt path is for trusted callers
        // that already resolved cwd through their own workspace checks.
        if !request.cwd_policy_exempt {
            assert_cwd_allowed(state.clone(), request.session_id.clone(), request.cwd.clone())
                .await
                .map_err(ExecutionError::Failed)?;
        }
        let runtime_shell = terminal_shell_for_state(state);
        let command = exec_build_command(&runtime_shell, &request);
        pai_exec::run(command, request.expiration, request.tool_killer.clone())
            .await
            .map_err(execution_error_from)
    }
}

/// 按 shell 类型备好命令行；起进程、等退出、杀树都交给 `pai_exec`。
fn exec_build_command(
    shell: &TerminalShellProfile,
    request: &ExecutionRequest,
) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(&shell.path);
    for arg in &shell.args_prefix {
        command.arg(arg);
    }
    #[cfg(target_os = "windows")]
    {
        command.current_dir(exec_windows_process_compatible_path(&request.cwd));
        terminal_apply_windows_utf8_env(&mut command);
        command.arg(exec_windows_wrap_command_for_shell(shell, &request.command));
    }
    #[cfg(not(target_os = "windows"))]
    {
        command.current_dir(&request.cwd);
        command.arg(&request.command);
    }
    command
}

/// 在会话工作区里跑一条命令。
///
/// `expiration` 是「命令自己收口」的条件：调用方给纯超时（内部 helper）或超时+取消令牌
/// （前台 exec）。`tool_killer` 是「别人替它收口」的通道：给了就登记进 `pai_exec`，
/// 停止方不必等这个 future 被调度到也能杀掉整棵树。
/// 执行层不认识会话、轮次、请求号，也不查任何登记表。
async fn run_command_in_workspace(
    state: &AppState,
    session_id: &str,
    command: &str,
    cwd: &std::path::Path,
    expiration: pai_exec::ExecExpiration,
    tool_killer: Option<std::sync::Arc<pai_exec::ProcessTreeKiller>>,
    cwd_policy_exempt: bool,
) -> Result<ExecutionResult, ExecutionError> {
    let manager = ExecutionManager::from_state(state);
    let request = ExecutionRequest {
        session_id: session_id.to_string(),
        command: command.to_string(),
        cwd: cwd.to_path_buf(),
        expiration,
        tool_killer,
        cwd_policy_exempt,
    };
    manager.run(state, request).await
}
