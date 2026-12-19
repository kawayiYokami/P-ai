# PAI 术语表（现役）

> 口径：2026-12-18，以当前工作树代码为准。仅收现役术语；每条为「术语 → 一句话可判定定义 → 代码出处（相对仓库根路径:行号）」。

## 一、调度与消息

### 调度（dispatch）
- 定义：一次完整的「领取事件批 → 修饰激活词 → 写正式历史 → 准备上下文 → 压缩判断 → 发起流式 → 执行工具 → 续调度检查 → 收口」过程，由 `DispatchState` 七步状态机驱动。
- 出处：`src-tauri/src/features/chat/scheduler/dispatch_fsm.rs:13`、`src-tauri/src/features/chat/scheduler/dispatch_fsm.rs:89`

### 调度状态机（DispatchState / DispatchRound）
- 定义：`DispatchRound` 携带本批事件、执行器请求号、停止判据、`should_activate`、激活信息、`guided_event_ids`、`batch_outcome` 与 `core`，状态只能经 `HookOutcome::Continue`/`Next`/`End`/`Fail` 显式给出下一站，失败直传只允许用于 `StartStream` 与 `RunTools` 两态。
- 出处：`src-tauri/src/features/chat/scheduler/dispatch_fsm.rs:13`、`src-tauri/src/features/chat/scheduler/dispatch_fsm.rs:48`

### 主会话状态（MainSessionState）
- 定义：调度器对外暴露的会话运行态枚举，只有 `Idle`、`AssistantStreaming`、`OrganizingContext` 三值；非 `Idle`、队列有可处理工作、已有处理认领或并发已达上限时，新事件不能直接开跑而必须入队。
- 出处：`src-tauri/src/features/chat/scheduler.rs:45`、`src-tauri/src/features/chat/scheduler/queue_management.rs:873`

### 队列（Queue / ChatQueueMode::Normal）
- 定义：普通排队语义——等当前调度完整收口后，认领队首第一条未挂起事件（不筛事件模式，可为 `Reminder`）开跑，只要队列存在未挂起的 `Guided` 事件普通事件就让位，`Reminder` 不参与让位判据。
- 出处：`src-tauri/src/features/chat/scheduler.rs:604`、`src-tauri/src/features/chat/scheduler.rs:620`

### 引导（Guided / ChatQueueMode::Guided）
- 定义：会改变当前调度收口时机的队列模式——当前轮次完成一次工具执行后即可截断当前调度并插入引导消息重开新一轮，入队时若会话在跑外部轮次会请求中断该轮次，认领时置 `activate_assistant = true` 且 `dispatch_reason = guided_queue`。
- 出处：`src-tauri/src/features/chat/scheduler.rs:85`、`src-tauri/src/features/chat/scheduler/queue_management.rs:484`

### 提醒（Reminder / ChatQueueMode::Reminder）
- 定义：第三种队列模式——与引导同形入队并落历史，但 `activate_assistant` 保持 `false`，不激活主助理、不打断在跑轮次与外部轮次，也不参与打断与让位判据，队列里只有提醒时认领后只写历史不开轮次。
- 出处：`src-tauri/src/features/chat/scheduler.rs:85`、`src-tauri/src/features/chat/scheduler/queue_management.rs:824`

### 待处理事件（ChatPendingEvent）
- 定义：调度队列里的待持久化事件结构，字段含 `id`、`conversation_id`、`created_at`、`created_at_ms`、`source`、`queue_mode`（默认 `Normal`）、`held`、`messages`、`activate_assistant`、`assistant_message_id`、`session_info`、`runtime_context`、`sender_info`，消息只有经 `CommitHistory` 写入仓库后才算正式生效。
- 出处：`src-tauri/src/features/chat/scheduler.rs:106`、`src-tauri/src/features/chat/scheduler.rs:67`

### 事件来源（ChatEventSource）
- 定义：事件来源枚举，现役取值为 `user`、`delegate`、`system`、`remote_im`、`team`；`task` 是枚举残留、现役代码无生产构造点。
- 出处：`src-tauri/src/features/chat/scheduler.rs:67`

### 挂起（held）
- 定义：`ChatPendingEvent.held = true` 表示该事件挂起，认领与引导/提醒触发都跳过它，也不计入「待处理」判空口径，事件仍留在 `pending_queue` 中；手动挂起命令只接受非 `Guided`/非 `Reminder` 的 `ChatEventSource::User` 事件（界面文案「挂起」「解除挂起」），调度失败时系统会把当前会话未认领的全部 `User` 事件自动置为挂起（不论其队列模式），其它来源不挂起；解除挂起时按原队列模式唤醒引导队列或普通队列处理。
- 出处：`src-tauri/src/features/chat/scheduler/queue_management.rs:239`、`src-tauri/src/features/chat/scheduler/queue_management.rs:310`、`src-tauri/src/features/chat/scheduler/continuation_processing.rs:319`、`src/locales/zh-CN.json:2687`

### 调度失败队列处理（failure hold）
- 定义：一轮调度 `batch_outcome = Err` 时先回传本批错误，再把当前会话队列中未认领的 `source = User` 事件自动置为 `held = true`；系统、远程 IM、队伍、委托等其它来源不挂起，随后照常走引导优先与普通队列认领，系统引导仍可插入并重开一轮，队列只剩挂起用户消息时按「会话已停下」收口。
- 出处：`src-tauri/src/features/chat/scheduler/continuation_processing.rs:319`、`src-tauri/src/features/chat/scheduler/continuation_processing.rs:468`、`src-tauri/src/features/chat/scheduler/queue_management.rs:310`

### 事件入站（ingress_chat_event）
- 定义：进入调度队列的唯一入口，在同一把流程锁内完成阻塞判定与入队——会话空闲、队列无待处理工作、无处理认领且并发未达上限时返回 `Direct` 由调用方直接开跑，否则压入 `ConversationRuntimeSlot.pending_queue` 返回 `Queued`，非目标续跑事件入站会清除该会话的 goal_continue 抑制标记。
- 出处：`src-tauri/src/features/chat/scheduler/queue_management.rs:873`

### 待处理队列（pending_queue）
- 定义：会话运行时槽上的内存队列 `VecDeque<ChatPendingEvent>`；队列本身不落盘为历史，但队列变动会同步一份 JSON 到 `active_dispatches` 表用于意外重启恢复，队列摘要经 `easy-call:chat-queue-snapshot` 推给前端。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1169`、`src-tauri/src/features/chat/scheduler/active_dispatch_sync.rs:45`

### 活跃调度记录（ActiveDispatchRecord）
- 定义：意外重启恢复用的 SQLite 持久化记录（表 `active_dispatches`），只保存哪个会话在调度与当前排着的队列 JSON；进调度与队列变动时同步，会话在跑或队列非空（用原始判空，只剩挂起项仍落盘）时保留记录，两者都不成立才删行。
- 出处：`src-tauri/src/features/chat/message_store/active_dispatch.rs:7`、`src-tauri/src/features/chat/scheduler/queue_management.rs:782`

### 中断恢复引导（recovery guided event）
- 定义：应用启动时若存在 `active_dispatches` 记录，就为其会话构造一条系统引导事件并投递，提示主助理接续被中断的轮次，引导文案由调用方传入、读不到时才用默认常量。
- 出处：`src-tauri/src/features/chat/scheduler.rs:2189`

### 续调度检查（CheckContinuation）
- 定义：调度状态机第 7 状态，判断本会话是否还有活（目标续跑、引导/提醒队列），有活则回到状态 1 重新入调度，无活则结束本次调度；目标续跑受 goal_continue 抑制标记约束。
- 出处：`src-tauri/src/features/chat/scheduler/dispatch_fsm.rs:13`、`src-tauri/src/features/chat/scheduler/continuation_processing.rs:281`

### 目标续跑消息（goal_continue）
- 定义：会话开启 `active_goal` 且空闲后，调度器自动构造并投递的系统续跑消息，`providerMeta.messageKind = "goal_continue"`、`speaker_agent_id` 为系统人格、`event_source = "goal_continue"`、`dispatch_reason = "active_goal"`，下一次非目标续跑事件入站会清除该会话的抑制标记。
- 出处：`src-tauri/src/features/chat/scheduler/continuation_processing.rs:28`、`src-tauri/src/features/chat/scheduler/queue_management.rs:873`

### 会话激活事件（activation_event）
- 定义：Webhook 或外部脚本凭激活令牌投递到指定会话的事件入口，以系统身份构造 `role = assistant`、`speaker_agent_id = SYSTEM_PERSONA_ID`、`providerMeta.messageKind = "activation_event"`（并带 `activationEvent: true`）的消息，固定 `source = System`、`queue_mode = Guided`、`activate_assistant = true`，秘书会话只读并拒绝作为目标。
- 出处：`src-tauri/src/features/chat/conversation_activation.rs:11`

### 系统引导消息
- 定义：入队口径固定为 `source = System` + `queue_mode = Guided` + `activate_assistant = true` 的正式会话消息，用于会话间通知、后台任务结果/失败/超时写回、重启恢复等需要主助理接住的场景。
- 出处：`src-tauri/src/features/chat/conversation_service/session_notification_support.rs:322`

### 会话通知（session_notification）
- 定义：系统向会话写回的通知消息类型，`providerMeta.messageKind = "session_notification"`；`enqueue_session_notification_dispatch` 默认以 `Guided` 模式入队，`enqueue_system_user_forward_as_reminder` 以 `Reminder` 入队只留痕不激活，`enqueue_system_user_forward_as_guided` 以 `Guided` 入队让助手接住结果。
- 出处：`src-tauri/src/features/chat/conversation_service/session_notification_support.rs:146`、`src-tauri/src/features/chat/conversation_service/session_notification_support.rs:305`

### 运行上下文（RuntimeContext）
- 定义：随事件/请求传递的轻量元数据，含 `request_id`、`dispatch_id`、`origin_conversation_id`、`target_conversation_id`、`root_conversation_id`、`executor_agent_id`、`model_config_id`、`event_source`、`dispatch_reason`、`trusted_prompt_usage`、`bound_remote_im_activation_source` 与可序列化的 `remote_im_dynamic_boundary`，另有仅进程内传递的 `round_owner`、`compaction_preserved_messages`、`compaction_preserved_messages_ready`、`tool_round_limit`、`remote_im_reply_length_constraint`、`plan_compaction`。
- 出处：`src-tauri/src/features/core/domain/types_requests.rs:281`

### 压缩保留消息（CompactionPreservedMessages）
- 定义：压缩时保留「一轮已完成但尚未写入旧段」的 assistant 正文、活动思维链与工具历史事件，通过 `RuntimeContext.compaction_preserved_messages`（仅进程内传递）交给压缩后的新调度，构造时会剥掉工具事件里的 `usage`。
- 出处：`src-tauri/src/features/core/domain/types_requests.rs:346`

### 聚合 assistant 消息
- 定义：真相层一条 `ChatMessage` 即一次 AI 调度的聚合结果，字段含 `parts`、`extra_text_blocks`、`provider_meta`、`tool_call`、`mcp_call`、`meme_annotations`；最终正文在 `parts[*].text`，工具轮次在 `toolCall[]`，思维链在 `providerMeta.reasoningStandard`，持久化真相层没有 `contentBlocks`（那是前端流式投影）。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:187`、`src-tauri/src/features/chat/message_semantics.rs:360`

### 消息组多行存储（group_lines）
- 定义：真相层一条聚合 `ChatMessage` 落盘为一组多行 JSONL 的 zstd 压缩块，行 `kind` 取 `tool`、`assistant`、`message`；普通无工具消息必须是组内唯一有效行，工具行按序拆行并按序拼接、不做 call/result 配对假设。
- 出处：`src-tauri/src/features/chat/message_store/group_lines.rs:19`

