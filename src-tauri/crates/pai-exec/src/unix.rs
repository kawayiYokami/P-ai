//! Unix：让 shell 自成进程组，超时或取消时对整组发信号。

use tokio::process::Child;
use tokio::process::Command;

use crate::ExecError;
use crate::ProcessTree;

/// 由进程组托管的进程树。
pub(crate) struct GroupTree {
    /// 进程组在轮次注册表里的登记；正常结束时必须摘掉，否则注册表留着旧 pgid，
    /// 而 pgid 会被系统复用，之后那一轮点停止就可能误杀别人。
    registration: Option<crate::TreeRegistration>,
    pid: Option<u32>,
}

impl ProcessTree for GroupTree {
    fn terminate(&mut self) {
        signal_group(self.pid, libc::SIGKILL);
    }

    fn terminate_gracefully(&mut self) -> bool {
        signal_group(self.pid, libc::SIGTERM)
    }

    fn release(&mut self) {
        self.registration.take();
    }
}

/// 向整组发信号，返回是否送达。组已退出（ESRCH）不算失败，也不算告警。
fn signal_group(pid: Option<u32>, signal: libc::c_int) -> bool {
    let Some(pid) = pid else {
        return false;
    };
    // 负 PID 向整组广播。
    if unsafe { libc::kill(-(pid as i32), signal) } == 0 {
        return true;
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() != Some(libc::ESRCH) {
        crate::warn(&format!("[系统] 进程组信号发送失败 进程={pid}: {err}"));
    }
    false
}

pub(crate) fn spawn(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, GroupTree), ExecError> {
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    command.stdin(std::process::Stdio::null());
    spawn_with_tree(command, killer)
}

/// 交互式启动：stdin/stdout/stderr 都用管道（PTC 需要双向 stdio）。
pub(crate) fn spawn_interactive(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, GroupTree), ExecError> {
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    command.stdin(std::process::Stdio::piped());
    spawn_with_tree(command, killer)
}

fn spawn_with_tree(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, GroupTree), ExecError> {
    command.kill_on_drop(true);
    // 自成进程组，超时或取消时能对整组发信号。
    command.process_group(0);
    // Linux：宿主进程消失时给 shell 补一刀，不留孤儿。
    //
    // 两条边界：只作用于直接子进程（`PR_SET_PDEATHSIG` 不跨 fork，后代靠进程组兜）；
    // 绑的是创建子进程的那个线程而非进程——这段必须留在 async 运行时线程上执行，
    // 迁进 `spawn_blocking` 之类的可回收线程池会让正常跑着的命令被误杀。
    #[cfg(target_os = "linux")]
    {
        let parent_pid = unsafe { libc::getpid() };
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // fork 与 prctl 之间父进程可能已经退出，再复核一次。
                if libc::getppid() != parent_pid {
                    libc::raise(libc::SIGTERM);
                }
                Ok(())
            });
        }
    }

    let child = command
        .spawn()
        .map_err(|err| ExecError::Failed(format!("拉起进程失败：{err}")))?;
    let pid = child.id();
    // 把进程组登记进轮次强杀表：停止方直接对整组发 SIGKILL，不必等这个 future 被调度到。
    let registration = match (killer, pid) {
        (Some(killer), Some(pid)) => Some(killer.register(pid as usize)),
        _ => None,
    };
    Ok((
        child,
        GroupTree {
            registration,
            pid,
        },
    ))
}
