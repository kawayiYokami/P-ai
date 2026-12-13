//! GitHub Copilot CLI 适配器（独立 crate）。
//!
//! 只做协议翻译：把一条 prompt 交给 `copilot`，把它的 NDJSON 事件流翻成
//! [`ExternalStreamEvent`]，把收口判成 [`ExternalStopReason`]。进程的一切归
//! `external-agent-process`，公共类型归 `external-agent-core`。
//!
//! 不提供会话清理：`delete_session` 固定返回 `Ok(false)`，PAI 只清自己这侧的绑定。
//!
//! # 用到 `external-agent-process` 的哪些东西（已逐条核对源码）
//!
//! 不是愿望清单，是本 crate 真实调用、且已经对着 `external-agent-process` 源码核过的接口。
//! 那边若改签名，先看这份清单：
//!
//! 1. `ProcessSpec { program: String, args: Vec<String>, env: Vec<(String, String)>, cwd: String }`
//!    —— argv[0] 与 args 分离，不拼命令行。Copilot 的模型名与会话 id 都走 argv。
//! 2. `RunningProcess::spawn(&ProcessSpec) -> Result<Self, ExternalAgentError>`
//!    —— Windows 上挂起创建、入 Job Object、再恢复主线程。
//! 3. `write_stdin(&mut self, &[u8]).await -> std::io::Result<()>` 与
//!    `close_stdin(&mut self)` —— EOF 是开工条件：Copilot 读到 stdin 结束才开始跑
//!    （见 `copilot.rs` 模块文档）。
//! 4. `read_line(&mut self).await -> std::io::Result<Option<String>>` —— EOF 给 `None`。
//! 5. `wait(&mut self).await -> ProcessOutcome`，三态名为 `Exited` / `Cancelled` /
//!    `Failed(String)`；`kill_tree()` 之后立刻返回 `Cancelled`。
//! 6. `kill_tree(&mut self)` —— 强拆整棵树，可重复调用。
//! 7. `resolve_program_from_env(&str) -> String` —— 按 PATH + PATHEXT 把 `copilot` 解析成
//!    `…\npm\copilot.cmd` 这样的绝对路径。Windows 上必须拿到垫片的**真实路径**，才能反推
//!    npm 包里的原生 `copilot.exe`（见 `copilot.rs::resolve_copilot_native_from_shim`）。
//!
//! 两条契约也都核过：
//!
//! - **绝对路径原样使用**：`resolve_program` 对含分隔符的输入直接返回，不会再按 PATH 找一遍，
//!   所以反推出来的原生 exe 不会被同名垫片顶掉。
//! - **`kill_tree()` 后 `wait()` 立即 `Cancelled`**：`wait` 第一行就看 `killed` 标志。
//!
//! 另：本 crate 与两个公共 crate 的依赖版本一致（tokio `=1.54.1`、tokio-util `=0.7.20`），
//! 不会解析出两个 tokio，`CancellationToken` 只有一种类型。

pub mod copilot;

pub use copilot::CopilotClient;