### 思维链二分（reasoning_content / providerMeta.reasoningStandard）
- 定义：`toolCall[*].reasoning_content` 只属于某一轮工具调用之前的思维链，`providerMeta.reasoningStandard` 只属于最终答复文本的思维链，重建请求体时两者分别原样保留，禁止互相覆盖或把多轮思维链拼接写入 `reasoningStandard`。
- 出处：`src-tauri/src/features/chat/message_semantics.rs:360`

### 请求体折叠（fold_request_messages_to_assistant_content）
- 定义：调度未完成前缓存的是模型请求体序列新增消息（逐条 assistant tool-call、tool 结果、最终 assistant 文本），完成或中止时由 `fold_request_messages_to_assistant_content` 把这些消息重新折叠回一条聚合 assistant 消息再写入真相层。
- 出处：`src-tauri/src/features/chat/message_semantics.rs:360`

### 流式块（AssistantStreamBlock）
- 定义：流式输出期间的增量块结构，字段含 `reasoning`、`text`、`tools`、`pending_text_break`，流式期间写入流式运行缓存，完成或停止时不重建，是投影而不是正式正文。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1232`

### 流式运行缓存（ConversationStreamRuntimeCache）
- 定义：当前轮次的轻量流式快照，含 `activation_id`、`request_id`、`agent_id`、`assistant_text`、`activity_reasoning_text`、`tool_status_text`、`tool_status_state`、`stream_blocks`、`persisted_assistant_message_id`、上下文用量指标与 `scheduling_state`，随运行态快照下发前端。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1194`、`src-tauri/src/features/chat/scheduler.rs:230`

### 轮次事件（round events）
- 定义：前端聊天轮次生命周期事件 `easy-call:history-flushed` → `easy-call:round-started` → `easy-call:assistant-delta`/工具事件 → `easy-call:round-completed` 或 `round-failed`，事件可能丢失、重复或乱序，前端必须按会话 ID、assistant message ID、activation/request ID 与 generation 匹配过滤。
- 出处：`src-tauri/src/features/chat/scheduler.rs:253`

### 前台恢复决策（foreground recovery decision）
- 定义：前端恢复先对账 `runtime snapshot → assistant message ID → activation/request → stream revision → transport probe`，再从 `keep`、`probe_stream`、`resume_stream`、`refresh_target_message`、`reload_conversation` 中选最小动作；`keep` 不调用完整会话打开，目标消息已知时不整读历史，`probe_stream` 需收到当前会话回环事件才算健康。
- 出处：`src/features/chat/composables/foreground-recovery-decision.ts:1`

### 会话元数据视图（ConversationMetaView）
- 定义：会话列表/批量查询使用的展示视图，由会话元数据派生且不携带 `messages`；需要正文时必须显式调用快照或分页消息接口，不得整读 `Conversation.messages`。
- 出处：`src-tauri/src/features/chat/conversation_service/conversation_service_v2.rs:83`

### 平台（RemoteImChannelConfig）
- 定义：远程 IM 的平台配置实体，一个平台一个文件 `config/remote_contacts/<id>.json`（目录名为历史遗留），字段含 `behavior_settings`，联系人的 `channel_id` 引用其 `id`。
- 出处：`src-tauri/src/features/core/domain/types_config.rs:1259`、`src-tauri/src/features/config/config_files.rs:238`

### 远程联系人（RemoteImContact）
- 定义：平台下的联系人配置，存于 `state.sqlite.remote_im_contacts`，字段 `channel_id` 指向平台配置 id，平台与联系人一对多；结构仍保留 `mute_keywords`、`unmute_keywords`、`patience_seconds`、`mute_duration_seconds`、`group_reply_pacing` 等旧行为字段，但现役判定不读取这些字段。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:126`、`src-tauri/src/features/state/state_db.rs:90`、`src-tauri/src/features/remote_im.rs:625`

### 平台行为设置（RemoteImChannelBehaviorSettings）
- 定义：平台级静态行为参数，是该平台全部联系人的消息过滤、闭嘴/张嘴、何时应答、在场与群聊巡检策略的唯一真值，读取时由 `effective_remote_im_group_reply_pacing` 归一化（下限、非法值回退默认）。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:267`、`src-tauri/src/features/remote_im/group_reply_energy.rs:8`、`src-tauri/src/features/remote_im.rs:625`

### 入站缓冲防抖（RemoteImInboundBucket）
- 定义：远程 IM 入站消息先按「平台 + 联系人类型 + 联系人 ID」进入内存缓冲，不立刻落库，每条新消息重置 1 秒静默窗口（`REMOTE_IM_INBOUND_BUFFER_QUIET_MS = 1_000`），窗口内重推按平台消息 ID 去重，安静后统一批量入库；缓冲是内存态，窗口内进程崩溃会丢这 1 秒内消息。
- 出处：`src-tauri/src/features/remote_im/contact_commands.rs:2087`、`src-tauri/src/features/remote_im/contact_commands.rs:2091`

### 已处理游标（processed_cursor_message_id）
- 定义：联系人检查点上的群聊巡检游标，回答巡检读到哪条消息；唯一写入口在 `cursor.rs`，推进必须单调（新游标晚于旧游标），无法确认时保持原值并告警；原游标消息因压缩/清理不存在时，改为从最新压缩摘要之后开始读并把游标重置到摘要。
- 出处：`src-tauri/src/features/remote_im/cursor.rs:65`、`src-tauri/src/features/core/domain/types_storage.rs:323`

### 看群闹钟 / 巡检排期（RemoteImInspectionSchedule）
- 定义：同一联系人同一时刻最多存在一条看群排期（`next_inspection` 中的一项），每次排期覆盖上一条并起一次性定时器，到期认领时排期项消失；本轮结束即休眠，下一次巡检只由新消息入库起，不存在无消息空转的常驻循环，被覆盖的旧闹钟醒来按到期时刻比对自动作废。
- 出处：`src-tauri/src/features/remote_im/group_reply_state.rs:15`、`src-tauri/src/features/remote_im/group_reply_state.rs:23`

### 点名加速（Mention）
- 定义：消息命中点名关键词时的巡检路径，将当前排期的剩余等待缩短到 `assistant_debounce_seconds`（默认 1 秒），剩余更短就保持剩余、绝不后推；到期跳过能量门槛与回复冷却、不经过秘书判断直接交付主助理/联系人会话，等待期间普通消息静默入库、不顺延点名闹钟，点名看群仍读完整观察区间。
- 出处：`src-tauri/src/features/remote_im/reply_debounce.rs:84`、`src-tauri/src/features/remote_im.rs:795`

### 常规巡检（NonMention）
- 定义：群聊在场期间非点名消息的看群排期路径，本次间隔 = `max(1s, secretary_inspection_seconds × (1 + Uniform[-inspection_jitter_ratio, +inspection_jitter_ratio]))`（默认基础 60 秒、波动 0.2，即 48–72 秒），等待期间新消息不重置闹钟，到期读完整观察区间、结算正负词并推进游标，若能量 `E ≤ 0` 或在回复冷却期内则不调秘书、游标不动、重置下一次巡检。
- 出处：`src-tauri/src/features/remote_im/group_reply_state.rs:59`、`src-tauri/src/features/remote_im.rs:795`

### 在场 / 离场（RemoteImPresenceState）
- 定义：群聊联系人的参与状态，取值 `Away`（离场）与 `Present`（在场），私聊不使用；联系人处于 `Present` 时排 `patience_seconds`（默认 60 秒）耐心计时，超时且无活跃应答时回到 `Away`，每次确认保持 `Present` 都必须同时刷新 `last_presence_at` 并重排耐心计时。
- 出处：`src-tauri/src/features/core/domain/runtime_types.rs:135`、`src-tauri/src/features/remote_im/presence_lifecycle.rs:61`

### 闭嘴 / 张嘴期（mute_until）
- 定义：群聊联系人运行时以 `mute_until` 表示闭嘴状态，命中平台闭嘴词（默认「闭嘴」）进入闭嘴期并持续 `mute_duration_seconds`（默认 600 秒），命中张嘴词（默认「张嘴」）或到期解除；闭嘴期间清除该联系人看群闹钟、新消息只入库不启动巡检，定时任务触发时、创建/引导应答前以及外发前都再次检查闭嘴。
- 出处：`src-tauri/src/features/remote_im/reply_debounce.rs:52`、`src-tauri/src/features/remote_im/reply_debounce.rs:257`

### 群聊能量账本（energy）
- 定义：每个群聊联系人的运行时能量 `E`，范围为 `[-M, M]`（默认 `M = 100`，初始 `E = M`），按需计算恢复 `E(t) = clamp(-M, M, E(上次) + energy_recovery_per_second(默认 0.6) × 经过秒数)`，无后台计时器、只持久化 `energy` 与 `energy_updated_at`；非点名巡检要求读取时 `E > 0`，`E ≤ 0` 时只重置巡检时间、游标不动、不调用秘书。
- 出处：`src-tauri/src/features/remote_im/group_reply_energy.rs:52`、`src-tauri/src/features/core/domain/types_storage.rs:323`

### 逐轮外发扣能（reply energy cost）
- 定义：群聊主助理采用「每轮模型产出正文后先外发给群成员、再执行本轮工具调用」的逐轮外发模式，每轮外发按「基础发言消耗（默认 14）+ 有效字数 × 每字消耗（默认 0.12）」扣能并 clamp 到 `[-M, M]`，扣成负数照扣、不阻止当前回复，外发结果只记日志不停摆，某轮正文为空不扣能；正负词结算默认 +6 / -15，本轮正向与负向各自最多 `20% × M`。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:206`、`src-tauri/src/features/remote_im/group_reply_energy.rs:8`

### 焦点指令（focus instructions）
- 定义：平台可编辑短语列表（默认含「分析」「总结」「好好想想」等），巡检批命中任一焦点短语时本批标记 `focus = true`，注入给 LLM 的回复长度软约束由常规上限（默认 20 有效文本单位）切到焦点上限（默认 200），不强制回复、不绕过点名/能量/冷却/秘书判断。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:206`、`src-tauri/src/features/remote_im/group_reply_focus.rs:1`

