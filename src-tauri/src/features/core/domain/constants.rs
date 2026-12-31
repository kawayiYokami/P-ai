const APP_DATA_SCHEMA_VERSION: u32 = 1;

// ========== 数据迁移版本门禁 ==========
//
// 版本语义：
//   - DATA_MIGRATION_CURRENT_VERSION：当前数据迁移版本，启动期写回 runtime_state。
//   - V2 起：data_migration.rs 的 loop 按版本号逐级执行迁移步骤。
//
// 新增迁移（v2+）的接入流程：
//   1. 在 data_migration.rs 的迁移入口里加一档 match 分支；
//   2. 在此处新增版本常量，并把 CURRENT_VERSION 提到它。
const DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES: u32 = 2;
/// 消息存储迁移（会话分片 V2→V3→V4）自己的版本。
/// 它记在独立的 kv `message_store_migration_version`，**不得**与全局 `DATA_MIGRATION_CURRENT_VERSION` 共用一个常量：
/// 否则任何一次纯应用数据迁移（如 V5 部门转人格）都会把已完成消息存储迁移的老用户重新拦在门闩外。
const MESSAGE_STORE_MIGRATION_CURRENT_VERSION: u32 = 4;
/// V5：把「部门」承载的权责（模型/权限/提示词/下级）迁到人格身上，部门退场。
/// 旧结构 `AppConfig.departments` 只允许在 `data_migration.rs` 内读取。
const DATA_MIGRATION_VERSION_V5_DEPARTMENTS_TO_AGENT_ORGANIZATION: u32 = 5;
/// V6：头像路径从绝对路径改为相对数据根的相对路径，让数据根搬迁 / 导入导出后仍可解析。
const DATA_MIGRATION_VERSION_V6_AVATAR_PATH_RELATIVE: u32 = 6;
/// V7：移除已废弃的 HR 人格节点，并从各人格的下级列表里摘除对它的引用。
const DATA_MIGRATION_VERSION_V7_REMOVE_HR_PERSONA: u32 = 7;
/// V8：把内置副手人格（`deputy-agent`）被错标的「系统人格」标记纠正为 false。
/// 副手是内置组织成员，不是系统播报人格；错标会让它被当作隐藏人格，误拦委托模型配置等处。
const DATA_MIGRATION_VERSION_V8_DEPUTY_NOT_SYSTEM: u32 = 8;
/// V9：人格从单文件 `config/agents.json` 拆成 `config/agents/<id>.json`，一人格一文件。
/// 拆分后业务代码只读目录；旧单文件留在原地，不再被业务读写。
const DATA_MIGRATION_VERSION_V9_AGENTS_PER_FILE: u32 = 9;
/// V10：旧 Jira 式任务账本（`task/task_store.db`）退场，会话定时改由 `state/state.sqlite`
/// 的 `timers` 表承载，旧行无模式平移过去。旧文件留在原地，版本推进后永不回头检测。
const DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER: u32 = 10;
/// V11：把原先散在配置读取主路径上的两处隐式迁移收进迁移模块——
/// `requestFormat = "grok"` 改写为 `xai` 并补 `loginProvider`、旧专家模型键改名，
/// 以及「磁盘里有没有 `enableAudio` 键」这条迁移信号本身退场
/// （缺省时 serde 已补 false，语义本来就对，只需让业务侧不再需要那条判断）。
/// 同一号里把整份配置从单份 TOML 换成 JSON 多文件——`providers/<供应商id>.json`、
/// `remote_contacts/<渠道id>.json`、`app_config.json`；模型去掉 id、改用模型名做键，
/// 并把所有已存的 `供应商::模型id` 引用改写成 `供应商::模型名::思考等级`。
/// 两件事同属一次配置布局切换，且 V11 从未发布过，所以只占一个版本号、一次跑完。
const DATA_MIGRATION_VERSION_V11_CONFIG_IMPLICIT_MIGRATIONS: u32 = 11;
/// V12：远程联系人工作区唯一化。`Contact.shell_workspaces` 只在本步被读一次，
/// 迁到其绑定会话的 `Conversation.shell_workspaces` 后清空，业务侧不再读写联系人字段。
const DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES: u32 = 12;
/// V13：仅 QQ 官方机器人拆分私聊、群聊、频道的接管设置和对象覆盖。
const DATA_MIGRATION_VERSION_V13_QQ_SCENES: u32 = 13;
const DATA_MIGRATION_CURRENT_VERSION: u32 = DATA_MIGRATION_VERSION_V13_QQ_SCENES;
const MAX_MULTIMODAL_BYTES: usize = 10 * 1024 * 1024;
const DEFAULT_AGENT_ID: &str = "default-agent";
const DEPUTY_AGENT_ID: &str = "deputy-agent";
/// 内置人格 id：原内置部门在新组织里的身份。
/// `assistants`（显示名）复用 `default-agent`、`explorer`（显示名）复用 `deputy-agent`，
/// 故这两个不新增常量；其余 3 个是新建的人格 id。
const REVIEWER_AGENT_ID: &str = "reviewer";
const EXPLORE_AGENT_ID: &str = "explore-agent";
const SADDLER_AGENT_ID: &str = "saddler";
const SUPPORT_AGENT_ID: &str = "support";
const USER_PERSONA_ID: &str = "user-persona";
const SYSTEM_PERSONA_ID: &str = "system-persona";
const DELEGATE_TOOL_KIND_DELEGATE: &str = "delegate";
const DELEGATE_TOOL_KIND_USER_MENTION: &str = "user_async_delegate";
/// 用户在 UI 上发起的自定义委托。
const DELEGATE_TOOL_KIND_USER_CUSTOM_DELEGATE: &str = "user_custom_delegate";
/// 深度回忆委托：仅此类委托会话挂载 deeprecall_search / deeprecall_context。
const DELEGATE_TOOL_KIND_DEEP_RECALL: &str = "deeprecall";
/// 代码审查委托：用户从 UI 发起，不是 AI 的工具调用，因此用自己的 kind。
const DELEGATE_TOOL_KIND_CODE_REVIEW: &str = "code_review";
const SYSTEM_NOTIFICATION_CONVERSATION_ID: &str = "system-notification-conversation";
const CONVERSATION_KIND_CHAT: &str = "chat";
const CONVERSATION_KIND_SIDE_CHAT: &str = "side_chat";
const CONVERSATION_KIND_SYSTEM_NOTIFICATION: &str = "system_notification";
const CONVERSATION_KIND_DELEGATE: &str = "delegate";
const CONVERSATION_KIND_REMOTE_IM_CONTACT: &str = "remote_im_contact";
/// 由 ACP 协议创建并驱动的会话。能力判定与 IM 私聊同级：不属于本地主会话，不进本地对话列表。
const CONVERSATION_KIND_ACP: &str = "acp";
const DEFAULT_PDF_READ_MODE: &str = "image";
const DEFAULT_BACKGROUND_VOICE_SCREENSHOT_MODE: &str = "focused_window";
const CHAT_ABORTED_BY_USER_ERROR: &str = "CHAT_ABORTED_BY_USER";
/// 「这一轮正文已经落盘」的错误码。同一轮的正文提交只允许成功一次，第二次提交会撞上它——
/// 那不是失败，是重复提交，收尾层按「已完成」处理，不写第二条、不报 failed。
const MSG_FINAL_TEXT_ALREADY_COMMITTED: &str = "MSG_FINAL_TEXT_ALREADY_COMMITTED";
const APP_HTTP_ORIGINATOR: &str = "p_ai_desktop";
