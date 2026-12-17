//! Windows：挂起创建 → 入作业对象 → 恢复执行，整棵树的回收交给作业对象。

use std::process::Stdio;

use tokio::process::Child;
use tokio::process::Command;
use windows_sys::Win32::Foundation::{CloseHandle, DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, CREATE_NO_WINDOW, CREATE_SUSPENDED,
};

use crate::ExecError;
use crate::ProcessTree;

#[link(name = "ntdll")]
extern "system" {
    fn NtResumeProcess(process_handle: HANDLE) -> i32;
}

/// 作业对象句柄：关闭即杀掉全部成员（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。
struct Job(HANDLE);

// 句柄只是内核对象索引，跨线程移动安全；关闭动作由 Drop 独占。
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Drop for Job {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// 由作业对象托管的进程树。
pub(crate) struct JobTree {
    /// **必须先于 `job` 关闭**：这是注册表里那份副本的摘除凭据。
    /// 两份句柄都关掉，作业对象才算「最后一个句柄关闭」，`KILL_ON_JOB_CLOSE`
    /// 才会把还活着的后代一起带走。字段顺序在这里是语义，不是排版。
    registration: Option<crate::TreeRegistration>,
    job: Option<Job>,
}

impl ProcessTree for JobTree {
    fn terminate(&mut self) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        if unsafe { TerminateJobObject(job.0, 1) } == 0 {
            crate::warn("[系统] 终止作业对象失败");
        }
    }

    fn release(&mut self) {
        // 正常结束：先关副本、再关原件，两步都在这里做完。
        // 若把副本留给 `release` 之后的 reader 收尾阶段，后代就一直不会被杀，
        // `capture::await_output` 会白等到 2 秒上限。
        self.registration.take();
        self.job.take();
    }
}

pub(crate) fn spawn(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, JobTree), ExecError> {
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    command.stdin(Stdio::null());
    spawn_with_tree(command, killer)
}

/// 交互式启动：stdin/stdout/stderr 都用管道（PTC 需要双向 stdio）。
pub(crate) fn spawn_interactive(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, JobTree), ExecError> {
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    command.stdin(Stdio::piped());
    spawn_with_tree(command, killer)
}

fn spawn_with_tree(
    mut command: Command,
    killer: Option<&std::sync::Arc<crate::ProcessTreeKiller>>,
) -> Result<(Child, JobTree), ExecError> {
    // Future 被丢弃时 tokio 杀掉直接子进程；整棵树由作业对象兜底。
    command.kill_on_drop(true);
    // 挂起创建：入作业之前子进程一条指令都不执行。
    command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);

    let child = command
        .spawn()
        .map_err(|err| ExecError::Failed(format!("拉起进程失败：{err}")))?;
    let process = child
        .raw_handle()
        .ok_or_else(|| ExecError::Failed("取不到子进程句柄（进程可能已退出）".to_string()))?
        as HANDLE;

    // 句柄就绪、子进程仍在挂起，下面三步之间不能有 await。
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return Err(ExecError::Failed("CreateJobObjectW 失败".to_string()));
    }
    let job = Job(raw);
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let configured = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if configured == 0 {
        return Err(ExecError::Failed("SetInformationJobObject 失败".to_string()));
    }
    if unsafe { AssignProcessToJobObject(job.0, process) } == 0 {
        return Err(ExecError::Failed("AssignProcessToJobObject 失败".to_string()));
    }
    let status = unsafe { NtResumeProcess(process) };
    if status < 0 {
        return Err(ExecError::Failed(format!(
            "恢复子进程执行失败：NTSTATUS {status:#x}"
        )));
    }

    // 复制一份作业句柄给轮次注册表：停止方据此直接 `TerminateJobObject`，
    // 不必等这个 future 被调度到（真机上观测到过 26 秒只被 poll 3 次）。
    let registration = match killer {
        Some(killer) => Some(register_job_handle(killer, job.0)?),
        None => None,
    };

    Ok((
        child,
        JobTree {
            registration,
            job: Some(job),
        },
    ))
}

/// 把作业句柄复制一份交给轮次注册表。
///
/// `dwDesiredAccess` 传 0 并配 `DUPLICATE_SAME_ACCESS`：要求与源句柄相同的权限。
/// 显式申请 `JOB_OBJECT_ALL_ACCESS` 会放大访问掩码，在部分受限句柄上直接失败——
/// 而且失败长得很像「复制成功但打不动」，排查时最费时间。
fn register_job_handle(
    killer: &std::sync::Arc<crate::ProcessTreeKiller>,
    job: HANDLE,
) -> Result<crate::TreeRegistration, ExecError> {
    let current = unsafe { GetCurrentProcess() };
    let mut duplicated: HANDLE = std::ptr::null_mut();
    let ok = unsafe {
        DuplicateHandle(
            current,
            job,
            current,
            &mut duplicated,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        return Err(ExecError::Failed(format!("复制作业对象句柄失败：{err}")));
    }
    Ok(killer.register(duplicated as usize))
}
