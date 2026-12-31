# 数据存储架构

> 更新于 2026-11-28
> 本文档描述当前版本的真实存储形态。旧版文档描述的 `app_data.json` AppData 全量 JSON（agents/conversations/archived 一体）形态已不存在；现役代码不再读取该文件。

## 目录布局

业务数据根 `app_root` 由 `app_root_from_data_path(data_path)` 反推（`features/core/domain/runtime_state.rs`）：

- `data_path = config_dir/config_mark`。`config_mark` 只是路径后缀，代码不创建、不读写该文件
- 若 `data_path` 的父目录名恰为 `config`，取再上一级为 `app_root`；否则取父目录本身。这不是平台差异，也不是便携专属
- Windows 标准安装的 `ProjectDirs::from("ai","easycall","p-ai").config_dir()` 末段就是 `config`，因此 `app_root` 会抬到 `%APPDATA%\easycall\p-ai`；Linux 约 `~/.config/p-ai`，macOS 约 `~/Library/Application Support/ai.easycall.p-ai`

`AppState` 构造时另有一份启动期 `app_root`：便携模式等于 `exe_dir/data/`，标准安装等于 `config_dir`。这份值只用于把旧 `avatars` / `media` / `exports` 和旧 `llm-workspace` 搬到启动期根下，并绑定 `llm_workspace_path`。业务路径（state / chat / memory / task / delegate / media 等）一律走 `app_root_from_data_path`。

两种运行时形态：

| 模式 | 触发条件 | config_dir | 业务 app_root |
|---|---|---|---|
| 便携 | exe 同级存在 `PORTABLE` 标记 | `exe_dir/data/config/` | `exe_dir/data/` |
| 标准 | 默认 | `ProjectDirs::from("ai","easycall","p-ai").config_dir()` | 由 `app_root_from_data_path` 反推；Windows 上会再上提一级 |

### 布局总表（相对业务 app_root）

| 路径 | 形态 | 说明 |
|---|---|---|
| `config/app_config.json`（实际路径始终是 `config_dir/app_config.json`） | JSON | 全局设置：热键、界面、模型绑定、工具开关。供应商与联系人不在这份文件里 |
| `config/providers/` | 目录 | 模型供应商，一供应商一文件（`<供应商id>.json`）；只读 `kind` 区分 api / image / search，`models` 以模型名为键 |
| `config/remote_contacts/` | 目录 | 远程 IM 联系人，一渠道一文件（`<渠道id>.json`） |
| `config/agents/` | 目录 | 人格定义，一人格一文件（`<id>.json`） |
| `config/external_agents/` | 目录 | 外部智能体，一人一文件（`<id>.json`）；形状与人格文件相同，但 `external` 必须有值。读出来与 `config/agents/` 合成同一份名单（存储分家、视图合一），写盘时按 `external` 有无自动分流 |
| `state/state.sqlite` | SQLite | 全局状态总库（V4，runtime_state 表为现役落点；定时器在 `timers` 表，会话激活令牌在 `activation_tokens` 表） |
| `chat/chat_metadata.sqlite` | SQLite | 聊天元数据、消息定位索引、用量统计 |
| `chat/conversations/<id>/` | 分片目录 | 会话正文（见下文） |
| `backups/` | 目录 | 迁移/导出备份，按 `backups/<时间戳>/` 组织 |
| `memory/memory_store.db` | SQLite | 记忆库 |
| `delegate/delegate_store.db` | SQLite | 委托库 |
| `config/llm-workspace/` | 目录 | 未配置系统工作区时的默认工作区根。配了 `shellWorkspaces` 里 `level = "system"` 那项就整体改用该项路径，skills / MCP / tool-output 都跟着走（`AppState.llm_workspace_path` 默认绑在 `config_dir`） |

上表是 `help` 无参数时的目录地图来源（`pai_config_tool.rs` 的 `LAYOUT`），只列「改配置要看/要改」的条目，测试 `directory_map_matches_docs_layout_table` 钉住两边一致。

旧任务库 `task/task_store.db` 自 V10 起只作为历史文件留在原地（业务不再读写，见下文第 7 节），因此不再进这张地图。

### 运行时目录（不进 help 地图）

这些目录是运行时产物，与改配置无关，`help` 地图里刻意不列；排查问题或做备份时才需要知道。

