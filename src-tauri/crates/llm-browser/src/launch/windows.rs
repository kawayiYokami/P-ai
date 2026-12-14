//! Windows 拉起：`CreateProcessW` + 继承句柄白名单 + 作业对象兜底。
//!
//! std 的 `Command` 只继承它自己登记的 stdio 句柄，传不进自定义管道；
//! 这里直接拿两个可继承管道端，经 `--remote-debugging-io-pipes` 告知浏览器。

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::ptr;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
    ResumeThread, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_NO_WINDOW, CREATE_SUSPENDED, EXTENDED_STARTUPINFO_PRESENT,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    STARTUPINFOEXW,
};

use super::{common_args, prepare_profile, LaunchOptions};
use crate::error::BrowserError;

/// 内核句柄的独占所有权；Drop 即关闭。
struct OwnedHandle(HANDLE);

// 句柄只是内核对象索引，移动与共享读取安全；关闭动作由 Drop 独占。
unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}

impl OwnedHandle {
    fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    fn into_raw(self) -> HANDLE {
        let handle = self.0;
        std::mem::forget(self);
        handle
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// 线程属性列表缓冲区；Drop 负责删除列表本体。
struct AttributeList {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    buffer: Vec<usize>,
    /// `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 保存数组指针。用 `Box` 保证返回 `AttributeList`
    /// 时数组地址不变，直到 `DeleteProcThreadAttributeList` 完成后才释放数组。
    handles: Box<[HANDLE; 2]>,
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.list) };
        let _ = (&self.buffer, &self.handles);
    }
}

pub(crate) struct ProcessHandle {
    process: OwnedHandle,
    job: OwnedHandle,
}

impl ProcessHandle {
    pub(crate) fn is_alive(&mut self) -> bool {
        unsafe { WaitForSingleObject(self.process.0, 0) == WAIT_TIMEOUT }
    }

    pub(crate) fn wait_for_exit(&mut self, timeout: Duration) -> bool {
        let millis = timeout.as_millis().min(u32::MAX as u128) as u32;
        unsafe { WaitForSingleObject(self.process.0, millis) == WAIT_OBJECT_0 }
    }

    pub(crate) fn kill(&mut self) {
        unsafe {
            let _ = TerminateJobObject(self.job.0, 1);
            let _ = TerminateProcess(self.process.0, 1);
        }
    }

    pub(crate) fn pid(&self) -> u32 {
        unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.process.0) }
    }
}

pub(crate) fn spawn(
    options: &LaunchOptions,
) -> Result<
    (
        ProcessHandle,
        Box<dyn Read + Send>,
        Box<dyn Write + Send>,
    ),
    BrowserError,
> {
    prepare_profile(options)?;
    let job = create_job()?;

    let (child_read, parent_write) = create_inheritable_pipe()?;
    let (parent_read, child_write) = create_inheritable_pipe()?;
    // 父端只留在本进程，必须关掉继承位，否则浏览器退出后读端等不到 EOF。
    make_non_inheritable(&parent_write)?;
    make_non_inheritable(&parent_read)?;

    let command_line = build_command_line(options, child_read.0, child_write.0);
    let mut attrs = build_attribute_list([child_read.0, child_write.0])?;

    let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.lpAttributeList = attrs.list;

    let application = wide(options.executable.as_os_str());
    let mut command = wide_str(&command_line);
    let mut process_info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let created = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            CREATE_NO_WINDOW | CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT,
            ptr::null(),
            ptr::null(),
            &startup.StartupInfo,
            &mut process_info,
        )
    };
    if created == 0 {
        let err = std::io::Error::last_os_error();
        return Err(BrowserError::Launch {
            path: options.executable.clone(),
            reason: format!("CreateProcessW 失败：{err}"),
        });
    }

    let process = OwnedHandle::new(process_info.hProcess);
    let thread = OwnedHandle::new(process_info.hThread);
    drop(child_read);
    drop(child_write);

    if unsafe { AssignProcessToJobObject(job.0, process.0) } == 0 {
        let err = std::io::Error::last_os_error();
        unsafe {
            let _ = TerminateProcess(process.0, 1);
        }
        return Err(BrowserError::Launch {
            path: options.executable.clone(),
            reason: format!("AssignProcessToJobObject 失败：{err}"),
        });
    }
    if unsafe { ResumeThread(thread.0) } == u32::MAX {
        let err = std::io::Error::last_os_error();
        unsafe {
            let _ = TerminateProcess(process.0, 1);
        }
        return Err(BrowserError::Launch {
            path: options.executable.clone(),
            reason: format!("ResumeThread 失败：{err}"),
        });
    }
    drop(thread);

    let reader: Box<dyn Read + Send> = Box::new(unsafe {
        File::from_raw_handle(parent_read.into_raw() as RawHandle)
    });
    let writer: Box<dyn Write + Send> = Box::new(unsafe {
        File::from_raw_handle(parent_write.into_raw() as RawHandle)
    });
    let _ = &mut attrs;
    Ok((
        ProcessHandle { process, job },
        reader,
        writer,
    ))
}

