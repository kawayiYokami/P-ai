//! Python 子进程准备：临时脚本文件、最小环境与进程树登记。
//!
//! 源码写到系统临时目录下的文件再由 `python -u -X utf8 <file>` 启动，不用 `-c`
//! （Windows `CreateProcess` 命令行上限 32767 字符，几十个 MCP 工具的包装很容易顶上限）。
//! 临时文件在会话结束后删除；子进程经 `pai_exec::spawn_tree_process` 托管。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use pai_exec::{spawn_tree_process, ProcessTreeKiller, TreeProcess};
use tokio::process::Command;

use crate::interpreter::PythonInterpreter;
use crate::PtcError;

static TEMP_SCRIPT_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// 用户 `print` 输出的字节上限；超限继续消费协议行但不再收集。
pub(crate) const PRINTS_BYTES_CAP: usize = 1024 * 1024;

/// 子进程 stderr 收集上限（只用于失败回执尾部）。
pub(crate) const STDERR_BYTES_CAP: usize = 64 * 1024;

pub(crate) struct TempScript {
    path: PathBuf,
}

impl TempScript {
    pub(crate) async fn create(source: &str) -> Result<Self, PtcError> {
        let sequence = TEMP_SCRIPT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "pai-ptc-{}-{}.py",
            std::process::id(),
            sequence
        ));
        tokio::fs::write(&path, source)
            .await
            .map_err(|err| PtcError::Io(format!("写临时脚本失败：{err}")))?;
        Ok(Self { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) async fn cleanup(self) {
        let _ = tokio::fs::remove_file(&self.path).await;
    }
}

pub(crate) fn build_python_command(
    interpreter: &PythonInterpreter,
    script: &Path,
    cwd: Option<&Path>,
    protocol_prefix: &str,
) -> Command {
    let mut command = Command::new(&interpreter.program);
    for arg in &interpreter.leading_args {
        command.arg(arg);
    }
    command.arg("-u");
    command.arg("-X");
    command.arg("utf8");
    command.arg(script);
    // `env_clear()` 后只保留最小环境，避免 PAI 进程里的 API Key 等泄漏给脚本。
    command.env_clear();
    for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
        if let Ok(value) = std::env::var(key) {
            command.env(key, value);
        }
    }
    command.env("PYTHONIOENCODING", "utf-8");
    command.env("PYTHONUTF8", "1");
    command.env("PAI_PTC_PROTOCOL_PREFIX", protocol_prefix);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command
}

pub(crate) fn spawn_python_process(
    interpreter: &PythonInterpreter,
    script: &Path,
    cwd: Option<&Path>,
    killer: Option<Arc<ProcessTreeKiller>>,
    protocol_prefix: &str,
) -> Result<TreeProcess, PtcError> {
    let command = build_python_command(interpreter, script, cwd, protocol_prefix);
    spawn_tree_process(command, killer.as_ref())
        .map_err(|err| PtcError::Spawn(format!("启动 Python 子进程失败：{err:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_command_should_keep_only_minimal_environment() {
        let command = build_python_command(
            &PythonInterpreter::from_program("python3"),
            Path::new("script.py"),
            None,
            "__TEST_PROTOCOL_PREFIX__",
        );
        let command = command.as_std();
        let envs: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().to_string(),
                    value.map(|value| value.to_string_lossy().to_string()),
                )
            })
            .collect();
        assert!(envs
            .iter()
            .any(|(key, value)| key == "PYTHONIOENCODING" && value.as_deref() == Some("utf-8")));
        assert!(envs
            .iter()
            .any(|(key, value)| key == "PYTHONUTF8" && value.as_deref() == Some("1")));
        assert!(envs.iter().any(|(key, value)| {
            key == "PAI_PTC_PROTOCOL_PREFIX"
                && value.as_deref() == Some("__TEST_PROTOCOL_PREFIX__")
        }));
        assert!(envs
            .iter()
            .all(|(key, _)| key != "OPENAI_API_KEY" && key != "PAI_API_KEY"));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        assert_eq!(args, vec!["-u", "-X", "utf8", "script.py"]);
    }
}