### 回复冷却（reply cooldown）
- 定义：群聊非点名回复后的外发冷却期，默认 `reply_cooldown_seconds = 10` 秒；冷却期内巡检照常走完，发现仍在冷却时保留消息、游标不动并开始下一个随机巡检周期，点名路径跳过冷却检查。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:206`、`src-tauri/src/features/remote_im/group_reply_energy.rs:2`

### 入场模式（activation_mode）
- 定义：群聊联系人控制「入库消息是否进入在场」的入口策略，合法取值为 `always`、`keyword`、`never`（非法值归一为 `never`，默认 `never`）；未通过入场判定的消息只保留在会话流水，不创建看群闹钟、不调用模型，私聊不使用。
- 出处：`src-tauri/src/features/remote_im.rs:495`、`src-tauri/src/features/remote_im.rs:795`

### 巡检批 / 待回应片段 / 未巡检流水
- 定义：巡检读出「旧游标之后到最新消息」的连续观察区间，只保留非 `assistant` 消息并限制在 50 条且 10 KiB 以内（超限保留最新尾部），作为一批搬运为联系人会话的 `Guided` 引导事件，落盘后成为待回应片段；秘书视角称巡检批，主/联系人会话视角称待回应片段，巡检读取但未触发搬运的区间仅称未巡检流水。
- 出处：`src-tauri/src/features/chat/scheduler/remote_im_processing.rs:508`、`src-tauri/src/features/chat/scheduler/remote_im_processing.rs:135`

### 秘书判断（RemoteImSecretaryDecision）
- 定义：非点名巡检批交给快速模型判断是否回复，输出 `shouldReply` 与 `reason`；`response_strategy = always_reply` 或无快速模型配置时直接 `shouldReply = true`，模型调用失败或超时按不回降级；模型只做判断不代写回复，工作账本当前固定传「（无）」。
- 出处：`src-tauri/src/features/remote_im/secretary_decision.rs:11`、`src-tauri/src/features/remote_im/secretary_decision.rs:407`、`src-tauri/src/features/chat/scheduler/remote_im_processing.rs:230`

### 私聊直通（private inbound）
- 定义：远程私聊消息不做入场判定、不走秘书、不受能量/闭嘴/在场约束，消息入库后直接以 `Guided` 引导事件进入联系人会话（`activate_assistant = true`），由当前联系人会话的主助理调度应答。
- 出处：`src-tauri/src/features/remote_im/contact_commands.rs:2596`、`src-tauri/src/features/chat/scheduler/remote_im_processing.rs:97`

### 群聊流水仓与联系人会话搬运
- 定义：群聊入站全量流水统一写入秘书子会话，入库后才做入场判定；通过入场判定后，巡检排期在闹钟到期时从秘书子会话读出区间、结算并推进游标，秘书判定回复（或点名直达）才把待回应片段搬运成联系人会话的 `Guided` 引导事件，未触发回应的流水留在秘书仓以保持联系人会话上下文前缀稳定。
- 出处：`src-tauri/src/features/remote_im/contact_commands.rs:2466`、`src-tauri/src/features/chat/scheduler/remote_im_processing.rs:135`

**易混点**：队列 `Normal` 只让位给未挂起的 `Guided`，`Reminder` 不参与让位也不激活主助理；`ChatEventSource.task` 是无生产者的遗留枚举派；`Guided` 是唯一会在认领时置 `activate_assistant = true` 的队列模式。`docs/queue-and-guided-semantics.md` 未记载 `Reminder`，`docs/remote_im_state_machine.md` 与 `docs/remote_im_context_management.md` 中群聊流水写入会话的旧描述、`targetDelegateId` 路由与工作账本口径与当前代码不符，以本表出处为准。

## 二、会话与归档

### 会话（Conversation）
- 定义：包含 metadata 字段与 `messages` 的完整会话模型，所有业务读写经 `ConversationServiceV2`，除显式批准的恢复/修复/全量导入导出流程外，任何业务代码不得绕过服务层直接读写消息仓库的 blocks / index / manifest / meta。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1053`、`src-tauri/src/features/chat/conversation_service/conversation_service_v2.rs:83`

### 会话种类（conversation_kind）
- 定义：会话元数据字段 `conversation_kind` 的取值常量，现役有 `chat`、`side_chat`、`system_notification`、`delegate`、`remote_im_contact`、`acp`；它不是消息 `role`，也不是消息组行的 `kind`。
- 出处：`src-tauri/src/features/core/domain/constants.rs:67`、`src-tauri/src/features/core/domain/constants.rs:71`、`src-tauri/src/features/core/domain/constants.rs:73`

### 本地普通会话
- 定义：`conversation_kind` 为 `chat` 或 `side_chat` 的本地会话，判据为 `conversation_kind_is_local_chat`，归档只允许未归档的本地普通会话。
- 出处：`src-tauri/src/features/chat/conversation.rs:315`

### 本地主会话
- 定义：`conversation_kind = chat` 的本地会话，判据为 `conversation_kind_is_local_main_chat`，仅它可使用 `wrap_up`、`mark_chapter`、`question` 等工具并作为看板门控条件。
- 出处：`src-tauri/src/features/chat/conversation.rs:332`

### 联系人会话（remote_im_contact）
- 定义：`conversation_kind = remote_im_contact` 的会话，远程联系人绑定到该会话；私聊消息以 `Guided` 事件直接进入，群聊只接收秘书搬运的待回应片段而不保存群聊全量流水，状态机语境亦称「专家会话」。
- 出处：`src-tauri/src/features/core/domain/constants.rs:71`、`src-tauri/src/features/remote_im/contact_commands.rs:2466`

### 专家会话
- 定义：状态机文档对 `conversation_kind = remote_im_contact` 会话的称谓，与「联系人会话」是同一实体，群聊全量流水在它的秘书子会话，专家会话只接收搬运片段。
- 出处：`src-tauri/src/features/remote_im/contact_commands.rs:2466`、`src-tauri/src/features/remote_im/secretary_conversation.rs:104`

### 秘书会话（secretary conversation）
- 定义：挂在联系人会话下的 `side_chat` 只读子会话（无 `team.membership`、`parent_conversation_id` 指向联系人会话），是群聊全量流水仓与巡检读取来源，一切直接写入（发送、提交、@派发、调度目标）都会被拒绝。
- 出处：`src-tauri/src/features/remote_im/secretary_conversation.rs:9`、`src-tauri/src/features/remote_im/secretary_conversation.rs:104`

### ACP 会话（acp）
- 定义：`conversation_kind = acp` 的会话，由外部 ACP 客户端或系统命令创建，供外部会话经 ACP 协议接入。
- 出处：`src-tauri/src/features/core/domain/constants.rs:73`、`src-tauri/src/features/chat/conversation_service/mutations.rs:452`

### 系统人格（SYSTEM_PERSONA_ID）
- 定义：值为 `system-persona` 的系统身份，用于系统引导消息、activation_event、goal_continue、team_message、team_notice 等非人类发言的 `speaker_agent_id`。
- 出处：`src-tauri/src/features/core/domain/constants.rs:57`

### 系统通知会话（system_notification）
- 定义：`conversation_kind = system_notification` 且使用 `SYSTEM_NOTIFICATION_CONVERSATION_ID = "system-notification-conversation"` 的会话，不参与 viewer 占用冲突、不允许普通发言，全局定时器在这里起委托。
- 出处：`src-tauri/src/features/core/domain/constants.rs:66`

### 会话模式（ConversationMode）
- 定义：会话模式枚举 `Plan`、`Escort`、`Goal`，运行时槽中对应互斥字段 `plan_mode`、`escort_mode`、`goal_mode`。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1162`、`src-tauri/src/features/core/domain/types_chat.rs:1169`

### 会话运行时槽（ConversationRuntimeSlot）
- 定义：按 `conversation_id` 存的纯内存账本，不落盘、重启清空，含 `state`、`pending_queue`、`stream_cache`、互斥的 `plan_mode`/`escort_mode`/`goal_mode`、`wheelchair_delegate_id`、`wheelchair_suggestion`、`current_todos`、`last_activity_at`、`round_owner`。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1169`

### 主助理（main assistant）
- 定义：会话前台唯一执行者，同一会话任意时刻最多 1 个前台轮次；主助理在流式或整理上下文时普通队列消息不能插入当前轮次，只有引导可在一次工具执行完成切点截断并重开调度。
- 出处：`src-tauri/src/features/chat/scheduler.rs:45`、`src-tauri/src/features/chat/scheduler/queue_management.rs:484`

### 活跃计划记录（active_plan_records）
- 定义：`chat_metadata.sqlite` 中保存会话当前计划记录的表，`plan` 工具的 `complete` 动作标记对应记录完成。
- 出处：`src-tauri/src/features/chat/message_store/sqlite.rs:402`

### 归档（archive）
- 定义：把未归档的本地普通会话置为 `status = "archived"` 并写入 `archived_at`、清空 `fast_request_turns`、清理该会话截图目录，归档后不再出现在活动会话列表并触发归档管线（含归档反思），归档不是删除会话记录。
- 出处：`src-tauri/src/features/chat/conversation_service/archive_lifecycle.rs:614`

### 取消归档（unarchive）
- 定义：将已归档会话恢复为未归档状态的操作，由 `unarchive_archive` 负责。
- 出处：`src-tauri/src/features/chat/conversation_service/archive_lifecycle.rs:179`

### 归档管线 / 归档反思（archive reflection）
- 定义：归档触发的模型提炼流程，两道门槛为 user + assistant 消息数不超过 3 时跳过、正文 token 估算低于 1000 时跳过摘要提炼，跳过或失败不阻塞归档主流程。
- 出处：`src-tauri/src/features/system/commands/archive_pipeline.rs:220`、`src-tauri/src/features/system/commands/archive_pipeline.rs:221`、`src-tauri/src/features/system/commands/archive_pipeline.rs:441`、`src-tauri/src/features/system/commands/conversation_archive.rs:586`

### 上下文压缩（context compaction）
- 定义：当本轮 `usage_ratio >= FORCE_CONTEXT_USAGE_RATIO`（`0.90`）且会话已有 assistant 回复时触发的上下文整理，结束本次调度并重开新调度（固定从 `PrepareContext` 起跑），写入压缩消息、清空 `loaded_mcp_tools`，并为压缩后的新调度保留尚未写入旧段的 assistant 内容。
- 出处：`src-tauri/src/features/chat/conversation.rs:1556`、`src-tauri/src/features/chat/conversation_service/archive_lifecycle.rs:394`

### 压缩消息（context_compaction / summary_context_seed）
- 定义：写入会话历史的上下文整理/摘要消息，`providerMeta.messageKind` 为 `context_compaction` 或 `summary_context_seed`；上下文组装以最后一条此类消息为边界、其后才重新拼历史，远程群聊游标失效时也从最新压缩摘要之后重读并把游标重置到摘要。
- 出处：`src-tauri/src/features/chat/conversation.rs:2784`、`src-tauri/src/features/remote_im/cursor.rs:65`

### 系统提示词缓存（system_prompt_text_cache）
- 定义：按会话缓存最终 system prompt 文本，命中即返回、不 stat 工作区文件，仅由显式标脏（`PromptCacheDirtyKind::SystemSource` / `SystemEnvironment`）置脏后下次取用时再重建，另有 agent 级与 conversation 环境级缓存。
- 出处：`src-tauri/src/features/chat/prompt_manager.rs:48`、`src-tauri/src/features/chat/prompt_manager.rs:104`

**易混点**：「本地普通会话」（`chat` + `side_chat`）是「本地主会话」（仅 `chat`）的超集，归档接受前者而 `wrap_up`/`mark_chapter`/`question` 只接受后者；「联系人会话」与「专家会话」是同一 `remote_im_contact` 实体（状态机语境用后者）；「归档」「上下文压缩」「删除会话」互不等同，归档反思也不等于后台记忆打分链路。

## 三、工具与运行时

### 内置工具（Builtin Tool / BuiltinToolPolicy）
- 定义：PAI 自身编译进运行时的工具（如 `update_todo`、`exec`、`delegate`），每一项都在 `BUILTIN_TOOL_POLICY_TABLE` 登记一行策略，与外部 MCP 工具相区分。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:58`

### 工具策略条目（BuiltinToolPolicy）
- 定义：每个内置工具的策略行，字段为 `id`、`permission_class`、`runtime_scope`、`prompt_rule_id`、`visible_in_permission_lists`，决定权限类别、可用会话范围与是否显示在权限列表。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:42`

### 工具权限类别（BuiltinToolPermissionClass）
- 定义：内置工具是否受人格权限控制的四档分类 `PermissionControlled`、`SystemExempt`、`LocalConversationExempt`、`ContactCapabilityExempt`，只有 `PermissionControlled` 会查 `AgentPermissionControl`。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:4`

### 工具运行时作用域（BuiltinToolRuntimeScope）
- 定义：内置工具允许挂载的会话范围枚举 `Any`、`LocalConversation`、`LocalMainChatOnly`、`DeepRecallDelegate`、`ResolvedTimerConversation`、`BoundContactWithFileSending`、`NotRemoteGroup`、`NeverAttach`，不满足时由 `builtin_tool_runtime_unavailable_reason` 给出不可用原因。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:12`

