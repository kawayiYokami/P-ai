// ==================== 配置与人格命令 ====================
include!("commands/ide_context.rs");
include!("commands/config_and_persona.rs");

// ==================== 工具审查命令 ====================
include!("commands/tool_review.rs");

// ==================== 后台 shell 监控命令 ====================
include!("commands/background_shell.rs");

// ==================== Codex OAuth 命令 ====================
include!("commands/codex_auth.rs");
include!("commands/grok_auth.rs");
include!("commands/codex_usage.rs");

// ==================== 提示词组装层 ====================
include!("commands/prompt_assembly.rs");

// ==================== 调试日志命令 ====================
include!("commands/debug_log_commands.rs");

// ==================== 调度事件系统（事件式溯源） ====================
include!("commands/schedule_events.rs");

// ==================== 分享导出命令 ====================
include!("commands/share_export_commands.rs");

// ==================== 记忆整理（独立模块） ====================
include!("commands/memory_curation/prompt_contract.rs");

// ==================== JSON提取工具 ====================
include!("commands/json_extractor.rs");

// ==================== 归档JSON解析层 ====================
include!("commands/archive_summary_parser.rs");

// ==================== 推理网关层 ====================
include!("commands/inference_gateway.rs");

// ==================== 记忆命令 ====================
include!("commands/memory_commands.rs");

// ==================== 记忆供应商命令 ====================
include!("commands/memory_provider_commands.rs");

// ==================== 归档命令 ====================
include!("commands/archive_commands.rs");

// ==================== 归档导入导出命令 ====================
include!("commands/archive_io_commands.rs");

// ==================== 归档主持人格选择 ====================
include!("commands/archive_host_selector.rs");

// ==================== 会话归档与压缩入口 ====================
include!("commands/conversation_archive.rs");
include!("commands/conversation_compaction.rs");

// ==================== PDF文本服务 ====================
include!("services/pdf_text_service.rs");

// ==================== 归档执行流水线 ====================
include!("commands/archive_pipeline.rs");

// ==================== 对话与运行时命令 ====================
include!("commands/chat_and_runtime.rs");

// ==================== 桌面工具命令 ====================
include!("commands/desktop_tools.rs");

// ==================== 外部智能体扫描 ====================
include!("commands/external_agent_scan.rs");

// ==================== 外部智能体模型发现 ====================
include!("commands/external_agent_models.rs");

// ==================== 外部 CLI 版本探测与升级 ====================
include!("commands/external_agent_update.rs");

// ==================== Git 面板命令 ====================
include!("commands/git_executor.rs");
include!("commands/git_panel.rs");
include!("commands/git_panel_watch.rs");
