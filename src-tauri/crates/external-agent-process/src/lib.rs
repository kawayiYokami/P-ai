//! 外部 agent 的进程底座。
//!
//! 各家适配器只写「怎么拼参数」和「怎么把一行映射成事件」，起进程、读行、杀进程树
//! 都在这里，不许各写一套。
//!
//! 这一层不是为了「优雅退出」，是为了取消时连孙进程一起收掉——`.cmd` 垫片下
//! 杀 `cmd.exe` 会把还在跑的孙进程留下。Windows 走 Job Object + `KILL_ON_JOB_CLOSE`
//! 且挂起创建后入作业，Unix 走 `setpgid` + 负 pid 信号，细节见 [`runner`]。

pub mod runner;
pub mod wire;

pub use runner::{
    drive_lines, resolve_program_from_env, ProcessOutcome, ProcessSpec, RunningProcess,
};
pub use wire::ProcessWire;