### 运行时来源作用域（RuntimeToolOriginScope）
- 定义：按会话来源划分的四值枚举 `Local`、`RemotePrivate`、`RemoteGroup`、`RemoteUnknown`，`NotRemoteGroup` 等运行时作用域门控按它判定。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:27`

### 人格权限控制（AgentPermissionControl）
- 定义：人格级的工具/Skill/MCP 白黑名单配置 `{enabled, mode(whitelist|blacklist), builtin_tool_names, skill_names, mcp_tool_names}`，`enabled = false` 时不限制，默认 `mode = blacklist`，仅对 `PermissionControlled` 类内置工具生效。
- 出处：`src-tauri/src/features/core/domain/types_config.rs:408`

### 权限分类枚举（AgentPermissionCategory）
- 定义：人格权限名单的分类枚举，取值为 `BuiltinTool`、`Skill`、`McpTool`。
- 出处：`src-tauri/src/features/core/domain/types_storage.rs:481`

### 运行时工具装配（RuntimeToolAssembly）
- 定义：为一次调度解析可用工具的结果结构，字段为 `tools`、`tool_definitions`、`tool_manifest`。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/types.rs:22`

### 工具装配入口（assemble_runtime_tools）
- 定义：生成 `RuntimeToolAssembly` 的入口函数，按 `RuntimeToolPolicy`、人格权限、MCP 加载状态与团队角色过滤工具。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1181`

### 运行时工具策略（RuntimeToolPolicy）
- 定义：装配阶段输入的会话上下文结构，含 `conversation_resolved`、`local_conversation`、`main_chat_conversation`、`delegate_conversation`、`remote_reply_delegate`、`contact_send_files_allowed`、`origin_scope`、`deep_recall_delegate`、`browser_instance_key` 等字段。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:570`

### 工具清单项（tool_manifest_item）
- 定义：`tool_manifest_item` 是返回 JSON 对象的自由函数（仓库中没有同名结构体），每项含 `source`、`name`、`enabled`、`attached`、`reason`，说明每个工具为何挂上或未挂上；装配产物 `tool_manifest` 为 `Vec<Value>`。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/types.rs:22`

### 工具来源枚举（CachedRuntimeToolSource）
- 定义：内部枚举 `Builtin` 与 `Mcp{server_id, server_name, runtime_tool_name}`，其 `source_label` 产出清单 JSON 中的字符串 `"builtin"` 或 `"mcp:{server_id}"`，枚举本身不是 `source` 字段的取值。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:18`

### 工具定义（ProviderToolDefinition）
- 定义：发给模型供应商的工具 schema，含 `name`、`description`、`parameters`（JSON Schema），由 `RuntimeToolMetadata::provider_tool_definition` 提供。
- 出处：`src-tauri/src/features/chat/model_runtime/runtime_abstractions.rs:2`

### 运行时工具 trait（RuntimeToolDyn）
- 定义：工具实现接口，提供 `name`、`timeout_override`、`is_mcp_tool`、`call_json`。
- 出处：`src-tauri/src/features/chat/model_runtime/runtime_abstractions.rs:33`

### 运行时值工具（RuntimeValueTool）
- 定义：按常量 `NAME` 与类型化参数结构收参的运行时值工具 trait。
- 出处：`src-tauri/src/features/chat/model_runtime/runtime_abstractions.rs:44`

### 执行前重新鉴权（AuthorizationCheckedRuntimeTool）
- 定义：对需要每次调用都复核权限的内置工具，在执行前走一次 `builtin_tool_requires_execution_reauthorization` 判定的包装层，而不是只在装配时校验一次。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:925`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:571`

### `update_todo`
- 定义：维护会话内存态任务清单的内置工具，硬校验只有 `in_progress` 不超过 1 条，3~7 步与收尾时 0 条 `in_progress` 是提示词约定；传 `todos` 全量重设时不能与 `advance`/`done`/`start` 混用，`done`/`start` 为 1-based 序号，传 `todos: []` 会被接受并清空收起清单。
- 出处：`src-tauri/src/features/system/tools/todo_mcp.rs:1`、`src-tauri/src/features/system/tools/todo_mcp.rs:53`、`src-tauri/src/features/system/tools/todo_mcp.rs:77`

### `wrap_up`（收尾卡片）
- 定义：仅本地主会话可用的收尾工具，`recap` 必填且代码只校验非空、`ask` 仅去空、`actions` 只取前 2 个（300/100 字上限只在工具描述中），调用后自动清空并收起 todo、返回卡片回执，须在最终正文之前调用。
- 出处：`src-tauri/src/features/system/tools/todo_mcp.rs:351`

### `mark_chapter`
- 定义：仅本地主会话可用的转录章节工具，把当前轮标为分隔条与目录项，`title` 不超过 40 字符（`MARK_CHAPTER_TITLE_MAX_CHARS`）、`summary` 可选。
- 出处：`src-tauri/src/features/system/tools/todo_mcp.rs:4`、`src-tauri/src/features/system/tools/todo_mcp.rs:419`

### `question` 工具 / 问题面板
- 定义：仅本地主会话可用的提问面板工具，`action = list|update`，题号单调递增不回收，单会话最多 8 题（`QUESTION_MAX_PER_CONVERSATION`）；`update` 只能新建（无 `number`）或覆盖（带 `number`），字段全空一律报错、没有通过工具清理题目的路径，题目只由用户答题或拒绝时移除，答题后端只删题、答案由前端作为普通用户消息发出。
- 出处：`src-tauri/src/features/system/tools/question_mcp.rs:1`、`src-tauri/src/features/question/model.rs:132`、`src-tauri/src/features/question/commands.rs:90`

### `plan` 工具与自动批准
- 定义：向用户呈现或结项一份计划的内置工具，`action = present|complete`，`path` 必须是已存在的 `.md` 文件且不超过 512 KiB（`PLAN_MARKDOWN_MAX_BYTES`），默认目录 `.pai/plan`；`present` 在非自动批准时回执置 `should_stop_tool_loop = true`，自动批准由 `plan_tool_should_auto_approve_present` 判定（`shell_autonomous_mode` 或联系人会话），`complete` 标记活跃计划记录完成。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_plan.rs:1`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_plan.rs:142`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_plan.rs:153`

### 目标（goal / ConversationGoalState）
- 定义：挂在会话元数据上的长期目标状态 `{goal_id, objective, status: active|complete|blocked|cancelled_by_user, started_at, ended_at, usage_start, usage_end}`；`create_goal` 在已有 active goal 时失败，`update_goal` 只接受 `complete`（需 `evidence`）或 `blocked`（需 `blocking_condition`），工具运行时作用域为 `NotRemoteGroup`、权限类别 `SystemExempt`。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:521`、`src-tauri/src/features/goal.rs:5`

### 定时器（timer / TimerRecord / timers 表）
- 定义：对外视图 `TimerRecord` 字段含 `id`、`message`、`conversation_id`、`dispatch_mode`、`enabled`、`run_at`、`cron`、`end_at`、`last_triggered_at`、`next_run_at`、`created_at`，持久表 `timers` 列用 `timer_id`、`run_at_utc`、`cron_expression`、`end_at_utc`、`next_run_at_utc`、`last_triggered_at_utc`、`created_at_utc` 等 `*_utc` 命名；`conversation_id` 为 NULL 表示全局定时器，只允许 `delegate` 且在系统通知会话起委托，委托会话禁止增删定时器（`remote_reply_delegate` 例外）。
- 出处：`src-tauri/src/features/timer/domain.rs:47`、`src-tauri/src/features/timer/domain.rs:89`、`src-tauri/src/features/state/state_db.rs:153`

### 终端审批卡（terminal approval）
- 定义：需要用户确认的终端操作通过事件 `easy-call:terminal-approval-request` 推给对话窗口，用户决定后广播 `easy-call:terminal-approval-resolved` 并回填等待方 channel，待审请求存于内存 `terminal_pending_approvals`。
- 出处：`src-tauri/src/features/system/tools/terminal/approval.rs:202`

### `exec`
- 定义：一次性 shell 命令工具，`description` 必填（缺了返回 `blockedReason = exec_requires_description`），`mode` 取 `wait|background`，`timeout_ms` 默认 300000，命令结束、失败或超时后进程树即回收，且只接受 `action = run`（非 `run` 报错）。
- 出处：`src-tauri/src/features/system/tools/terminal/exec.rs:902`、`src-tauri/src/features/system/tools/terminal/exec.rs:961`、`src-tauri/src/features/system/tools/terminal/exec.rs:990`

### 本地规则拦截与承诺（local_rule_blocked / commitment）
- 定义：`exec` 在非自主模式下命中高危命令本地规则时返回 `{ok:false, approved:false, blockedReason:"local_rule_blocked", commitmentHint:TERMINAL_EXEC_COMMITMENT_TEXT}`，要求模型先向用户说明危险并取得明确许可，再带 `commitment` 原文重调才放行，不是审批卡路径。
- 出处：`src-tauri/src/features/system/tools/terminal/exec.rs:9`、`src-tauri/src/features/system/tools/terminal/exec.rs:902`

### `server`
- 定义：启动长期本地服务并把 1–4 条可点地址登记到界面的工具，回执返回 `backgroundId`、`logPath` 与登记后的 `urls`。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:791`

### `background`
- 定义：管理本会话后台任务的工具，`action` 取 `list`、`status`、`kill`，覆盖 shell 后台运行与委托。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:1814`

### `operate` 与 `windows`
- 定义：桌面自动化工具对，`operate` 执行按行脚本的鼠标/键盘/截图动作，`windows` 只做窗口枚举与激活，两者列在 `PAI_MCP_BASE_COMMON_TOOLS` 中，且 `desktop_operate_enabled` 关闭时不挂载 `operate`。
- 出处：`src-tauri/src/features/mcp/pai_tool_server.rs:30`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1016`

### `config`
- 定义：读写 PAI 配置的工具，只有 `help`、`check`、`reload` 三条子命令，自身不做逐字段读写。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:594`

### 联系人发文件（contact_send_files）
- 定义：向绑定联系人发送文件的内置工具，作用域 `BoundContactWithFileSending`，只有所属会话绑定了联系人且 `allow_send && allow_send_files` 时才可挂载。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:373`

### 浏览器工具组（BROWSER_TOOL_NAMES）
- 定义：`browser_operate`、`browser_snapshot`、`browser_inspect`、`browser_console_logs`、`browser_network`、`browser_set_device`、`browser_pick_element`、`browser_gif_start`、`browser_gif_stop` 共 9 个工具，定义在 `crates/browser-tools`，作用域 `LocalConversation`，页面键 `browser_instance_key` 对主会话取自身 id、在役队员取队长会话 id（共用队长页面），委托会话无页面；所有会话页面共用一个 Chromium 进程与 `browser/shared` profile。
- 出处：`src-tauri/crates/browser-tools/src/tools.rs:10`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:58`

### 自动化哨兵（automation）
- 定义：会话内后台脚本管理工具，命令 `get`/`reload`，`get` 返回本会话 `automationDir`、一次性 activation token、endpoint、guide、tasks 与 recentLog；脚本放 `chat/conversations/<id>/automations/`，`automations.json` 格式为 `{tasks:[{id,command,intervalSeconds}]}`（缺 `intervalSeconds` 为常驻），脚本 stdout 单行 JSON `{"message": ...}` 投递进会话，令牌哈希存 `state.sqlite` 的 `activation_tokens` 表。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_automation.rs:1`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:1718`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:1745`

### 护航（wheelchair）与 `advise`
- 定义：主会话回复结束后发起的同人格只读审查委托（`kind = "wheelchair"`，最多 3 轮工具 `WHEELCHAIR_TOOL_ROUNDS`），仅护航委托会话额外挂载 `advise` 工具，用结构化参数 `target = user|assistant` 把建议发给用户私信或作为系统消息给助理，审查结果不写回会话历史、不触发会话写盘与状态机锁。
- 出处：`src-tauri/src/features/chat/conversation_wheelchair_service.rs:41`、`src-tauri/src/features/chat/conversation_wheelchair_service.rs:42`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1288`

