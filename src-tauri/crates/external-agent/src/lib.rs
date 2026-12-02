//! 外部 agent 适配器的门面：只做 re-export，不含实现。
//!
//! 协议族各是独立 crate（改一家只重编一家），主 crate 继续按
//! `external_agent::acp::…` / `external_agent::runner::…` 这类路径引用，
//! 搬家风险收敛在这几十行里。
//!
//! 门面刻意保留：主 crate 的引用路径一行不动，比在业务代码里改二十处导入安全。

pub use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};

pub mod acp {
    pub use external_agent_acp::acp::*;
}

pub mod claude {
    pub use external_agent_claude::claude::*;
}

pub mod codex {
    pub use external_agent_codex::codex::*;
}

pub mod dsh {
    pub use external_agent_dsh::dsh::*;
}

pub mod pi {
    pub use external_agent_pi::pi::*;
}

pub mod copilot {
    pub use external_agent_copilot::copilot::*;
}

pub mod muse {
    pub use external_agent_muse::muse::*;
}

pub mod runner {
    pub use external_agent_process::runner::*;
}

/// JSON-RPC 骨架：协议族 crate 用，主 crate 不用；导出给将来直接引门面的调用方。
pub mod jsonrpc {
    pub use external_agent_core::jsonrpc::*;
}
