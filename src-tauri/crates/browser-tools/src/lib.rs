//! 内置浏览器工具面：定义、脚本解析与执行。
//!
//! 依赖方向固定为 主 crate → `browser-tools` → `llm-browser`：本 crate 只吐纯数据
//! （工具名 / 描述 / JSON schema / `serde_json::Value` 回执），不依赖主 crate 类型。

pub mod executor;
pub mod host;
pub mod script;
pub mod tool_exec;
pub mod tools;

pub use executor::{
    run_script, BrowserHost, CapturedScreenshot, ScriptReceipt, StepOutput, StepReceipt,
};
pub use host::LlmBrowserHost;
pub use script::{parse_script, Action, ParseError, Script, ScriptStep, TargetRef};
pub use tool_exec::{execute_tool, ToolContext};
pub use tools::{browser_tool_spec, browser_tool_specs, BrowserToolSpec, BROWSER_TOOL_NAMES};