### MCP 成员（MCP group member）
- 定义：一份 MCP 定义卡可包含多个成员服务器，挂载到运行时的工具名裸名补 `{成员名}_` 前缀、已带成员前缀的保持原样，注册、展示与 AI 调用统一使用该别名。
- 出处：`src-tauri/src/features/mcp/runtime_manager.rs:43`

### MCP 工具策略（McpToolPolicy / McpToolPoliciesFile）
- 定义：文件结构 `McpToolPoliciesFile {server_id, enabled, oauth_capable, tools: Vec<McpToolPolicy>}` 与条目结构 `McpToolPolicy {tool_name, enabled}`（缺省 true），判定函数为 `mcp_policy_enabled_for_tool`，定义内 `enabledTools`/`disabledTools` 再经 `mcp_definition_tool_filters` 过滤。
- 出处：`src-tauri/src/features/mcp/workspace.rs:9`、`src-tauri/src/features/core/domain/types_config.rs:305`、`src-tauri/src/features/mcp/runtime_manager.rs:919`

### 会话级 MCP（session MCP）
- 定义：由 ACP 客户端在 `session/new` 或 `session/load` 里带入的 MCP 服务器，只存内存 `session_servers.rs`，不写入落盘配置。
- 出处：`src-tauri/src/features/mcp/session_servers.rs:3`

### MCP 工具目录块与 `get_tool`
- 定义：由 `build_mcp_directory_block` 生成并注入系统提示的折叠目录，只列该人格有权限且兼容当前会话的 MCP 工具；这些工具默认折叠不挂载，模型需调 `get_tool`（`GETTOOL_TOOL_NAME`）按精确名加载进本会话的 `loaded_mcp_tools`（持久化在会话元数据，上下文压缩时清空，fork/委托不继承）。
- 出处：`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1692`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1612`

### PAI MCP 端点（pai_tool_server）
- 定义：PAI 在进程内用 axum 起的仅回环随机端口 MCP 服务，带一次性 token，路由为 `/mcp/{token}/{conversation_id}`；工具白名单按角色拼装：`PAI_MCP_BASE_COMMON_TOOLS`（9 项，含 `wrap_up`、`mark_chapter`、`question`、`plan`、`background`、`update_todo`、`operate`、`windows`、`pai_prompt`）加全部 browser 工具，队员另加 `PAI_MCP_MEMBER_TOOLS = [team_report]` 并剔除 `PAI_MCP_MEMBER_DENIED_TOOLS = [wrap_up]`，队长另加 `TEAM_LEADER_TOOL_NAMES`。
- 出处：`src-tauri/src/features/mcp/pai_tool_server.rs:30`、`src-tauri/src/features/mcp/pai_tool_server.rs:59`、`src-tauri/src/features/mcp/pai_tool_server.rs:65`

### `pai_prompt`
- 定义：名字存在但并非真实可执行工具，其工具描述就是本会话的 skill 清单文本。
- 出处：`src-tauri/src/features/mcp/pai_tool_server.rs:39`、`src-tauri/src/features/mcp/pai_tool_server.rs:52`

### Skill（技能）
- 定义：放在全局 `skills/` 或项目 `.pai/skills/` 的 `SKILL.md` 目录单元，经 `merged_available_skills` 合并，在人格权限里归 `AgentPermissionCategory::Skill` 控制。
- 出处：`src-tauri/src/features/skill/workspace.rs:930`、`src-tauri/src/features/core/domain/types_storage.rs:481`

### 常驻 skill 与可选 skill
- 定义：常驻 skill 由 `build_resident_skill_fulltext_block` 把全文注入系统提示，可选 skill 由 `build_optional_skill_reference_block` 只给名字与路径、模型需自行读 `SKILL.md`；全局启用状态存在 workspace 的 `skill-policies/<name>.json`（缺省 enabled = true）。
- 出处：`src-tauri/src/features/skill/workspace.rs:992`、`src-tauri/src/features/skill/workspace.rs:1031`、`src-tauri/src/features/skill/policy.rs:22`

**易混点**：`BuiltinToolRuntimeScope` 管会话种类硬门控、`RuntimeToolOriginScope` 管来源作用域、`BuiltinToolPermissionClass` 管人格权限名单，三者不要混；`tool_manifest_item` 的 `source` 是字符串 `"builtin"`/`"mcp:{server_id}"`，不是 `CachedRuntimeToolSource` 枚举本身；`question` 工具描述仍宣称三项全空可清理、`update_todo` 描述仍宣称不能传空数组、`wrap_up` 描述仍写 300/100 字上限，这些文案与代码校验不一致，以代码行为为准。

## 四、外部智能体与委托

### 外部智能体（external agent / ExternalAgentSpec）
- 定义：配置在人格 `AgentProfile.external` 上的外部 CLI/ACP 后端规格 `{backend, program, cwd, model, thinking_level, models}`，`backend` 小写取值包括 `claude`、`codebuddy`（复用 claude）、`codex`、`dsh`、`pi`、`copilot`、`muse` 及其他 ACP 后端，配置存 `config/external_agents/`。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:31`、`src-tauri/src/features/chat/external_turn.rs:217`

### 外部轮次（external turn）
- 定义：与内置调度平行的一条通道，不走 PAI 调度而把用户原话交给外部智能体，收流并落成一条 assistant 消息；轮次、队列、引导与「什么时候发下一条」仍归 PAI 调度层，引导消息入队时会请求打断正在跑的外部轮次但必须等 `run_external_turn` 返回、会话回到 `Idle` 后才继续出队，外部智能体一次只消费一条引导消息。
- 出处：`src-tauri/src/features/chat/external_turn.rs:1413`

### 外部智能体会话绑定（ExternalAgentBinding）
- 定义：会话元数据 `external_agent` 非空表示该会话走外部智能体通道，绑定里的 `session_id` 跟着会话走用于续接（仅当本轮实际可执行体程序未变时采纳），模型与档位属于会话，执行身份 backend/program/cwd 从人格 `external` 现读、不在会话上留副本。
- 出处：`src-tauri/src/features/chat/external_turn.rs:107`、`src-tauri/src/features/core/domain/types_chat.rs:1053`

### 外部对端会话清理（clear_bound_external_session_for_fresh_send）
- 定义：`team_send` 的 `context = fresh` 在目标绑定外部智能体时先清外部对端会话，`PeerUnsupported` 时降级为「本地已清、对端历史仍在」，忙碌或清理失败则不投递消息。
- 出处：`src-tauri/src/features/chat/external_turn.rs:501`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:2772`

### ACP 适配器（external-agent-acp）
- 定义：把外部智能体以 JSON-RPC over stdio 接入的客户端，流程为 `initialize → session/new（有 resume_session_id 则 session/load）→ session/prompt`，支持 `session/cancel` 宽限、附件块与 `usage_update`，外部智能体会话绑定 `external_agent.session_id` 用于续接。
- 出处：`src-tauri/crates/external-agent-acp/src/acp.rs:6`

### 委托（delegate / DelegateEntry）
- 定义：在独立委托会话中执行子任务的记录，字段含 `delegate_id`、`kind`、`conversation_id`、`parent_delegate_id`、`source_agent_id`、`target_agent_id`、`title`、`why`、`goal`、`prompt`、`todo`、`notify_assistant_when_done`、`call_stack`、`status`，其中 `prompt` 才是实际任务书、旧行由 `goal` 回填。
- 出处：`src-tauri/src/features/delegate/domain.rs:9`、`src-tauri/src/features/delegate/store.rs:128`、`src-tauri/src/features/delegate/store.rs:422`

### 委托会话（delegate）与工具会话键（chat_session_key）
- 定义：`conversation_kind = "delegate"` 的独立委托会话；工具层会话键由 `agent_id::conversation_id` 组成，远端回复委托多出第三段 `remote_reply_delegate:<delegate_id>`，`delegate_parse_session_parts` 负责拆段、需要真实会话 id 时必须用 `delegate_session_conversation_id` 解析，复合键不等于 `conversation_id` 也不等于 `delegate_id`。
- 出处：`src-tauri/src/features/core/domain/constants.rs:58`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/delegate_runtime.rs:1`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/delegate_runtime.rs:47`

### 委托种类（kind）
- 定义：委托记录的来源分类常量 `delegate`（模型通过工具发起）、`user_async_delegate`（用户侧异步）、`user_custom_delegate`（用户自定义）、`deeprecall`、`code_review`，另有护航专用 `wheelchair`。
- 出处：`src-tauri/src/features/core/domain/constants.rs:58`、`src-tauri/src/features/chat/conversation_wheelchair_service.rs:41`

### 委托工具（delegate / builtin_delegate）
- 定义：向子智能体或外部智能体派活的工具，`mode = wait|background`，`background` 不允许同人格或委托线程内递归，目标为外部智能体时拒绝 `model` 参数，靠 `call_stack` 防循环。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/delegate_dispatch.rs:1011`

### 委托状态与结果回写
- 定义：委托状态常量为 `running`、`delivered`、`completed`、`failed`，完成后以 `delegate_result` 消息 guided 回写到根会话（`append_delegate_result_message` / `enqueue_delegate_result_guided`）。
- 出处：`src-tauri/src/features/delegate/domain.rs:2`、`src-tauri/src/features/delegate/runtime.rs:313`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/delegate_runtime.rs:135`

### 子智能体（subagent）
- 定义：PAI 内置的 `explore`、`reviewer`、`support` 等子智能体身份，权限预设分开写内置工具白名单与 skill 白名单：explore 为 5 个内置工具、无 skill；reviewer 为同样 5 个内置工具 + skills `code-review`、`memory-generation`；support 为 5 个内置工具 + `meme`/`image_generate`/`image_edit`/`image_to_video` + skills `news-analyst`、`memory-generation`。
- 出处：`src-tauri/src/features/core/domain/types_config.rs:467`、`src-tauri/src/features/core/domain/types_config.rs:474`、`src-tauri/src/features/core/domain/types_config.rs:481`

### 队长与队员（leader / member / TeamState / TeamMemberEntry）
- 定义：队伍会话中队长持 `next_number` 与成员名册，队员持 `membership{leader_conversation_id, number, pending_report, pending_report_anchor}`；成员显示名格式为 `人格名 #N`，编号单调递增不回收，状态取 `active`|`dismissed`，成员记录字段含 `number`、`display_name`、`agent_id`、`conversation_id`、`name`、`duty`、`status`、`recruited_at`、`dismissed_at`。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:542`、`src-tauri/src/features/core/domain/types_chat.rs:560`

### 队长队伍工具集（TEAM_LEADER_TOOL_NAMES）
- 定义：队长专属的 10 个队伍工具 `team_info`、`team_candidates`、`team_recruit`、`team_send`、`team_read`、`team_model`、`team_dismiss_member`、`kanban_list`、`kanban_upsert`、`kanban_set_plan`；队员只能拿到 `team_report`，队员调用队长工具会报错。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:10`

### `team_report`
- 定义：队员向队长汇报的唯一工具，必填 `title`、`content`，`intent = report|question`，以 guided 消息发到队长会话并写隐藏提醒、清空队员的 `pending_report`；绑定了议题时按 `intent` 把议题推进到 `in_review`（report）或 `discussing`（question）。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:22`

