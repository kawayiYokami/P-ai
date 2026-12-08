#[cfg(target_os = "windows")]
#[link(name = "ntdll")]
extern "system" {
    fn NtResumeProcess(process_handle: *mut std::ffi::c_void) -> i32;
}

#[cfg(target_os = "windows")]
/// 恢复一个以 `CREATE_SUSPENDED` 创建的进程：打开句柄，让它整体继续执行。
fn exec_windows_resume_process(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

    let process = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid) };
    if process.is_null() {
        return Err(format!("OpenProcess 失败 pid={pid}"));
    }
    let status = unsafe { NtResumeProcess(process) };
    unsafe {
        let _ = CloseHandle(process);
    }
    if status < 0 {
        return Err(format!("恢复进程执行失败 pid={pid}：NTSTATUS {status:#x}"));
    }
    Ok(())
}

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
/// 给用户命令套上 UTF-8 环境：控制台代码页、Python 编码、powershell 的输入输出编码。
fn exec_windows_wrap_command_for_shell(shell: &TerminalShellProfile, command: &str) -> String {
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

#[cfg(all(test, target_os = "windows"))]
mod exec_windows_command_tests {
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
}
