//! 系统 Python 解释器探测。
//!
//! 只用系统已装的 Python（不随包、不下载）：候选顺序 `python3` → `python` → `py -3`，
//! 每个候选真跑一次探测命令并解析 `major == 3 && minor >= 10` 与 `sys.executable`。
//! Windows 上 `%LOCALAPPDATA%\Microsoft\WindowsApps\` 下的 `python.exe` / `python3.exe` 是
//! Microsoft Store 占位 stub，启动前就按路径前缀判不可用，不交给它执行。
//!
//! 探测是同步实现，只能在 `offload_blocking` / `spawn_blocking` 线程上调用。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
pub const MIN_PYTHON_MAJOR: u32 = 3;
pub const MIN_PYTHON_MINOR: u32 = 10;

const PROBE_SCRIPT: &str =
    "import sys; print(sys.version_info[0], sys.version_info[1], sys.executable)";

/// 系统 Python 探测结果。判据在字段上，不解析 `reason` 文案。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonProbe {
    pub ok: bool,
    pub resolved_path: String,
    pub version: String,
    pub sys_executable: String,
    pub reason: String,
}

impl PythonProbe {
    fn unavailable(resolved_path: String, reason: impl Into<String>) -> Self {
        Self {
            ok: false,
            resolved_path,
            version: String::new(),
            sys_executable: String::new(),
            reason: reason.into(),
        }
    }
}

/// 可启动解释器的程序与前置参数（`py -3` 走 `leading_args = ["-3"]`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonInterpreter {
    pub program: PathBuf,
    pub leading_args: Vec<String>,
}

impl PythonInterpreter {
    pub fn from_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            leading_args: Vec::new(),
        }
    }

    pub fn with_leading_args(
        program: impl Into<PathBuf>,
        leading_args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            program: program.into(),
            leading_args: leading_args.into_iter().map(Into::into).collect(),
        }
    }
}

/// 探测自动候选链，返回第一个可用解释器与其探测结果。
pub fn detect_system_python_interpreter() -> Result<PythonInterpreter, String> {
    find_system_python().map(|(interpreter, _)| interpreter)
}

/// 探测自动候选链，只返回读回执（设置/状态展示用）。
pub fn detect_system_python() -> PythonProbe {
    match find_system_python() {
        Ok((_, probe)) => probe,
        Err(reason) => PythonProbe::unavailable(String::new(), reason),
    }
}

/// 探测用户手填的 Python 路径（不进入候选链、不做回落）。
pub fn probe_python(path: &Path) -> PythonProbe {
    let display = path.to_string_lossy().to_string();
    if is_windows_store_stub_path(path) {
        return PythonProbe::unavailable(
            display,
            "该路径是 Microsoft Store 的 Python 占位程序，请安装官方 Python 3.10+ 后再选",
        );
    }
    probe_interpreter(&PythonInterpreter::from_program(path))
}

/// 直接探测给定解释器调用方式（测试与候选链共用）。
pub fn probe_interpreter(interpreter: &PythonInterpreter) -> PythonProbe {
    let display = interpreter.program.to_string_lossy().to_string();
    if is_windows_store_stub_path(&interpreter.program) {
        return PythonProbe::unavailable(
            display,
            "该路径是 Microsoft Store 的 Python 占位程序，请安装官方 Python 3.10+ 后再选",
        );
    }
    let mut command = Command::new(&interpreter.program);
    command.args(&interpreter.leading_args);
    command.arg("-c").arg(PROBE_SCRIPT);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            return PythonProbe::unavailable(display, format!("无法启动 Python：{err}"));
        }
    };
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return PythonProbe::unavailable(
                        display,
                        format!("探测超时（{} 秒）", PROBE_TIMEOUT.as_secs()),
                    );
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return PythonProbe::unavailable(display, format!("等待 Python 退出失败：{err}"));
            }
        }
    };
    let mut stdout = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        let mut bytes = Vec::new();
        if pipe.read_to_end(&mut bytes).is_ok() {
            stdout = String::from_utf8_lossy(&bytes).to_string();
        }
    }
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let mut bytes = Vec::new();
        if pipe.read_to_end(&mut bytes).is_ok() {
            stderr = String::from_utf8_lossy(&bytes).to_string();
        }
    }
    if !status.success() {
        let detail = stderr.trim();
        let reason = if detail.is_empty() {
            format!("探测命令退出失败：exit={:?}", status.code())
        } else {
            format!("探测命令退出失败：exit={:?}，{detail}", status.code())
        };
        return PythonProbe::unavailable(display, reason);
    }
    let Some(line) = stdout.lines().map(str::trim).find(|line| !line.is_empty()) else {
        return PythonProbe::unavailable(display, "探测命令没有输出 Python 版本信息");
    };
    let mut parts = line.splitn(3, ' ');
    let major = parts.next().and_then(|value| value.parse::<u32>().ok());
    let minor = parts.next().and_then(|value| value.parse::<u32>().ok());
    let sys_executable = parts.next().unwrap_or("").trim().to_string();
    let (Some(major), Some(minor)) = (major, minor) else {
        return PythonProbe::unavailable(display, format!("无法解析 Python 版本输出：{line}"));
    };
    let version = format!("{major}.{minor}");
    if major != MIN_PYTHON_MAJOR || minor < MIN_PYTHON_MINOR {
        return PythonProbe::unavailable(
            display,
            format!("Python 版本过低：{version}（需 {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+）"),
        );
    }
    if sys_executable.is_empty() {
        return PythonProbe::unavailable(display, "探测结果缺少 sys.executable");
    }
    PythonProbe {
        ok: true,
        resolved_path: display,
        version,
        sys_executable,
        reason: String::new(),
    }
}