### `team_read`
- 定义：读取队伍消息的工具，默认读 1 条、上限 10 条、摘要 200 字（`TEAM_READ_SUMMARY_MAX_CHARS`）、扫描上限 60（`TEAM_READ_SCAN_MAX_MESSAGES`）。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:42`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:45`

### `team_send`
- 定义：队长与队员互发消息的工具，`context` 取 `keep|fresh`；`fresh` 会落上下文分界并清空 `loaded_mcp_tools` 与 todo，目标绑定外部智能体时先清对端会话（`PeerUnsupported` 时降级说明），并不禁止对外部智能体使用，只有落盘阶段目标已切成外部智能体执行时才拒绝 `fresh` 并提示改用 `context = keep`。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:2772`、`src-tauri/src/features/chat/conversation_service/scheduler_history_flush.rs:95`、`src-tauri/src/features/chat/conversation_service/scheduler_history_flush.rs:163`、`src-tauri/src/features/chat/external_turn.rs:501`

### 队伍消息种类（team_message / team_notice）
- 定义：队伍消息落盘的两个消息种类常量，普通队伍消息为 `team_message`、队伍通知为 `team_notice`。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:23`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:33`

### 侧边聊天（side_chat）
- 定义：`conversation_kind = side_chat` 的会话，用户理解即「讨论一下」；无队员身份的是本地讨论会话、有 `team.membership` 的是队员会话，两者共用同一枚举值，讨论会话不提供队长队伍工具但经父主会话看板保留 `kanban_list`、`kanban_upsert`、`kanban_set_plan`（`discussion_submit_allowed`）。
- 出处：`src-tauri/src/features/core/domain/constants.rs:67`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_assembly.rs:1106`

### 讨论提交（submit_discussion）
- 定义：仅讨论会话可用的讨论提交工具，用于把讨论结论送回父主会话。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:2075`

### 看板议题（kanban issue）
- 定义：存于队长会话元数据 `Conversation.issues` 的议题条目，`number` 会话内自增不回收，状态取 `discussing`、`todo`、`in_progress`、`in_review`、`blocked`、`done`，对外 `assignee` 扁平为 `leader`、`member:<角色显示名>` 或 `none`；状态跳转不限方向，但任何状态变化必须在 `note` 写理由，`blocked` 自动把负责人清成 `none`。
- 出处：`src-tauri/src/features/kanban/domain.rs:10`、`src-tauri/src/features/kanban/domain.rs:50`、`src-tauri/src/features/kanban/service.rs:117`、`src-tauri/src/features/kanban/service.rs:157`

### 看板工具与门控（kanban_list / kanban_upsert / kanban_set_plan）
- 定义：`kanban_list`、`kanban_upsert`、`kanban_set_plan` 均队长专属且受 `team_session_allows_kanban` 限制（仅本地主会话且非联系人会话/委托/草稿/已归档），`kanban_set_plan` 只把绝对路径绑到议题、覆盖不清空、不校验文件存在。
- 出处：`src-tauri/src/features/kanban/tool.rs:5`、`src-tauri/src/features/kanban/set_plan_tool.rs:6`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_team.rs:825`

### 看板单在办规则
- 定义：写入校验 `kanban_validate_single_active_issue_per_member` 只在改派时限制同一队员只能有一条在办议题（且只校验本批被改派成员），`active_issue_for_member` 只负责在历史多条时按编号取最小一条，不承担约束。
- 出处：`src-tauri/src/features/kanban/service.rs:221`、`src-tauri/src/features/kanban/service.rs:779`

**易混点**：`team_send` 的工具描述仍写「严禁对外部智能体使用」，与实现和测试相反，以代码行为为准；`fresh` 不禁止外部智能体而是先清对端会话。`active_issue_for_member` 不是唯一在办校验，真正校验是 `kanban_validate_single_active_issue_per_member`；`side_chat` 不等于讨论会话（队员会话也用同一枚举值），讨论会话可保留三枚看板工具但拿不到其余队长工具。

## 五、存储与配置

### app_root（业务数据根）
- 定义：所有业务数据目录的根，`app_root_from_data_path(data_path)` 取 `data_path` 的父目录：父目录名恰为 `config` 时再上一级，否则就是父目录本身；标准安装在 Windows 上 `config_dir` 是 `%APPDATA%\easycall\p-ai\config`、业务 `app_root` 抬到 `%APPDATA%\easycall\p-ai`，便携模式下 `app_root` 是 `<exe_dir>/data`。
- 出处：`src-tauri/src/features/core/domain/runtime_state.rs:424`

### config_dir（配置目录）
- 定义：存放 `app_config.json`、`config_mark`、`providers/`、`remote_contacts/`、`agents/`、`external_agents/` 等配置的根目录，标准安装走 `ProjectDirs::from("ai","easycall","p-ai").config_dir()`，便携模式为 `<exe_dir>/data/config`。
- 出处：`src-tauri/src/features/core/domain/runtime_state.rs:223`、`src-tauri/src/features/core/domain/runtime_state.rs:214`

### config_mark（数据路径后缀）
- 定义：`AppState.data_path = config_dir/config_mark`，只是一个路径后缀字符串，用于配合 `app_root_from_data_path` 反推业务数据根，代码不创建也不读写该文件。
- 出处：`src-tauri/src/features/core/domain/runtime_state.rs:84`

### PORTABLE（便携模式标记）
- 定义：可执行文件同级存在无扩展名标记文件 `PORTABLE` 时启用便携模式 `config_dir = <exe_dir>/data/config`、`app_root = <exe_dir>/data`，只做存在性判断、不读内容。
- 出处：`src-tauri/src/features/core/domain/runtime_state.rs:206`、`src-tauri/src/features/core/domain/runtime_state.rs:214`

### app_config.json（全局配置主文件）
- 定义：全局用户设置的落盘文件，路径始终是 `config_dir/app_config.json`，只存用户设定；运行态与派生字段（`apiConfigs`、`mcpServers`、供应商的 `keyCursor`、`cachedModelOptions`）写盘前由 `config_snapshot_for_disk` 清空并经 `skip_serializing_if` 省略。
- 出处：`src-tauri/src/features/config/config_files.rs:300`、`src-tauri/src/features/config/storage_and_stt.rs:25`

### config/providers/（供应商目录）
- 定义：一个供应商一个文件 `config/providers/<供应商id>.json`，三类共用该目录、靠只读顶层字段 `kind`（`api`/`image`/`search`）区分；`models` 是对象、键为模型名、值里不重复模型名、模型没有独立 id。
- 出处：`src-tauri/src/features/config/config_files.rs:17`、`src-tauri/src/features/config/config_files.rs:63`、`src-tauri/src/features/config/config_files.rs:145`

### config/remote_contacts/（平台配置目录）
- 定义：一个平台一个文件 `config/remote_contacts/<平台id>.json`，文件名就是平台配置 id，写入的是 `RemoteImChannelConfig`（含 `behavior_settings`）而不是远程联系人；远程联系人存在 `state.sqlite.remote_im_contacts`。
- 出处：`src-tauri/src/features/config/config_files.rs:238`、`src-tauri/src/features/core/domain/types_config.rs:1259`、`src-tauri/src/features/state/state_db.rs:90`

### config/agents/ 与 config/external_agents/（人格与外部智能体目录）
- 定义：人格与外部智能体分目录存放，一人一文件 `<id>.json`、形状同为 `AgentProfile`；外部智能体文件必须带非空 `external` 字段；读时合并成一份名单，写时按 `external` 有无自动分流，同一个 id 同时出现在两个目录会被 `config check -agent` 报错，纯默认内置人格不写盘（由 `agents_to_persist` 过滤）。
- 出处：`src-tauri/src/features/config/app_data_layout.rs:433`、`src-tauri/src/features/config/app_data_layout.rs:463`、`src-tauri/src/features/config/app_data_layout.rs:594`

### state/state.sqlite（全局状态库）
- 定义：全局状态总库，现役表包括 `runtime_state`、`state_migration`、`window_layouts`、`timers`、`activation_tokens`、`global_short_id_sequences`、`remote_im_contacts`/`remote_im_group_members`/`remote_im_contact_groups`/`remote_im_contact_checkpoints`、`image_text_cache`/`pdf_text_cache`/`pdf_image_cache`、`git_repo_history` 等。
- 出处：`src-tauri/src/features/state/state_db.rs:44`、`src-tauri/src/features/state/state_db.rs:90`、`src-tauri/src/features/state/state_db.rs:153`

### global_short_id_sequences 表
- 定义：`state.sqlite` 的全局短 ID 序列域表，`activation_token` 域由 `SHORT_ID_DOMAIN_ACTIVATION_TOKEN` 标识，`token_id` 等短编号从此序列分配。
- 出处：`src-tauri/src/features/state/state_db.rs:139`、`src-tauri/src/features/state/activation_token.rs:13`

### activation_tokens 表（自动化激活令牌）
- 定义：`state/state.sqlite` 中存放自动化激活令牌的表，列含 `token_id`、`token_hash`（SHA-256 十六进制、唯一）、`conversation_id`、`created_at`；令牌绑定单个会话，库里没有明文，明文只在 `automation get` 那一次回执里出现。
- 出处：`src-tauri/src/features/state/state_db.rs:144`、`src-tauri/src/features/state/activation_token.rs:62`

### chat/chat_metadata.sqlite（聊天元数据库）
- 定义：聊天元数据、消息定位索引与用量统计库，核心表有 `conversation_metadata`、`conversation_blocks`、`message_locator`、`storage_operations`、`active_plan_records`、`active_dispatches`、`usage_trail`、`model_health_bucket`、`chat_storage_migrations`，会话正文不在这个库里。
- 出处：`src-tauri/src/features/chat/message_store/sqlite.rs:348`、`src-tauri/src/features/chat/message_store/sqlite.rs:379`、`src-tauri/src/features/chat/message_store/sqlite.rs:395`、`src-tauri/src/features/chat/message_store/sqlite.rs:402`、`src-tauri/src/features/chat/message_store/sqlite.rs:440`

### 会话分片目录（chat/conversations/<conversation_id>/）
- 定义：每个会话一个独立分片目录 `chat/conversations/<conversation_id>/`，现役文件为 `manifest.json`、`meta.json`、`messages.idx.json`、`blocks/000000.jsonl.zstd` 等 zstd 压缩块。
- 出处：`src-tauri/src/features/chat/message_store/paths.rs:27`

### message_locator（正文定位权威表）
- 定义：`chat_metadata.sqlite` 中按 `conversation_id + sequence` 定位消息正文的表，记录 `message_id`、`block_id`、`byte_offset`、`byte_len`、`compaction_kind`、`role`、`created_at`，现役会话正文定位以它为准，`messages.idx.json` 只是分片目录里的块内定位索引。
- 出处：`src-tauri/src/features/chat/message_store/sqlite.rs:379`

### delegate/delegate_store.db（委托库）
- 定义：委托记录 SQLite 库，主表 `delegate_record`，一行一次委托，列含 `delegate_id`、`kind`、`conversation_id`、`parent_delegate_id`、`source_agent_id`、`target_agent_id`、`title`、`prompt`、`notify_assistant_when_done`、`call_stack_json`、`created_at`、`updated_at`、`delivered_at`、`completed_at`、`why`/`goal`/`todo`/`status` 及 `snapshot_*` 快照列，`prompt` 旧行从 `goal` 回填。
- 出处：`src-tauri/src/features/delegate/store.rs:128`、`src-tauri/src/features/delegate/store.rs:422`

### 迁移版本（data_migration / state_migration）
- 定义：数据格式升级的两套版本推进——`state/state.sqlite` 的 `state_migration.version` 记录 state 陈旧 JSON 到 SQLite 的迁移版本，`config/data_migration.rs` 按版本函数迁移配置与会话旧格式；迁移必须幂等，旧格式只在迁移模块内读写，`normalize_app_config` 属读写路径上的配置归一化、不算数据迁移。
- 出处：`src-tauri/src/features/state/migration.rs:34`