| 路径 | 形态 | 说明 |
|---|---|---|
| `state/runtime_state.json` 等旧 JSON | JSON | 仅迁移读取，V4 起不再写入（`help` 地图不列） |
| `chat/conversations/<id>/automations/` | 目录 | 会话级自动化脚本工作目录：脚本与 `automations.json` 清单放这里，由 PAI 按清单到点执行（省略 `intervalSeconds` 为常驻），会话删除或应用退出时连进程树一并回收 |
| `avatars/` | 目录 | 代理头像（webp） |
| `media/` | 目录 | 媒体文件（`<sha256>.<ext>`） |
| `exports/` | 目录 | 导出产物 |
| `llm-workspace/downloads/` | 目录 | 下载落点（相对业务 `app_root`），与 `config/llm-workspace/` 同名不同位 |
| `auth/` | 目录 | Codex / Grok 等认证落点 |
| `indexes/` | 目录 | 聊天历史检索索引 |
| `remote-im/` | 目录 | 远程 IM 频道状态 |
| `web-access/` | 目录 | Web 访问桥接令牌 |
| `cache/` | 目录 | TTL 缓存（相对业务 `app_root`）：`cache/external-agent-latest.json` 存外部智能体最新版本查询结果（键由程序与发布源组成；成功条目 24 小时、失败条目 1 小时有效，期间零外呼）。纯派生数据，可整目录删除，下次「检查模型」时重查重建；文件损坏当无缓存处理、自动重建，不报错、不影响已装版本探测 |
| `temp/` | 目录 | 临时产物 |
| `tool-review-reports/` | 目录 | 工具审查报告 |
| `delegate-conversations/` | 目录 | 委托会话存储 |
| `browser/shared/` | 目录 | 内置浏览器的共享 Chromium profile（登录态、站点设置跨次保留与全会话共用；全应用一个 Chromium 进程，每个主会话在其中各自一个页面、队员共用队长页面）；浏览器进程只经 `--remote-debugging-pipe` 与本进程通信，不开调试端口 |

## 1. config/app_config.json

全局设置（`types_config.rs` 的 `AppConfig` 减去已拆到各自文件的集合）：

- 标量：`hotkey`、`uiLanguage`、`uiFont`、`codeFont`、`webAccessPort`、`webAccessEnabled`、`webAccessPassword`、`githubUpdateMethod`、`skippedGithubUpdateVersion`、`recordHotkey`、`recordBackgroundWakeEnabled`、`minRecordSeconds`、`maxRecordSeconds`、`toolMaxIterations`、`llmRoundLogCapacity`、`messageNotificationEnabled`、`messageNotificationSoundEnabled`、`desktopOperationNoticeEnabled`、`desktopOperateEnabled`、`expertApiConfigId`（serde 别名 `chatApiConfigId`；旧键 `assistantDepartmentApiConfigId` 只由 V11 迁移搬迁）、`visionApiConfigId`、`toolReviewApiConfigId`、`sttApiConfigId`、`imageGenerationModelId`、`imageToVideoModelId`、`sttAutoSend`、`terminalShellKind`、`simpleSetupMode`
- 数组 / 对象：`shellWorkspaces[]`、`providerNonStreamBaseUrls[]`、`searchMode`

不在本文件里的集合：`apiProviders` / `imageProviders` / `searchEngines` 在 `config/providers/`，`remoteImChannels` 在 `config/remote_contacts/`，`mcpServers` 的真身在 workspace 的 `mcp/servers/`。

写盘口径：文件只存用户设定。运行态与派生数据在结构体上保留字段，但写盘前被清空并靠 `skip_serializing_if` 省略（`config_snapshot_for_disk`，`storage_and_stt.rs`）：

- `apiConfigs[]` — 由 `apiProviders[]` 全量展开而来，读文件后由 `expand_api_configs_from_providers` 重算，不落盘、不在供应商文件里出现
- `mcpServers[]` — 运行态副本，真身在 workspace 的 `mcp/servers/` 与 `mcp/policies/`，不落盘
- `apiProviders[].keyCursor` — 密钥轮换游标，进程内另有 Mutex 态，不落盘
- `apiProviders[].cachedModelOptions` — 从供应商拉回的模型列表缓存，不落盘

