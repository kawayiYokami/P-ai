//! dsh 适配器：headless NDJSON（`dsh --profile headless --json -`，任务写 stdin 读到 EOF 才开工）。
//!
//! 不提供会话清理：`delete_session` 固定返回 `Ok(false)`，PAI 只清自己这侧的绑定。

pub mod dsh;
