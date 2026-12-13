//! claude 家族适配器：单向 stream-json。codebuddy 与它同形，共用这一份。
//!
//! 不提供会话清理：`delete_session` 固定返回 `Ok(false)`，PAI 只清自己这侧的绑定。

pub mod claude;