## 1.1 config/providers/ 与 config/remote_contacts/

一供应商一文件、一渠道一文件，文件名就是 id（`<id>.json`）。供应商文件结构：`kind`（只读，`api` / `image` / `search`）、`id`、`name`、`baseUrl`、`requestFormat`、`apiKeys[]`、`models` 等。

`models` 是**对象**，键是模型名，值里不再重复模型名：模型没有 id。旧形态是数组 + 每个模型带 `id`，V11 迁移已改写过来。

端点 id：

- 对话 / 语音端点：`供应商id::模型名::思考等级` 三段。一个模型的每一档思考等级各派生一个端点，互不相撞
- 图像端点：`供应商id::模型名` 两段（图像没有思考等级）
- 用量台账 `usage_trail.api_config_id` 只记两段 `供应商::模型名`，不区分等级

思考等级由供应商的 `requestFormat` 决定，模型里的 `reasoningEfforts` 是旧字段，读取时完全忽略并被覆盖为协议全量：codex 为 `low / medium / high / xhigh / max`，语音、嵌入、重排协议只有 `medium`，其余协议为 `none / low / medium / high / xhigh / max`。`default` 档已废弃：旧数据里的 `default` 与两段式引用一律读作 `medium`；`minimal` 档不再支持（旧引用按失配降到最低档）。模型不再对未支持的思考等级报错，因此不再按模型手选等级；会话里存的等级仍然直接透传。

已删除的历史字段：`apiConfigs[].tools`、`apiProviders[].tools`（`ApiToolConfig` 结构体保留，人格侧 `AgentProfile.tools` 仍在用）。旧文件里若还带这些键，读取时忽略。

> 旧配置里的 `departments[]` 已不是本应用的字段，只在 V5 数据迁移里被读取一次（`data_migration.rs`）。

## 2. config/agents/

一人格一文件：`config/agents/<id>.json`，每个文件就是一个 `AgentProfile` 对象，字段直接写在顶层。
V9 之前是单文件 `config/agents.json`（`AgentsFile { agents: [AgentProfile] }`），V9 迁移把它按 id 拆过来，旧文件留在原地不再被读写。

文件名由人格 id 安全化而来（只保留字母、数字、`-`、`_`，其余换成 `_`）。

外部智能体不在这里：它们各自一个文件放在平级的 `config/external_agents/`。形状完全相同，唯一区别是 `external` 必须有值。读取时两个目录合成一份名单，`config check -agent` 也同时覆盖两个目录，并对「同一个 id 出现在两个目录」报错——运行时按 id 合并，重复会让其中一个被静默丢弃。

`AgentProfile` 字段（`types_chat.rs`）：`id`、`name`、`systemPrompt`、`tools[]`（ApiToolConfig）、`createdAt`、`updatedAt`、`avatarPath`、`avatarUpdatedAt`、`isBuiltInUser`、`isBuiltInSystem`、`privateMemoryEnabled`、`memoryRecallMode`、`source`、`scope`、`summary`、`residentSkillNames`、`optionalSkillNames`、`includeSystemRules`、`apiConfigIds`、`apiConfigId`、`modelFailureFallbackEnabled`、`permissionControl`、`childAgentIds`。

读写入口：`read_agents_dir_outcome` / `write_agents_dir`（`app_data_layout.rs`）。只落盘「自定义人格 + 用户改过的内置人格」，纯默认内置不写文件；单个文件坏掉只跳过它，其余人格照常。

## 3. state/state.sqlite

PRAGMA：busy_timeout=10000、WAL、synchronous=NORMAL、foreign_keys=ON（`state_db.rs`）。