### llm-workspace（默认工作区 / llm_workspace_path）
- 定义：默认工作区根，`AppState.llm_workspace_path` 标准安装等于 `config_dir/llm-workspace`（业务 `app_root/config/llm-workspace`），便携模式等于 `<exe_dir>/data/llm-workspace`；若 `shellWorkspaces` 存在 `level = "system"` 项则 skills/MCP 等改用该项 `path`，下载落点 `llm-workspace/downloads/` 相对业务 `app_root`。
- 出处：`src-tauri/src/features/config/pai_config_tool.rs:272`、`src-tauri/src/features/core/domain/types_config.rs:290`

### shellWorkspaces（多工作区配置）
- 定义：多工作区配置项结构 `ShellWorkspaceConfig` 字段为 `id`、`name`、`path`、`level`、`access`、`built_in`，归一化入口 `normalize_shell_workspaces`，`level = "system"` 决定 skills/MCP 根。
- 出处：`src-tauri/src/features/core/domain/types_config.rs:290`、`src-tauri/src/features/config/storage_and_stt.rs:628`

### indexes/chat-history-tantivy（聊天历史磁盘索引）
- 定义：聊天历史全文检索的磁盘持久 Tantivy 索引目录 `app_root/indexes/chat-history-tantivy`（配 `metadata.json` 存签名、切片与统计），切片归属口径版本常量为 `v2-owner-agent-scope`，口径变化必须提升版本以废弃旧索引。
- 出处：`src-tauri/src/features/memory/chat_history_search.rs:3`、`src-tauri/src/features/memory/chat_history_search.rs:10`

### config_snapshot_for_disk（落盘视图）
- 定义：写 `app_config.json` 前克隆 `AppConfig` 并清空运行态/派生字段（`mcp_servers`、`api_configs`、各 provider 的 `key_cursor` 与 `cached_model_options`），再由字段上的 `skip_serializing_if` 在序列化时省略，保证磁盘文件只含用户设定。
- 出处：`src-tauri/src/features/config/storage_and_stt.rs:25`

### normalize_app_config（配置归一化）
- 定义：读配置后、保存前执行的归一化：`api_configs` 与 `api_providers` 都为空时回退默认配置，旧 `apiConfigs` 合入 provider 结构，从 `api_providers` 展开 `api_configs`，端点 id 重映射，无效 id 清空，语言/字体/端口/更新方式与 `shellWorkspaces` 归一化。
- 出处：`src-tauri/src/features/config/storage_and_stt.rs:851`

### 端点 id（apiConfigId）
- 定义：配置层引用模型的字符串，对话/语音端点形如 `供应商id::模型名::思考等级`（每个思考等级派生一个端点），图像端点形如 `供应商id::模型名`；`default` 旧档读作 `medium`，`minimal` 不再支持，模型不按未支持等级报错。
- 出处：`src-tauri/src/features/config/storage_and_stt.rs:45`

### 配置页保存约定（脏状态 → 手动保存）
- 定义：配置编辑先做脏状态检测，用户点击保存才调 `save_config` 写盘并回写最新快照，离开页面时由 `useUnsavedChangesGuard` 的脏检查器弹窗处理，全仓不存在生效中的配置自动保存 watch。
- 出处：`src/features/config/composables/use-config-persistence.ts:151`

**易混点**：`config_dir` 是配置根而 `app_root` 是业务数据根，两者在标准安装下差一级；`config/remote_contacts/` 目录名保留但文件内容是平台配置，远程联系人在 `state.sqlite`；`app_config.json` 不含供应商、联系人、人格与外部智能体；`normalize_app_config` 是读写归一化不是数据迁移。

## 六、记忆

### memory_store.db（记忆库）
- 定义：位于 `app_root/memory/memory_store.db` 的记忆库 SQLite 文件，含 `memory_record`、`global_tag`/`memory_tag_rel`、`memory_fts`/`note_fts`（FTS5）、`embedding_provider`、`kb_runtime_state`、`profile_memory_link`、`note_index_record`/`note_tag_rel` 等表。
- 出处：`src-tauri/src/features/memory/store/db.rs:1`、`src-tauri/src/features/memory/store/db.rs:67`、`src-tauri/src/features/memory/store/db.rs:107`、`src-tauri/src/features/memory/store/db.rs:153`

### memory_record（记忆条目）
- 定义：`memory_store.db` 中一条记忆一行：`id`、`memory_no`（全局唯一短编号）、`memory_type`、`judgment`（论断本体）、`reasoning`（理由）、`owner_agent_id`、`strength`、`is_active`、`memory_scope`、`useful_count`、`useful_score`、`last_recalled_at`、`last_decay_at`、`created_at`、`updated_at`，标签经 `memory_tag_rel` 关联 `global_tag`。
- 出处：`src-tauri/src/features/memory/store/db.rs:67`

### memory_type（记忆类型）
- 定义：`memory_record.memory_type` 合法值只有 `knowledge`、`skill`、`emotion`、`event`，空串归一为 `knowledge`，`task` 在归一化时明确报错拒绝。
- 出处：`src-tauri/src/features/memory/store/db.rs:44`

### owner_agent_id 与 privateMemoryEnabled（隐私记忆可见性）
- 定义：`owner_agent_id` 为 NULL 的是公共记忆，非 NULL 的记忆仅当查询人格等于该 owner 且该人格 `privateMemoryEnabled = true` 时才能被列出与检索，否则对其他隐藏。
- 出处：`src-tauri/src/features/memory/store/ownership.rs:1`、`src-tauri/src/features/core/domain/types_chat.rs:31`

### memoryRecallMode（记忆召回模式）
- 定义：人格级 `memory_recall_mode`，取值 `auto`（默认）、`manual`、`off`，其他值归一为 `auto`；`auto` 才允许自动 RAG，`manual` 跳过自动 RAG 但保留主动回忆，`off` 连内置回忆也跳过。
- 出处：`src-tauri/src/features/core/domain/types_chat.rs:1`、`src-tauri/src/features/core/domain/types_chat.rs:17`

### is_active 列
- 定义：`memory_record.is_active` 列默认值为 1（记忆插入语句写死 1），当前代码仅把它作为列默认值，不据此推导参与或退出衰减的行为。
- 出处：`src-tauri/src/features/memory/store/db.rs:75`

### 简单记忆回灌（记忆写入链路任务名）
- 定义：聊天轮次把对话内容提取并写回记忆库的链路名（日志任务名「简单记忆回灌」），包含 `memory_save` / `upsert_memories` 的敏感词拦截与入库以及对应的回灌反馈调用。
- 出处：`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_memory.rs:292`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_memory.rs:566`

### 记忆看板（memory board）
- 定义：回忆工具返回给模型的记忆片段展示格式，一行一条 `[id:<短编号>] 判断句`，有 `reasoning` 时缩进一行写理由；注入系统提示词的版本额外带 `<memory_context>` 外壳而工具回执版不带 XML 壳，短编号来自 `MemoryEntry::display_id`（`memory_no` 无则回退 `id`）。
- 出处：`src-tauri/src/features/memory/matcher.rs:1381`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/builtin_memory.rs:731`

### 深度回忆（deeprecall 三件套）
- 定义：主对话工具 `deeprecall` 发起 `kind = "deeprecall"` 的同步委托，让回忆分身在发起者本人归属的全部历史会话里检索；只有此类委托会话挂载 `deeprecall_search`（Tantivy 关键词检索，只回会话序号/消息序号坐标、跳过工具调用等非正文）与 `deeprecall_context`（按坐标展开真实上下文，最多 100 条消息）；索引是按委托会话归属键存放的纯内存 Tantivy，委托结束或中断即释放、不落盘、不跨次复用，`deeprecall` 仅 `LocalConversation` 可用且三件权限类别均为 `SystemExempt`。
- 出处：`src-tauri/src/features/memory/deep_recall.rs:64`、`src-tauri/src/features/memory/deep_recall.rs:359`、`src-tauri/src/features/memory/deep_recall.rs:383`、`src-tauri/src/features/chat/model_runtime/tools_and_builtin/tool_impls.rs:2330`、`src-tauri/src/features/chat/model_runtime/provider_and_stream/tool_policy.rs:139`

### chat_history_search（聊天历史检索）
- 定义：基于磁盘持久 Tantivy 索引的聊天历史全文检索，索引位于 `app_root/indexes/chat-history-tantivy`；按 `owner_agent_id` 归属过滤（可只搜指定人格），签名版本为 `v2-owner-agent-scope`，口径变更需提升版本废弃旧索引。
- 出处：`src-tauri/src/features/memory/chat_history_search.rs:3`、`src-tauri/src/features/memory/chat_history_search.rs:10`

### conversation_search（会话搜索）
- 定义：不做全局索引的会话搜索，候选会话按最近活跃倒序、多线程并发解压解析匹配正文，命中片段累计到提前停止阈值 10 就不再派新会话，结果不落盘、不缓存、不跨次复用。
- 出处：`src-tauri/src/features/memory/conversation_search.rs:11`

### embedding_provider 与模型向量库
- 定义：`memory_store.db` 的 `embedding_provider` 表登记嵌入提供者（`provider_id`、`dimension`、`model_name`、`is_active`），每个嵌入模型在 `app_root/memory/` 下有一个独立向量库 `<归一化模型名>_embedding_store.db`，内含 `memory_vector(chunk_id, embedding_json, updated_at)`。
- 出处：`src-tauri/src/features/memory/store/provider_index.rs:35`、`src-tauri/src/features/memory/store/provider_index.rs:130`

### kb_runtime_state（知识库运行态）
- 定义：`memory_store.db` 的 k/v 表，键包括 `active_index_provider_id`、`embedding_api_config_id`、`rerank_api_config_id`、`rebuild_status`/`rebuild_trace_id`/`rebuild_done_batches`/`rebuild_total_batches`/`rebuild_error`，用于绑定当前索引用嵌入提供者、嵌入/重排 API 配置及重建进度。
- 出处：`src-tauri/src/features/memory/store/types.rs:4`、`src-tauri/src/features/memory/store/maintenance.rs:1`

### 自动 RAG 混合召回（RRF + rerank）
- 定义：记忆检索把 Tantivy BM25 召回与向量召回按 RRF（`k = 60`）融合，可再经 OpenAIRerank 重排并按绝对门槛过滤（自动 RAG 0.7、工具召回 0.5、浏览类 0.0）；未绑定嵌入模型或嵌入/重排失败时进入 30 分钟内存禁用（嵌入、重排分别计时，重启清空），该禁用只作用于自动 RAG，不影响记忆写入同步、工具召回与记忆面板搜索。
- 出处：`src-tauri/src/features/memory/matcher.rs:17`、`src-tauri/src/features/memory/matcher.rs:21`、`src-tauri/src/features/memory/matcher.rs:27`

### memory_fts / note_fts / note_index_record（记忆与笔记索引）
- 定义：`memory_store.db` 内 FTS5 虚表 `memory_fts(item_id UNINDEXED, judgment)` 与 `note_fts(item_id UNINDEXED, tags)`，笔记主索引 `note_index_record`（`source_id`、`note_short_id`、`file_id`、`source_file_path`、`heading_h1`~`heading_h6`、`total_lines`）配 `note_tag_rel`，重建与健康检查入口在 `maintenance.rs`。
- 出处：`src-tauri/src/features/memory/store/db.rs:107`、`src-tauri/src/features/memory/store/db.rs:153`、`src-tauri/src/features/memory/store/maintenance.rs:1`