fn create_job() -> Result<OwnedHandle, BrowserError> {
    let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if raw.is_null() {
        return Err(BrowserError::Pipe {
            reason: format!(
                "CreateJobObjectW 失败：{}",
                std::io::Error::last_os_error()
            ),
        });
    }
    let job = OwnedHandle::new(raw);
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let configured = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if configured == 0 {
        return Err(BrowserError::Pipe {
            reason: format!(
                "SetInformationJobObject 失败：{}",
                std::io::Error::last_os_error()
            ),
        });
    }
    Ok(job)
}

/// 建一对可继承管道，返回 (读端, 写端)。
fn create_inheritable_pipe() -> Result<(OwnedHandle, OwnedHandle), BrowserError> {
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: ptr::null_mut(),
        bInheritHandle: 1,
    };
    let mut read: HANDLE = ptr::null_mut();
    let mut write: HANDLE = ptr::null_mut();
    let ok = unsafe { CreatePipe(&mut read, &mut write, &attributes, 0) };
    let _ = &mut attributes;
    if ok == 0 {
        return Err(BrowserError::Pipe {
            reason: format!("CreatePipe 失败：{}", std::io::Error::last_os_error()),
        });
    }
    Ok((OwnedHandle::new(read), OwnedHandle::new(write)))
}

fn make_non_inheritable(handle: &OwnedHandle) -> Result<(), BrowserError> {
    if unsafe { SetHandleInformation(handle.0, HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(BrowserError::Pipe {
            reason: format!(
                "SetHandleInformation 失败：{}",
                std::io::Error::last_os_error()
            ),
        });
    }
    Ok(())
}

fn build_attribute_list(handles: [HANDLE; 2]) -> Result<AttributeList, BrowserError> {
    let mut required: usize = 0;
    unsafe {
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut required);
    }
    if required == 0 {
        return Err(BrowserError::Pipe {
            reason: "InitializeProcThreadAttributeList 未返回缓冲大小".to_string(),
        });
    }
    let words = required.div_ceil(size_of::<usize>());
    let mut buffer = vec![0usize; words];
    let list = buffer.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
    if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut required) } == 0 {
        return Err(BrowserError::Pipe {
            reason: format!(
                "InitializeProcThreadAttributeList 失败：{}",
                std::io::Error::last_os_error()
            ),
        });
    }
    let attrs = AttributeList {
        list,
        buffer,
        handles: Box::new(handles),
    };
    if unsafe {
        UpdateProcThreadAttribute(
            attrs.list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            attrs.handles.as_ptr() as *const std::ffi::c_void,
            size_of::<[HANDLE; 2]>(),
            ptr::null_mut(),
            ptr::null(),
        )
    } == 0
    {
        return Err(BrowserError::Pipe {
            reason: format!(
                "UpdateProcThreadAttribute 失败：{}",
                std::io::Error::last_os_error()
            ),
        });
    }
    Ok(attrs)
}

fn build_command_line(options: &LaunchOptions, read: HANDLE, write: HANDLE) -> String {
    let mut args = common_args(options);
    args.push(format!(
        "--remote-debugging-io-pipes={},{}",
        read as usize, write as usize
    ));
    let mut command = quote_arg(&options.executable.to_string_lossy());
    for arg in args {
        command.push(' ');
        command.push_str(&quote_arg(&arg));
    }
    command
}

/// Windows 命令行转义（CommandLineToArgvW 规则）。
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
                out.push('\\');
            }
            '"' => {
                out.extend(std::iter::repeat('\\').take(backslashes + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    out.extend(std::iter::repeat('\\').take(backslashes));
    out.push('"');
    out
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn wide_str(value: &str) -> Vec<u16> {
    wide(OsStr::new(value))
}