| 表 | 关键列 | 说明 |
|---|---|---|
| `state_migration` | `version` PK, `migrated_at` | 迁移版本 |
| `runtime_state` | `key` PK, `value` | 全局状态 k/v，runtime_state.json 的现役落点 |
| `image_text_cache` | `hash`, `model_api_id`, `media_type`, `description`, `text`, `updated_at` | PK(hash, model_api_id, media_type, description)；超限按 updated_at 淘汰 |
| `pdf_text_cache` | `file_hash` PK, `file_path`, `file_name`, `extracted_text`, `total_pages`, `extracted_pages`, `is_truncated`, `conversation_ids`, `created_at`, `updated_at` | PDF 文本缓存 |
| `pdf_image_cache` | `file_hash` PK, `file_path`, `file_name`, `total_pages`, `rendered_pages`, `dpi`, `images_json`, `conversation_ids`, `created_at`, `updated_at` | PDF 渲染缓存 |
| `remote_im_contacts` | `id` PK, `channel_id`, `platform`, `remote_contact_type`, `remote_contact_id`, `config_json` | 远程 IM 联系人 |
| `qq_reply_tasks` | `task_id` PK, `channel_id`, `contact_type`, `contact_id`, `board_id`, `platform_message_id`, `conversation_id` | QQ 应答认领；渠道、类型、对象、板块（群聊为空串）、平台消息号联合唯一。会话 ID 仅用于核对原绑定，问答不在此表保存。 |
| `remote_im_group_members` | `contact_id`, `user_id`, `nickname`, `card`, `display_name`, `updated_at` | PK(contact_id, user_id) |
| `remote_im_contact_groups` | `id` PK, `channel_id`, `name`, `sort_order`, `created_at`, `updated_at` | 渠道内联系人自定义分组 |
| `remote_im_contact_checkpoints` | `contact_id` PK, `checkpoint_json` | 联系人断点 |
| `window_layouts` | `window_label` PK, `width`/`height`/`x`/`y`, `maximized` | 窗口布局 |
| `git_repo_history` | `repo_key` PK, `history_json` | git 面板历史 |

V4 迁移把 `runtime_state.json` / `window_layouts.json` / `git_panel_repo_history.json` 一次性迁入 SQLite，迁移后业务不再读旧 JSON（`state/migration.rs`）。

## 4. chat/chat_metadata.sqlite

PRAGMA：WAL、synchronous=NORMAL、foreign_keys=ON、busy_timeout=10000（`sqlite.rs`）。

| 表 | 关键列 | 说明 |
|---|---|---|
| `chat_storage_migrations` | `migration_key` PK, `state`, `updated_at` | 迁移状态 |
| `conversation_metadata` | `conversation_id` PK, `metadata_json`, `storage_revision` DEFAULT 0, `updated_at` | meta.json 全量内容的库内镜像 |
| `conversation_blocks` | `conversation_id`, `block_id`, `block_file`, `byte_len`, `message_count` | PK(conversation_id, block_id)；FK CASCADE |
| `message_locator` | `conversation_id`, `sequence`, `message_id`, `block_id`, `byte_offset`, `byte_len`, `compaction_kind`, `role`, `created_at` | PK(conversation_id, sequence)；UNIQUE(conversation_id, message_id)；正文定位权威 |
| `active_plan_records` | `conversation_id`, `plan_id`, `record_json` | PK(conversation_id, plan_id) |
| `storage_operations` | `operation_id` PK, `conversation_id`, `before_revision`, `after_revision`, `state`, `detail_json`, `created_at`, `committed_at` | 追加/替换/截断/splice 原子接口追踪 |
| `usage_trail` | `bucket`, `conversation_id`, `agent_id`, `department_id`（历史列，已不再读写）, `conversation_kind`, `api_config_id`, `provider_key`, `provider_label`, `model_name`, `input_tokens`, `output_tokens`, `total_tokens`, `cache_read_tokens`, `cache_write_tokens`, `reasoning_tokens`, `updated_at` | PK(bucket, conversation_id, provider_key, model_name)；用量统计 |

- `role` / `created_at` 两列是启动期 ALTER 补加（`sqlite.rs`）
- `bucket` 为本地时区小时桶 `YYYY-MM-DDTHH:00:00`，按凌晨 4 点分界（`usage_trail.rs`）
- `api_config_id` 记两段式 `供应商::模型名`，不区分思考等级；V11 迁移已把旧模型 id 改写成模型名

## 5. chat/conversations/<conversation_id>/

分片路径构造（`paths.rs`），文件常量（`paths.rs`）：