**易混点**：`is_active` 只是列默认值 1，不代表「主动参与或退出衰减」的设计语义；`chat_history_search`（磁盘持久索引）、`conversation_search`（无索引并发扫描）与 `deeprecall`（委托内纯内存索引）是三条互不相同的检索路径；「简单记忆回灌」指聊天轮次提取写入，「归档反思」指归档管线提炼写入，两者不是同一链路。

## 七、前端界面

### 多页入口与 src/App.vue
- 定义：前端是 Vite 多页应用，构建入口为 `src/entries/{index,chat,file-reader,sidebar,settings}.html`（另有 `demo.html` 组件库），分别挂 `main-config.ts`、`main-chat.ts`、`main-file-reader.ts`、`features/sidebar/main-sidebar.ts`、`main-settings.ts`；`src/entries/index.html` → `src/main-config.ts` 直接挂 `src/apps/config/ConfigApp.vue`（转发 `src/ConfigWindowApp.vue`），对话窗走 `chat.html` → `main-chat.ts` → `src/apps/chat/ChatApp.vue`（转发 `src/ChatWindowApp.vue`），`src/App.vue` 只是 `ConfigApp` 的转发壳、不再按窗口 label 切换视图。
- 出处：`src/entries/index.html:10`、`src/main-config.ts:2`、`src/App.vue:1`、`src/apps/config/ConfigApp.vue:1`

### 窗口角色（main / chat / file-reader）
- 定义：Tauri 只声明 `main`（`index.html`，配置窗 900×900）和 `chat`（`chat.html`，对话窗 618×1000）两个窗口且都 `create = false` 由后端按需创建，后端另按需创建动态的 file-reader 窗口；前端通过 `getCurrentTransportWindowRole()` 得到 `"chat" | "config"`，分别挂壳组件 `ChatWindowApp.vue` 与 `ConfigWindowApp.vue`（顶层 components 为 `AppWindowHeader` / `AppWindowContent`）。
- 出处：`src/services/tauri-api.ts:1765`、`src/ChatWindowApp.vue:423`、`src/ConfigWindowApp.vue:312`、`src/apps/chat/ChatApp.vue:1`

### composable 驱动（无全局 store）
- 定义：前端状态管理不使用 Vuex/Pinia，各领域状态由 `src/features/<域>/composables/use-*.ts` 的组合式函数以 `ref` / `computed` 持有并经返回值暴露，组件只做视图绑定，每窗口实例各自创建、不是跨页面共享单例 store。
- 出处：`src/features/config/composables/use-config-persistence.ts:151`、`src/features/chat/composables/use-chat-foreground-runtime.ts:14`

### tauri-api 适配层（tauri-api.ts）
- 定义：`src/services/tauri-api.ts` 是唯一传输适配层，业务层只调用 `invokeTauri`、`onTransportNotification`、窗口控制等导出函数，它按 `isTauriRuntimeAvailable()` 分流桌面原生 Tauri 与 Web/VS Code 的 WebSocket JSON-RPC，并统一完成命令名归一、参数预处理与结果形态归一。
- 出处：`src/services/tauri-api.ts:2363`、`src/services/tauri-api.ts:2330`、`src/services/tauri-api.ts:2140`

### invokeTauri 双运行时分发
- 定义：`invokeTauri(command, args)` 先用 `TRANSPORT_COMMAND_CANONICAL_NAMES` 把旧别名或 Tauri 命令名归一为规范点分名，再按运行时选原生 `invoke` 或 Web bridge；Web 运行时若规范名或 wire 名命中 `WEB_BRIDGE_NATIVE_ONLY_COMMANDS` 则直接以 `WEB_NATIVE_CAPABILITY_UNAVAILABLE` 拒绝且不发请求，返回值经 `normalizeTransportResult` 按命令修形。
- 出处：`src/services/tauri-api.ts:2363`、`src/services/tauri-api.ts:1924`、`src/services/tauri-api.ts:2140`、`src/services/tauri-api.ts:2330`

### TransportChannel（流式通道抽象）
- 定义：暴露给业务层的流式通道形状，只要求 `onmessage` 回调（可选 `dispose`）；桌面运行时是 Tauri 原生 `Channel`，Web 运行时是虚拟通道、流式事件由桥接通知承接，原生 Channel 对象在请求参数准备阶段被剥离。
- 出处：`src/services/tauri-api.ts:81`

### Web 侧边栏桥（web sidebar bridge）
- 定义：由 `features/system/commands/ide_context.rs` 启动的 HTTP/WS 桥接服务，默认端口 8429（`web_access_port` 可配，合法 1024–65535，非法回退默认）；HTTP 提供 `/`、`/sidebar`、`/sidebar.html`、`/settings`、`/settings.html`、`/assets/...`，WebSocket 提供 `/chat`（点分方法名以 `jsonrpc_dispatch.rs` 的 `match` 臂为准）与 `/ide-context`；非 loopback peer 访问 `/chat` 先收 `bridge.ready` 需 `auth.login` 密码，回环地址免密，HTML 注入 `window.__PAI_SIDEBAR_BRIDGE__`（设置页同时注入 `__PAI_SETTINGS_BRIDGE__`）。
- 出处：`src-tauri/src/features/system/commands/ide_context.rs:92`

### data-host 与 main-sidebar.ts（Web / VS Code 侧边栏入口）
- 定义：侧边栏入口 `src/features/sidebar/main-sidebar.ts` 直接 `import "../../main-chat"` 复用主聊天入口与状态机；挂载前设置 `document.documentElement.dataset.host` 为 `vscode` 或 `web`，`sidebar-theme.css` 按 `data-host` 分流主题。
- 出处：`src/features/sidebar/main-sidebar.ts:4`

### Pai 前缀组件
- 定义：新组件统一使用 `Pai` 前缀的 PascalCase 文件名并放在对应域组件目录，现有如 `PaiDropdown`、`PaiInput`、`PaiTextarea`、`PaiSegmentedControl`、`PaiDirectoryPicker`、`PaiConversationDataTab`、`PaiImportExportTab`；存量组件不批量改名，只在该组件本身被改动时顺手迁移。
- 出处：`src/features/shared/components/PaiSegmentedControl.vue:18`、`src/features/config/views/config-tabs/PaiConversationDataTab.vue:1`

### reka-ui 与 DaisyUI 分层
- 定义：新组件交互行为取无头库 `reka-ui`，视觉类名使用 DaisyUI，组件按三层写：reka-ui 行为 + DaisyUI 视觉 + 组件内部覆盖层收敛宿主/主题差异，DaisyUI 已能覆盖的纯样式需求不引入第二套无头实现。
- 出处：`src/features/shared/components/PaiSegmentedControl.vue:18`

### OverlayScrollArea 与 FloatingScrollbar
- 定义：统一滚动容器 `OverlayScrollArea` 在内容滚动区上叠加 `FloatingScrollbar`（悬停显示、可拖拽，支持横向/纵向、`variant="code-dark"`、`persistent` 常驻、`overscroll: contain | auto` 控制边界后是否带动外层滚动）；滚动容器禁止裸写 `overflow-y-auto` 或直接挂 `FloatingScrollbar`（textarea 与聊天主区/代码区虚拟列表豁免）。
- 出处：`src/features/shared/components/OverlayScrollArea.vue:3`、`src/features/shell/components/FloatingScrollbar.vue:23`

### AppMarkdownRenderer（统一 Markdown 渲染器）
- 定义：统一 Markdown 渲染组件，props 为 `text`（原始文本字符串）、`isDark`、`streaming`、`variant`（`"chat" | "document"`）、`localImageBasePath`；流式渲染由内部 `IncrementalMarkdownBlockParser` 增量解析，调用方必须传原始字符串、禁止传预解析 blocks；渲染根类为 `pai-md-renderer`，共享语义样式作用在 `.pai-markdown-content`，文件阅读器使用自己的代码块渲染器、不复用聊天组件。
- 出处：`src/features/chat/markdown/AppMarkdownRenderer.vue:5`、`src/features/chat/markdown/incremental-markdown.ts:177`

### IncrementalMarkdownBlockParser（增量块解析器）
- 定义：追加式流式 Markdown 块解析器，每来一条增量只解析冻结切点之后的小段源文本，除末尾 `UNSTABLE_TAIL_BLOCKS` 个块外全部冻结并复用块对象引用（带 `#offset` key）；非追加（回退、重放、切消息）或 `finalized` 之后再追加则整篇重置重来，`stats` 记录解析轮数与解析字符量供复杂度守卫测试使用。
- 出处：`src/features/chat/markdown/incremental-markdown.ts:177`

### 概览项（overview item）
- 定义：未归档会话列表行的数据单元（前端类型 `ChatConversationOverviewItem`，后端对应 `UnarchivedConversationSummary` 及全量/单项更新载荷），会话级内存态字段（未读、runtimeState、lastError、todo、chapters、viewer 状态等）统一随概览项下发与推送、不另建推送通道；前端 `kind` 取 `local_unarchived`/`remote_im_contact`/`acp_session`，不是后端 `conversation_kind`。
- 出处：`src/types/app.ts:1384`、`src-tauri/src/features/system/commands/config_and_persona/conversation_snapshot_api.rs:37`

### 会话占用模型（viewer）
- 定义：会话列表项 `ConversationListItemState` 携带 `openViewerId`（当前占用该会话的窗口或访问端 ID）与 `currentViewerId`（发起列表请求的访问端 ID），用于避免多个普通会话窗口同时编辑同一会话；系统通知会话不参与占用冲突、不允许普通发言。
- 出处：`src/types/app.ts:1384`

### 主聊天前台运行时（useChatForegroundRuntime）
- 定义：主聊天的唯一前台运行时 composable，负责前台快照绑定事务（`clear_runtime` → `unbind` → `request_snapshot` → `apply_snapshot` → `bind` → `resume`）、尾消息水位线协调、运行时快照恢复与 delta 订阅绑定，APP 与 Web/侧边栏都从 `main-chat` 进入它。
- 出处：`src/features/chat/composables/use-chat-foreground-runtime.ts:14`

### 归档视图（useArchivesView）
- 定义：归档会话列表、取消归档、批量归档、导出、导入等数据逻辑 composable，被配置页签 `PaiConversationDataTab` 与聊天窗口数据编排 `use-chat-window-shell-data-orchestrator` 共用；归档是会话元数据上的 `archivedAt` 状态与对应列表视图、不是独立窗口，`src/features/archive/views/` 是空目录残留、不是现役归档界面。
- 出处：`src/features/chat/composables/use-archives-view.ts:90`、`src/features/config/views/config-tabs/PaiConversationDataTab.vue:1`

### 配置页签（CONFIG_TABS / ConfigTab）
- 定义：配置窗口的页签联合类型，取值固定为 `welcome`、`hotkey`、`api`、`mcp`、`skill`、`catalog`、`persona`、`subagent`、`chatSettings`、`notification`、`networkAccess`、`remoteIm`、`memory`、`logs`、`appearance`、`importExport`、`conversationData`、`storage`、`about`；视图按 `configTab` 值切换，归档/会话数据集中在 `conversationData` 页签（内部再分 current / delegate / archive / remoteIm 四组）。
- 出处：`src/features/config/types/config-tab.ts:1`

**易混点**：`src/App.vue` 只是 `ConfigApp` 的转发壳，不是按窗口 label 切换视图的总入口；窗口只有声明的 `main` / `chat` 与动态 file-reader，没有单独的 archives 窗口，归档界面由 `useArchivesView` 支撑；`ChatConversationOverviewItem.kind`（`local_unarchived`/`remote_im_contact`/`acp_session`）与后端 `conversation_kind`（`chat`/`side_chat`/…/`acp`）是两个枚举域，不要混用。

