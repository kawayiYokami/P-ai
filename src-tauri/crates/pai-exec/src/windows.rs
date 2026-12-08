//! Windows：挂起创建 → 入作业对象 → 恢复执行，整棵树的回收交给作业对象。

use std::process::Stdio;

use tokio::process::Child;
use tokio::process::Command;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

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
pub(crate) struct JobTree(Option<Job>);

impl ProcessTree for JobTree {
    fn terminate(&mut self) {
        let Some(job) = self.0.as_ref() else {
            return;
        };
        if unsafe { TerminateJobObject(job.0, 1) } == 0 {
            crate::warn("[系统] 终止作业对象失败");
        }
    }

    fn release(&mut self) {
        // 关闭作业句柄即杀掉还活着的成员，读任务才能读到 EOF。
        self.0.take();
    }
}

pub(crate) fn spawn(mut command: Command) -> Result<(Child, JobTree), ExecError> {
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    command.stdin(Stdio::null());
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

    Ok((child, JobTree(Some(job))))
}