| 文件/目录 | 内容 |
|---|---|
| `manifest.json` | `MessageStoreManifest`（`manifest.rs`）：`version`(=1)、`messageStoreKind`(conversationJson\|jsonlSnapshot)、`migrationState`(none\|building\|ready\|failed\|rollback)、`sourceConversationRevision`、`sourceMessageCount`、`lastMessageId`、`messagesJsonlBytes`、`messagesIndexRevision`、`updatedAt` |
| `meta.json` | `ConversationPersistMeta`（`meta.rs`）：`metaSchemaVersion`、`id`、`title`、`agentId`、`boundConversationId`、`parentConversationId`、`childConversationIds`、`forkMessageCursor`、`unreadCount`、`conversationKind`、`rootConversationId`、`delegateId`、`createdAt`、`updatedAt`、`lastUserAt`、`lastAssistantAt`、`status`、`userProfileSnapshot`、`shellWorkspacePath`、`shellWorkspaces`、`shellAutonomousMode`、`shellWorkMode`、`shellWorkBranch`、`shellWorktreePath`、`shellRecordedBranch`、`archivedAt`、`currentTodos`、`memoryRecallTable`、`planModeEnabled`、`preferredApiConfigId`、`isDraft`、`autoPushRemoteContactId`、`cumulativeUsage`、`activeGoal`、`team`、`fastRequestTurns`、`lastMessageId`、`lastMessageAt`、`lastError`、`messageCount`、`bodyMessageCount`、`bodyTextLength`、`hasAssistantReply`、`hasContextCompactionMessage`、`latestSummaryTitle`、`previewMessages` |
| `messages.idx.json` | `MessageStoreIndexFile`（`index.rs`）：`version`(=1)、`items[]`，每项 `messageId`、`blockId`、`offset`、`byteLen`；`compactionKind`/`role`/`createdAt` 为运行时字段、序列化时清空 |
| `blocks/000000.jsonl` | V3 明文块遗留：每行一个消息 JSON，生产写入不再使用 |
| `blocks/000000.jsonl.zstd` | V4 现役压缩块：整块单帧 zstd + 原子写 |
| `messages.jsonl` | V2 遗留单文件；V3/V4 写入快照后被删除 |
| `active_plans.jsonl` | 遗留文件名常量；现役活动计划存 `chat_metadata.sqlite.active_plan_records` |
| `blobs/` | 遗留二进制目录 |

消息行 JSON = `ChatMessage`（`types_chat.rs`）：`id`、`role`、`createdAt`、`speakerAgentId`、`parts[]`（`MessagePart` 带 `type` 标签：text/image/audio/attachment）、`extraTextBlocks`、`providerMeta`、`toolCall`、`mcpCall`、`memeAnnotations`。

存储演进：V1 单 conversation JSON → V2 manifest/meta/messages.jsonl/index/blocks → V3 明文块 + SQLite locator → V4 zstd 压缩块。`message_locator` 表是 V3+ 正文定位权威，`messages.idx.json` 是块内定位索引。

## 6. memory/memory_store.db

PRAGMA：WAL、synchronous=NORMAL、foreign_keys=ON、temp_store=MEMORY（`db.rs`）。

| 表 | 关键列 | 说明 |
|---|---|---|
| `memory_record` | `id` PK, `memory_no` UNIQUE, `memory_type` DEFAULT 'knowledge', `judgment`, `reasoning`, `owner_agent_id`, `strength`, `is_active`, `memory_scope`, `useful_count`, `useful_score`, `last_recalled_at`, `last_decay_at`, `created_at`, `updated_at` | `memory_type` 合法值 knowledge/skill/emotion/event |
| `global_tag` | `id` PK, `name` UNIQUE | |
| `memory_tag_rel` | `memory_id`, `tag_id` | PK(memory_id, tag_id)；FK 双向 CASCADE |
| `profile_memory_link` | `id` PK, `memory_id` UNIQUE, `source` DEFAULT 'auto', `created_at`, `updated_at` | |
| `note_index_record` | `source_id` PK, `note_short_id` UNIQUE, `file_id`, `source_file_path`, `heading_h1`~`heading_h6`, `total_lines`, `updated_at` | 笔记索引 |
| `note_tag_rel` | `source_id`, `tag_id` | PK(source_id, tag_id) |
| `embedding_provider` | `provider_id` PK, `dimension`, `model_name`, `is_active`, `created_at`, `updated_at` | |
| `kb_runtime_state` | `key` PK, `value` | 键：active_index_provider_id、embedding_api_config_id、rerank_api_config_id、rebuild_status 等 |
| `memory_fts` | FTS5(`item_id` UNINDEXED, `judgment`) | |
| `note_fts` | FTS5(`item_id` UNINDEXED, `tags`) | |

