//! 自定义主题只读加载：扫描数据根目录下 `theme/<id>/` 的 `theme.json` + `theme.css`。
//!
//! 新功能域走真模块（R1）：本文件只声明子模块并导出命令，不 include! 进主编译单元。

#[path = "theme/types.rs"]
mod types;
#[path = "theme/store.rs"]
mod store;
#[path = "theme/commands.rs"]
pub(crate) mod commands;
#[cfg(test)]
#[path = "theme/tests.rs"]
mod tests;