fn find_system_python() -> Result<(PythonInterpreter, PythonProbe), String> {
    let mut reasons = Vec::<String>::new();
    for (program, leading_args) in system_python_candidates() {
        let Some(resolved) = resolve_program_on_path(&program) else {
            reasons.push(format!("{program} 不在 PATH 中"));
            continue;
        };
        if is_windows_store_stub_path(&resolved) {
            reasons.push(format!(
                "{} 是 Microsoft Store 占位程序，已跳过",
                resolved.to_string_lossy()
            ));
            continue;
        }
        let interpreter = PythonInterpreter {
            program: resolved,
            leading_args: leading_args.iter().map(|arg| (*arg).to_string()).collect(),
        };
        let probe = probe_interpreter(&interpreter);
        if probe.ok {
            return Ok((interpreter, probe));
        }
        reasons.push(probe.reason);
    }
    Err(format!(
        "未找到可用的 Python 解释器（需 Python {MIN_PYTHON_MAJOR}.{MIN_PYTHON_MINOR}+）：{}",
        reasons.join("；")
    ))
}

fn system_python_candidates() -> Vec<(String, Vec<&'static str>)> {
    vec![
        ("python3".to_string(), Vec::new()),
        ("python".to_string(), Vec::new()),
        ("py".to_string(), vec!["-3"]),
    ]
}

fn resolve_program_on_path(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 || path.is_absolute() {
        return path.exists().then(|| path.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let extensions: Vec<String> = {
        let mut list: Vec<String> = std::env::var("PATHEXT")
            .ok()
            .map(|raw| {
                raw.split(';')
                    .map(|ext| ext.trim().to_ascii_lowercase())
                    .filter(|ext| !ext.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if list.is_empty() {
            list = vec![
                ".exe".to_string(),
                ".cmd".to_string(),
                ".bat".to_string(),
                ".com".to_string(),
            ];
        }
        list.push(String::new());
        list
    };
    #[cfg(not(windows))]
    let extensions: Vec<String> = vec![String::new()];
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for ext in &extensions {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Windows 的 `%LOCALAPPDATA%\Microsoft\WindowsApps\` 是 Microsoft Store 占位 stub 目录。
pub fn is_windows_store_stub_path(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let normalized = path
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase();
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base = local_app_data
                .trim_end_matches(['\\', '/'])
                .replace('/', "\\")
                .to_ascii_lowercase();
            let prefix = format!("{base}\\microsoft\\windowsapps\\");
            if normalized.starts_with(&prefix) {
                return true;
            }
        }
        normalized.contains("\\microsoft\\windowsapps\\")
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_missing_python_path_should_report_unavailable_without_panicking() {
        let probe = probe_python(Path::new("definitely-not-a-real-python-executable-xyz"));
        assert!(!probe.ok);
        assert!(!probe.reason.trim().is_empty());
    }

    #[test]
    fn detect_system_python_result_has_consistent_fields() {
        let probe = detect_system_python();
        if probe.ok {
            assert!(!probe.version.trim().is_empty());
            assert!(!probe.sys_executable.trim().is_empty());
            assert!(probe.reason.is_empty());
        } else {
            assert!(!probe.reason.trim().is_empty());
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_store_stub_path_should_be_recognized() {
        let path = Path::new(r"C:\Users\tester\AppData\Local\Microsoft\WindowsApps\python.exe");
        assert!(is_windows_store_stub_path(path));
    }
}