索引：`idx_memory_updated_at`、`idx_memory_scope_active`、`idx_memory_useful_score`、`idx_memory_tag_tag_id`、`idx_profile_memory_updated_at`、`idx_note_updated_at`、`idx_note_file_id`、`idx_note_tag_tag_id`。

## 7. task/task_store.db（历史文件，只读）

V10 起旧 Jira 式任务体系整体退场，业务代码不再打开这个库；文件本身留在原地，不删、不改名、不再检测。

`task_record` 旧列（供排障查阅）：`task_id` PK、`conversation_id`、`department_id`、`agent_id`、`target_scope`、`order_index`、`title`、`cause`、`goal`、`flow`、`todos_json`、`status_summary`、`completion_state`、`completion_conclusion`、`progress_notes_json`、`stage_key`、`stage_updated_at_utc`、`trigger_kind`、`run_at_utc`、`cron_expression`、`every_minutes`、`end_at_utc`、`created_at_utc`、`updated_at_utc`、`last_triggered_at_utc`、`completed_at_utc`。

V10 迁移（`features/config/data_migration.rs` 的 `migrate_v9_to_v10`）按无模式映射把 `task_record` 的行搬进 `state/state.sqlite` 的 `timers` 表：`goal`（缺失回退 `title`）→ `message`；没有会话或会话是系统通知会话 → 全局定时器 `dispatch_mode=delegate`，有会话 → `direct`；`completion_state = 'active'` → `enabled=1`；`next_run_at_utc` 一律留空，由调度器补算。旧 `task_id`（UUID）原样保留为 `timer_id`。

## 7.1 state/state.sqlite 的 timers 表

`timers`：`timer_id` PK、`conversation_id`（NULL＝全局定时器）、`message`、`dispatch_mode`（`direct` / `delegate`）、`enabled`、`run_at_utc`、`cron_expression`、`end_at_utc`、`next_run_at_utc`、`last_triggered_at_utc`、`created_at_utc`；索引 `idx_timers_active_next_run`、`idx_timers_conversation`。时间列一律 UTC 存储串，出入口转本地 RFC3339。

### 7.2 state/state.sqlite 的 activation_tokens 表

`activation_tokens`：`token_id` PK（全局短 ID 序列 `activation_token` 域）、`token_hash`（SHA-256 十六进制，唯一）、`conversation_id`、`created_at`；索引 `idx_activation_tokens_conversation`。令牌绑定单个会话，明文只在 `automation get` 那一次回执里出现，库里没有明文可读。

## 8. delegate/delegate_store.db

`delegate_record`（`store.rs`）：

- 基础列：`delegate_id` PK、`kind`、`conversation_id`、`parent_delegate_id`、`source_department_id`、`target_department_id`（两列均为历史列，已放宽为可空且不再写入）、`source_agent_id`、`target_agent_id`、`title`、`why`、`goal`、`todo`、`notify_assistant_when_done`、`call_stack_json`、`status`、`created_at`、`updated_at`、`delivered_at`、`completed_at`
- 迁移追加的快照列：`snapshot_conversation_id`、`snapshot_updated_at`、`snapshot_archived_at`、`snapshot_last_message_at`、`snapshot_message_count`、`snapshot_step_count`、`snapshot_tool_call_count`、`snapshot_last_tool_name`、`snapshot_input_token_count`、`snapshot_output_token_count`、`snapshot_cache_read_token_count`、`snapshot_cache_write_token_count`、`snapshot_cumulative_usage_json`

`why`/`goal`/`todo` 由旧列（`background`/`instruction`/`question`/`specific_goal`/`deliverable_requirement`/`focus`）迁移重建而来。

## 9. 序列化约定

所有结构体使用 `#[serde(rename_all = "camelCase")]`，Rust 下划线命名在 JSON/TOML 中变为驼峰。`PORTABLE` 是可执行文件同级的无扩展名存在性标记；`config_mark` 只是 `data_path` 的路径后缀，代码不创建、不读写该文件。
