// ==================== 群聊消息调度与主助理串行系统 ====================
//
// 这是当前项目最核心、也最容易被误改的业务边界之一。
//
// 这里必须先分清两个概念：
//
// 1. 队列（queue）
//    语义是：等当前这一轮 LLM 调度完整结束后，再把下一批消息送进去。
//    它不会改变当前轮次的收口时机，只会决定“下一轮什么时候开始”。
//
// 2. 引导（guided）
//    语义是：当前这一轮只要完成一次工具执行，就允许立刻截断当前调度，
//    把引导消息插进去，然后重新发起一轮新的调度。
//    它不是普通队列换个标签，而是会改变“当前轮次什么时候被截断”。
//
// 因此，这里实现的不是传统“用户发一句 -> 助理立刻回一句”的线性聊天，
// 而是一个面向未来跨进程协作的“单主助理消息流”：
//
// 1. 未持久化事件先进入调度层
//    用户、任务、委托、系统事件和远程 IM 私聊都由调度器在领取后写入历史。
//    远程 IM 群聊是明确例外：它在入站阶段直接写入正式历史，再交给巡检。
//
// 2. 正式历史是唯一生效层
//    未持久化事件只有在批量写入消息仓库后才算正式生效；远程 IM 消息在入站
//    直接追加成功时已经生效，其 created_at 始终保留接收时间。
//
// 3. 主助理永远只有一个前台轮次
//    当主助理正在流式，或者正在整理上下文时，普通队列消息不能插入当前轮次。
//    只有引导才允许在“工具执行完成”这个切点提前截断并重启调度。
//
// 4. 调度器负责两种不同切点
//    - 队列：本轮完美结束 -> 下一轮开始
//    - 引导：一次工具执行完成 -> 立刻截断 -> 插入消息 -> 重启调度
//
// 这套设计保证了：
// - 无论同一时刻涌入多少消息、来自多少个来源，都能稳定收敛；
// - 正式历史和运行态切点分离，不把“已持久化”误当成“已完成调度”；
// - 前后端都围绕同一套“何时落历史、何时截断、何时重启”的语义工作。

// ==================== 数据结构定义 ====================

/// 主会话状态机
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MainSessionState {
    /// 空闲，可以出队
    Idle,
    /// 主助理正在流式输出
    AssistantStreaming,
    /// 正在整理上下文
    OrganizingContext,
}

impl MainSessionState {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::AssistantStreaming => "assistant_streaming",
            Self::OrganizingContext => "organizing_context",
        }
    }
}

/// 消息来源类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChatEventSource {
    /// 用户发言
    User,
    /// 任务触发
    Task,
    /// 委托回报
    Delegate,
    /// 系统事件
    System,
    /// 远程 IM 渠道消息
    #[serde(rename = "remote_im")]
    RemoteIm,
    /// 队伍消息：队员与队长之间的派活与汇报，身份是发信的那个队友
    Team,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ChatQueueMode {
    Normal,
    Guided,
}

fn default_chat_queue_mode() -> ChatQueueMode {
    ChatQueueMode::Normal
}

/// 会话信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatSessionInfo {
    pub agent_id: String,
}

/// 待处理事件
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatPendingEvent {
    /// 事件唯一ID
    pub id: String,
    /// 目标会话ID
    pub conversation_id: String,
    /// 入队时间，仅用于排队观测，不代表正式生效时间
    pub created_at: String,
    /// 事件产生时刻（后端单一时基，`now_unix_ms()`）。
    ///
    /// 打断门栅只认它：不晚于会话截止时间的事件在门前就被拦下，
    /// 不从事件里取前端时间，避免前后端两套时钟微偏造成误杀或漏拦。
    #[serde(default)]
    pub created_at_ms: u64,
    /// 来源类型
    pub source: ChatEventSource,
    /// 队列模式
    #[serde(default = "default_chat_queue_mode")]
    pub queue_mode: ChatQueueMode,
    /// 要写入的消息集合
    pub messages: Vec<ChatMessage>,
    /// 是否在本批消息写入历史后激活主助理
    pub activate_assistant: bool,
    /// 若本批消息会激活主助理，则预先分配真实 assistant message id
    #[serde(default)]
    pub assistant_message_id: Option<String>,
    /// 会话信息
    pub session_info: ChatSessionInfo,
    /// 运行上下文（渐进接入）
    #[serde(default)]
    pub runtime_context: Option<RuntimeContext>,
    /// 远程消息来源（仅 source=RemoteIm 时使用）
    #[serde(default)]
    pub sender_info: Option<RemoteImMessageSource>,
}

#[derive(Clone)]
struct QueuedChatActivation {
    event_id: String,
    delta_channel: Option<tauri::ipc::Channel<AssistantDeltaEvent>>,
}

#[derive(Debug, Clone)]
struct ActivatedAssistantResult {
    result: SendChatResult,
    activation_id: String,
    request_id: String,
}

pub(crate) enum ChatEventIngress {
    Direct(ChatPendingEvent),
    Queued { event_id: String },
}

// ==================== 队列查询和管理 ====================

/// 队列事件摘要（用于前端显示）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatQueueEventSummary {
    pub id: String,
    pub source: ChatEventSource,
    pub queue_mode: ChatQueueMode,
    pub created_at: String,
    pub message_preview: String,
    pub message_text: String,
    pub conversation_id: String,
    /// 队伍消息的发信队友名，供队列条显示身份；其它来源为 None。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatQueueRecallResult {
    pub removed: bool,
    pub message_text: String,
    pub not_in_queue: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatQueueMarkGuidedResult {
    pub updated: bool,
    pub not_in_queue: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatQueueSnapshotPush {
    queue_events: Vec<ChatQueueEventSummary>,
    session_state: MainSessionState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationRuntimeSnapshot {
    pub conversation_id: String,
    pub runtime_state: MainSessionState,
    pub is_processing: bool,
    pub has_pending_queue: bool,
    pub pending_queue_count: usize,
    pub stream_cache: ConversationStreamRuntimeCacheSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationStreamRuntimeCacheSnapshot {
    pub activation_id: String,
    pub request_id: String,
    pub agent_id: String,
    pub assistant_text: String,
    pub tool_status_text: String,
    pub tool_status_state: String,
    pub stream_blocks: Vec<AssistantStreamBlock>,
    pub started_at: String,
    pub started_at_ms: u64,
    pub updated_at: String,
    pub has_visible_progress: bool,
    pub persisted_assistant_message_id: String,
    pub context_usage_ratio: f64,
    pub context_usage_percent: u32,
    pub effective_prompt_tokens: u64,
    pub context_window_tokens: u32,
    #[serde(default)]
    pub scheduling_state: String,
}

const CHAT_QUEUE_SNAPSHOT_EVENT: &str = "easy-call:chat-queue-snapshot";
const CHAT_HISTORY_FLUSHED_EVENT: &str = "easy-call:history-flushed";
const CHAT_ROUND_STARTED_EVENT: &str = "easy-call:round-started";
const CHAT_ROUND_COMPLETED_EVENT: &str = "easy-call:round-completed";
const CHAT_ROUND_FAILED_EVENT: &str = "easy-call:round-failed";
const CHAT_ASSISTANT_DELTA_EVENT: &str = "easy-call:assistant-delta";
const CHAT_STREAM_REBIND_REQUIRED_EVENT: &str = "easy-call:stream-rebind-required";
const CHAT_REWIND_COMPLETED_EVENT: &str = "easy-call:chat-rewind-completed";
const CHAT_CONVERSATION_MESSAGE_APPENDED_EVENT: &str = "easy-call:conversation-message-appended";
const CHAT_CONVERSATION_OVERVIEW_UPDATED_EVENT: &str = "easy-call:conversation-overview-updated";
const CHAT_CONCURRENCY_LIMIT: usize = 8;
const GOAL_CONTINUE_DISPLAY_TEXT: &str = "继续完成目标";

include!("scheduler/queue_management.rs");
include!("scheduler/active_dispatch_sync.rs");
include!("scheduler/stream_runtime.rs");
pub(crate) fn trigger_chat_queue_processing(state: &AppState) {
    let state_clone = state.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = process_chat_queue(&state_clone).await {
            runtime_log_error(format!("[聊天] process_chat_queue 失败: {}", err));
        }
    });
}

pub(crate) fn is_chat_event_queued(state: &AppState, event_id: &str) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .values()
        .any(|slot| slot.pending_queue.iter().any(|item| item.id == event_id)))
}

pub(crate) async fn process_chat_queue_for_event(state: &AppState, event_id: &str) {
    if let Err(err) = process_chat_queue(state).await {
        runtime_log_error(format!("[聊天] process_chat_queue 失败: {}", err));
    }
    if is_chat_event_queued(state, event_id).unwrap_or(false) {
        emit_chat_queue_snapshot(state);
    }
}

pub(crate) async fn process_chat_event_after_ingress(state: &AppState, ingress: ChatEventIngress) {
    match ingress {
        ChatEventIngress::Direct(event) => {
            let conversation_id = event.conversation_id.clone();
            if let Err(err) =
                process_claimed_conversation_batch(state, &conversation_id, vec![event]).await
            {
                runtime_log_error(format!("[聊天] 处理直接事件失败: {}", err));
            }
        }
        ChatEventIngress::Queued { event_id } => {
            process_chat_queue_for_event(state, &event_id).await;
        }
    }
}

pub(crate) fn trigger_chat_event_after_ingress(state: &AppState, ingress: ChatEventIngress) {
    let state_clone = state.clone();
    tauri::async_runtime::spawn(async move {
        // 内部 future 必须装箱：process_chat_event_after_ingress 的状态机很大，
        // 直接在 async 块里 .await 会让整个 future 在栈上构造，深调用栈或小栈线程上会爆栈。
        Box::pin(process_chat_event_after_ingress(&state_clone, ingress)).await;
    });
}

pub(crate) fn trigger_chat_event_after_ingress_with_delay(
    state: &AppState,
    ingress: ChatEventIngress,
    delay: std::time::Duration,
) {
    let state_clone = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(delay).await;
        // 同 trigger_chat_event_after_ingress：内部状态机必须装箱
        Box::pin(process_chat_event_after_ingress(&state_clone, ingress)).await;
    });
}

include!("scheduler/continuation_processing.rs");
include!("scheduler/dispatch_fsm.rs");
// ==================== 状态机管理函数 ====================

/// 获取当前状态
pub(crate) fn get_main_session_state(state: &AppState) -> Result<MainSessionState, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    if slots
        .values()
        .any(|slot| slot.state == MainSessionState::OrganizingContext)
    {
        return Ok(MainSessionState::OrganizingContext);
    }
    if slots
        .values()
        .any(|slot| slot.state == MainSessionState::AssistantStreaming)
    {
        return Ok(MainSessionState::AssistantStreaming);
    }
    Ok(MainSessionState::Idle)
}

pub(crate) fn get_conversation_runtime_state(
    state: &AppState,
    conversation_id: &str,
) -> Result<MainSessionState, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id)
        .map(|slot| slot.state.clone())
        .unwrap_or(MainSessionState::Idle))
}

pub(crate) fn read_conversation_runtime_snapshot(
    state: &AppState,
    conversation_id: &str,
) -> Result<ConversationRuntimeSnapshot, String> {
    let cid = conversation_id.trim();
    let claims = lock_conversation_processing_claims(state)?;
    let is_processing = claims.contains(cid);
    drop(claims);
    let slots = lock_conversation_runtime_slots(state)?;
    let (runtime_state, pending_queue_count, stream_cache) = slots
        .get(cid)
        .map(|slot| {
            (
                slot.state.clone(),
                slot.pending_queue.len(),
                slot.stream_cache.clone(),
            )
        })
        .unwrap_or_else(|| {
            (
                MainSessionState::Idle,
                0,
                ConversationStreamRuntimeCache::default(),
            )
        });
    let stream_cache = conversation_stream_runtime_cache_snapshot(stream_cache);
    Ok(ConversationRuntimeSnapshot {
        conversation_id: cid.to_string(),
        runtime_state,
        is_processing,
        has_pending_queue: pending_queue_count > 0,
        pending_queue_count,
        stream_cache,
    })
}

/// 设置会话状态并记录日志
fn set_conversation_runtime_state(
    state: &AppState,
    conversation_id: &str,
    new_state: MainSessionState,
) -> Result<MainSessionState, String> {
    let (old_state, old_state_cn, new_state_cn) = {
        let mut slots = lock_conversation_runtime_slots(state)?;
        let slot = conversation_slot_mut(&mut slots, conversation_id);
        let old_state = slot.state.clone();
        slot.state = new_state.clone();
        slot.last_activity_at = now_iso();

        let old_state_cn = match &old_state {
            MainSessionState::Idle => "空闲",
            MainSessionState::AssistantStreaming => "助理流式输出",
            MainSessionState::OrganizingContext => "整理上下文",
        };
        let new_state_cn = match &new_state {
            MainSessionState::Idle => "空闲",
            MainSessionState::AssistantStreaming => "助理流式输出",
            MainSessionState::OrganizingContext => "整理上下文",
        };
        (old_state, old_state_cn, new_state_cn)
    };

    runtime_log_info(format!(
        "[聊天] 会话状态转换 {} -> {}",
        old_state_cn, new_state_cn
    ));

    emit_chat_queue_snapshot(state);
    Ok(old_state)
}

pub(crate) fn set_conversation_runtime_state_and_emit(
    state: &AppState,
    conversation_id: &str,
    new_state: MainSessionState,
) -> Result<(), String> {
    let old_state = set_conversation_runtime_state(state, conversation_id, new_state.clone())?;
    emit_conversation_runtime_state_updated_payload(
        state,
        &ConversationRuntimeStateUpdatedPayload {
            conversation_id: conversation_id.trim().to_string(),
            runtime_state: new_state.clone(),
        },
    );
    if old_state == MainSessionState::OrganizingContext
        || new_state == MainSessionState::OrganizingContext
    {
        if let Err(err) = emit_unarchived_conversation_overview_item_updated_from_state(
            state,
            conversation_id,
        ) {
            runtime_log_warn(format!(
                "[聊天] 跳过 任务=整理上下文水位 原因={}",
                err
            ));
        }
    }
    Ok(())
}

include!("scheduler/remote_im_processing.rs");
/// 模式切换的唯一入口：一次把三个模式字段都设好，天然互斥。
/// 只改标志，不做任何其它处理（不停委托、不取消目标）。
pub(crate) fn switch_conversation_mode_to(
    state: &AppState,
    conversation_id: &str,
    mode: Option<ConversationMode>,
) -> Result<(), String> {
    let normalized_conversation_id = conversation_id.trim();
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, normalized_conversation_id);
    slot.plan_mode = mode == Some(ConversationMode::Plan);
    slot.escort_mode = mode == Some(ConversationMode::Escort);
    slot.goal_mode = mode == Some(ConversationMode::Goal);
    slot.last_activity_at = now_iso();
    Ok(())
}

pub(crate) fn get_conversation_plan_mode_enabled(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .map(|slot| slot.plan_mode)
        .unwrap_or(false))
}

pub(crate) fn get_conversation_wheelchair_mode_enabled(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .map(|slot| slot.escort_mode)
        .unwrap_or(false))
}

pub(crate) fn get_conversation_goal_mode_enabled(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .map(|slot| slot.goal_mode)
        .unwrap_or(false))
}

pub(crate) fn set_conversation_wheelchair_delegate_id(
    state: &AppState,
    conversation_id: &str,
    delegate_id: Option<String>,
) -> Result<(), String> {
    let normalized_conversation_id = conversation_id.trim();
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, normalized_conversation_id);
    slot.wheelchair_delegate_id = delegate_id.filter(|value| !value.trim().is_empty());
    slot.last_activity_at = now_iso();
    Ok(())
}

pub(crate) fn get_conversation_wheelchair_delegate_id(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<String>, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .and_then(|slot| slot.wheelchair_delegate_id.clone()))
}

pub(crate) fn set_conversation_wheelchair_suggestion(
    state: &AppState,
    conversation_id: &str,
    suggestion: Option<WheelchairSuggestion>,
) -> Result<(), String> {
    let normalized_conversation_id = conversation_id.trim();
    if normalized_conversation_id.is_empty() {
        return Ok(());
    }
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, normalized_conversation_id);
    slot.wheelchair_suggestion = suggestion;
    slot.last_activity_at = now_iso();
    Ok(())
}

pub(crate) fn get_conversation_wheelchair_suggestion(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<WheelchairSuggestion>, String> {
    let slots = lock_conversation_runtime_slots(state)?;
    Ok(slots
        .get(conversation_id.trim())
        .and_then(|slot| slot.wheelchair_suggestion.clone()))
}

fn release_conversation_processing_claim(
    state: &AppState,
    conversation_id: &str,
) -> Result<(), String> {
    let mut claims = lock_conversation_processing_claims(state)?;
    claims.remove(conversation_id.trim());
    drop(claims);
    // 收口：这一刻队列里还剩什么由运行态自己写，空的就不留记录。
    sync_active_dispatch(state, conversation_id);
    Ok(())
}

fn claim_queued_conversation_batches(
    state: &AppState,
) -> Result<Vec<(String, Vec<ChatPendingEvent>)>, String> {
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut claims = lock_conversation_processing_claims(state)?;
    if claims.len() >= CHAT_CONCURRENCY_LIMIT {
        return Ok(Vec::new());
    }
    let available_slots = CHAT_CONCURRENCY_LIMIT.saturating_sub(claims.len());
    let mut slots = lock_conversation_runtime_slots(state)?;
    let mut eligible = slots
        .iter()
        .filter_map(|(conversation_id, slot)| {
            let has_guided = slot
                .pending_queue
                .iter()
                .any(|event| event.queue_mode == ChatQueueMode::Guided);
            if slot.state != MainSessionState::Idle
                || slot.pending_queue.is_empty()
                || has_guided
                || claims.contains(conversation_id)
            {
                return None;
            }
            let created_at = slot
                .pending_queue
                .front()
                .map(|event| event.created_at.clone())
                .unwrap_or_default();
            Some((conversation_id.clone(), created_at))
        })
        .collect::<Vec<_>>();
    eligible.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));

    let mut claimed_batches = Vec::<(String, Vec<ChatPendingEvent>)>::new();
    let mut claimed_conversations = Vec::<String>::new();
    for (conversation_id, _) in eligible.into_iter().take(available_slots) {
        let slot = conversation_slot_mut(&mut slots, &conversation_id);
        // 出队发生在打断之后：这条消息是用户在停止之后仍然要发的，照常认领。
        let Some(event) = slot.pending_queue.pop_front() else {
            continue;
        };
        slot.last_activity_at = now_iso();
        claims.insert(conversation_id.clone());
        claimed_conversations.push(conversation_id.clone());
        claimed_batches.push((conversation_id, vec![event]));
    }
    drop(slots);
    drop(claims);
    drop(_dequeue_guard);
    // 认领即记：这一轮开始调度，队列里剩下什么由运行态自己写。
    for conversation_id in claimed_conversations {
        sync_active_dispatch(state, &conversation_id);
    }
    Ok(claimed_batches)
}

/// 续调度时给单个会话再认领一个普通事件。
///
/// 与批量认领同一套锁与并发上限，只是范围限到本会话：状态 7 判定「还有活」后用它取下一批，
/// 让「通过 → 回到状态 1」成为状态机内部的真实转移，不再靠外面重新 spawn 一个 worker。
fn claim_next_event_for_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<Vec<ChatPendingEvent>>, String> {
    let _dequeue_guard = state
        .dequeue_lock
        .lock()
        .map_err(|_| "Failed to lock dequeue lock".to_string())?;
    let mut claims = lock_conversation_processing_claims(state)?;
    if claims.contains(conversation_id) || claims.len() >= CHAT_CONCURRENCY_LIMIT {
        return Ok(None);
    }
    let mut slots = lock_conversation_runtime_slots(state)?;
    let slot = conversation_slot_mut(&mut slots, conversation_id);
    // 与批量认领同一套可调度判据：有引导时普通事件让位，会话在忙时不取，队列空不取。
    let has_guided = slot
        .pending_queue
        .iter()
        .any(|event| event.queue_mode == ChatQueueMode::Guided);
    if slot.state != MainSessionState::Idle || slot.pending_queue.is_empty() || has_guided {
        return Ok(None);
    }
    let Some(event) = slot.pending_queue.pop_front() else {
        return Ok(None);
    };
    slot.last_activity_at = now_iso();
    claims.insert(conversation_id.to_string());
    drop(slots);
    drop(claims);
    drop(_dequeue_guard);
    sync_active_dispatch(state, conversation_id);
    Ok(Some(vec![event]))
}

// ==================== 出队调度器 ====================

/// 主出队处理函数
///
/// 语义上，它是在做“下一轮候选输入结算”：
/// 1. 把当前门口的所有消息先收进来；
/// 2. 按会话分别批处理；
/// 3. 每个会话先批量写正式历史；
/// 4. 再决定该会话是否需要开启新的主助理轮次。
pub(crate) async fn process_chat_queue(state: &AppState) -> Result<(), String> {
    let claimed_batches = claim_queued_conversation_batches(state)?;
    if claimed_batches.is_empty() {
        return Ok(());
    }
    emit_chat_queue_snapshot(state);
    for (conversation_id, events) in claimed_batches {
        let state_clone = state.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) =
                process_claimed_conversation_batch(&state_clone, &conversation_id, events).await
            {
                runtime_log_error(format!("[聊天] 处理会话失败 {}: {}", conversation_id, err));
            }
        });
    }
    Ok(())
}

/// 处理单个会话的批次
///
/// 这里严格遵守“先历史，后激活”的顺序：
/// 1. 不论是否需要激活主助理，先把整批消息写入正式历史；
/// 2. 写入时统一刷新 created_at，确保消息生效时间以入历史为准；
/// 3. 然后再判断 should_activate：
///    - false：只更新历史，不开启流式；
///    - true：先通知前端历史已落地，再开启新的主助理轮次。
async fn process_conversation_batch(
    state: &AppState,
    conversation_id: &str,
    events: Vec<ChatPendingEvent>,
) -> Result<bool, String> {
    let mut round = DispatchRound::new(state, conversation_id, events);
    run_dispatch_fsm(&mut round, Some(DispatchState::CheckContinuation)).await?;
    round.batch_outcome
}

/// 状态 1：修饰激活词。
///
/// 消息进入正式历史之前的加工：本轮登记、停止判据、统一 created_at、记忆召回。
fn dispatch_hook_chat_refine_words<'a>(round: &'a mut DispatchRound) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        // 新一批开始：上一批核心执行器到此作废。
        // 它的工具循环运行时已由工具循环自己取走，留着会让状态 3 的建轮次钩子把它当成
        // 「本轮已由核心执行器接管」而让位，下一批就没人建轮次了。
        let _ = round.take_core();
        let state_owned = round.state.clone();
        let state = &state_owned;
        let conversation_id = round.conversation_id.clone();
        let conversation_id = conversation_id.as_str();
        let events = std::mem::take(&mut round.events);
    let event_ids = events
        .iter()
        .map(|event| event.id.clone())
        .collect::<Vec<_>>();
    // 这一轮自己的停止通道：worker 一起来就建好，写历史阶段就能读到「本轮是否已被点名」。
    // 它挂在本轮登记上，随收尾摘除一起消失，不跨轮次、不需要任何复位。
    let round_agent_id = events
        .iter()
        .find_map(|event| {
            let agent_id = event.session_info.agent_id.trim();
            (!agent_id.is_empty()).then(|| agent_id.to_string())
        })
        .unwrap_or_else(|| DEFAULT_AGENT_ID.to_string());
    let round_request_id = events
        .iter()
        .find_map(|event| {
            event
                .runtime_context
                .as_ref()
                .and_then(|context| context.request_id.as_deref())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        // 事件没带号（定时器、远程 IM、会话激活）就在这里定一个：登记发生在激活之前，
        // 号晚一步生成，表里记的号和 worker 手里的号就会是两个，同一轮被登记两次、互相接管。
        .unwrap_or_else(|| format!("chat-{}", Uuid::new_v4()));
    let round_chat_key = inflight_chat_key(&round_agent_id, Some(conversation_id));
    if let Err(err) = register_inflight_chat_abort_handle(
        state,
        &round_chat_key,
        &round_request_id,
        "",
    ) {
        runtime_log_warn(format!(
            "[聊天调度] 登记本轮失败 会话={} 原因={}",
            conversation_id, err
        ));
    }
    // 这一轮的停止判据：本轮的号（当前号 + 压缩重启换掉的旧号）在不在待停列表里。
    let round_stop_ids = inflight_round_request_ids(state, &round_chat_key);
    let latest_user_text = latest_user_text_from_events(&events);
    let history_flush_time = now_iso();
    let oldest_queue_created_at = events
        .iter()
        .map(|event| event.created_at.trim())
        .find(|value| !value.is_empty())
        .unwrap_or("");
        round.event_ids = event_ids;
        round.round_agent_id = round_agent_id;
        round.round_request_id = round_request_id;
        round.round_chat_key = round_chat_key;
        round.round_stop_ids = round_stop_ids;
        round.latest_user_text = latest_user_text;
        round.history_flush_time = history_flush_time;
        round.oldest_queue_created_at = oldest_queue_created_at.to_string();
        round.events = events;
        Ok(HookOutcome::Next(DispatchState::CommitHistory))
    })
}

/// 状态 2：写入。
///
/// 原 `process_conversation_batch` 的第二段：媒体外置、整批提交历史、算激活标记。
/// 激活判定留在这段，因为它决定「写入之后还有没有下一站」。
fn dispatch_hook_chat_commit_history<'a>(round: &'a mut DispatchRound) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let state_owned = round.state.clone();
        let state = &state_owned;
        let conversation_id = round.conversation_id.clone();
        let conversation_id = conversation_id.as_str();
        let events = round.events.clone();
        let event_ids = round.event_ids.clone();
        let round_request_id = round.round_request_id.clone();
        let round_stop_ids = round.round_stop_ids.clone();
        let history_flush_time = round.history_flush_time.clone();
    fn defer_image_parts_for_history_flushed(
        message: &ChatMessage,
        data_path: &PathBuf,
        conversation_id: &str,
    ) -> (ChatMessage, usize, usize) {
        let mut deferred_message = message.clone();
        let mut deferred_image_count = 0usize;
        let mut deferred_base64_chars = 0usize;
        let mut next_parts = Vec::<MessagePart>::with_capacity(deferred_message.parts.len());

        for part in deferred_message.parts.drain(..) {
            // 未物化的远程媒体引用原样带给前端：它只有地址、没有字节，
            // 按本地附件解释会把它写成一个不存在的 legacy-unavailable 文件，草稿就没了。
            let is_unmaterialized_remote = matches!(
                &part,
                MessagePart::Image { bytes_base64, .. } if is_remote_media_ref(bytes_base64)
            );
            if is_unmaterialized_remote {
                next_parts.push(part);
                continue;
            }
            match part {
                MessagePart::Image {
                    mime,
                    bytes_base64,
                    name,
                    ..
                } => {
                    let (attachment, warning) = legacy_binary_message_part_to_attachment(
                        data_path,
                        conversation_id,
                        &mime,
                        &bytes_base64,
                        name.as_deref(),
                    );
                    if let Some(warning) = warning {
                        runtime_log_warn(format!("[存储] 历史 flush 降级继续：{warning}"));
                    }
                    deferred_image_count += 1;
                    deferred_base64_chars += bytes_base64.len();
                    next_parts.push(attachment);
                }
                other => next_parts.push(other),
            }
        }

        if deferred_image_count > 0 {
            let mut provider_meta = deferred_message
                .provider_meta
                .take()
                .unwrap_or_else(|| serde_json::json!({}));
            if !provider_meta.is_object() {
                provider_meta = serde_json::json!({});
            }
            if let Some(obj) = provider_meta.as_object_mut() {
                obj.insert(
                    "historyFlushedImageDeferred".to_string(),
                    serde_json::json!(true),
                );
                obj.insert(
                    "historyFlushedDeferredImageCount".to_string(),
                    serde_json::json!(deferred_image_count),
                );
            }
            deferred_message.provider_meta = Some(provider_meta);
        }

        deferred_message.parts = next_parts;
        (
            deferred_message,
            deferred_image_count,
            deferred_base64_chars,
        )
    }

    // 1. 先写入所有消息到会话记录。
    //
    // 这里统一覆盖 created_at 为 history_flush_time，
    // 目的是把“正式进入历史的时间”作为消息的业务生效时间。
    // 入队时间只用于队列观察，不用于正式会话排序和轮次判断。
    let conversation_meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(conversation_meta)
            if conversation_meta.status.trim() != "archived"
                && conversation_meta
                    .archived_at
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none() => conversation_meta,
        _ => {
            complete_pending_chat_events_with_error(
                state,
                &event_ids,
                &format!("目标会话不存在，conversationId={conversation_id}"),
            )?;
            return Err(format!("目标会话不存在，conversationId={conversation_id}"));
        }
    };
    let scheduler_agents = state_read_agents_cached(state)?;
    let last_block = conversation_service_v2().get_conversation_last_block(state, conversation_id)?;
    let actual_message_count = last_block.messages.len();
    let actual_body_message_count = last_block
        .messages
        .iter()
        .filter(|message| {
            matches!(
                message.role.trim().to_ascii_lowercase().as_str(),
                "user" | "assistant"
            )
        })
        .count();
    let is_empty_conversation = actual_message_count == 0;
    let should_seed_summary_context = is_empty_conversation
        && !conversation_meta.has_context_compaction_message
        && conversation_meta.conversation_kind.trim() != CONVERSATION_KIND_DELEGATE
        && conversation_meta.conversation_kind.trim() != CONVERSATION_KIND_REMOTE_IM_CONTACT;
    if !is_empty_conversation
        && !conversation_meta.has_context_compaction_message
        && conversation_meta.conversation_kind.trim() != CONVERSATION_KIND_DELEGATE
        && conversation_meta.conversation_kind.trim() != CONVERSATION_KIND_REMOTE_IM_CONTACT
    {
        runtime_log_debug(format!(
            "[聊天] 跳过补种初始摘要 任务=scheduler_history_flush 原因=non_empty_conversation_missing_compaction_marker 消息数={} 正文消息数={} 最后消息时间={}",
            actual_message_count,
            actual_body_message_count,
            last_block
                .messages
                .last()
                .map(|message| message.created_at.as_str())
                .unwrap_or("")
        ));
    }
    let mut prepared_batches = Vec::<Vec<(ChatMessage, Vec<String>)>>::with_capacity(events.len());
    for event in &events {
        let mut prepared_messages =
            Vec::<(ChatMessage, Vec<String>)>::with_capacity(event.messages.len());
        for message in &event.messages {
            let mut persisted = message.clone();
            externalize_message_parts_to_media_refs(&mut persisted.parts, &state.data_path, conversation_id)?;
            persisted.created_at = history_flush_time.clone();
            let recall_payload = if persisted.role.trim() == "user"
                && !matches!(event.source, ChatEventSource::RemoteIm)
                && !round_stop_requested(state, &round_stop_ids)
            {
                // 召回是同步检索（读记忆库 + 打分，全程无 await 点），塞进 blocking 线程：
                // worker 只等一个可放弃的句柄，信号先到就不再等它。那次检索自己跑完、结果丢弃，
                // 同时把 std::sync::Mutex 的持锁从 async 线程上摘走。
                let recall_state = state.clone();
                let recall_data_path = state.data_path.clone();
                let recall_agents = scheduler_agents.clone();
                let recall_agent_id = event.session_info.agent_id.clone();
                let recall_message = persisted.clone();
                let recall_task = tokio::task::spawn_blocking(move || {
                    with_memory_lock(&recall_state, "scheduler_user_message_recall", || {
                        collect_recall_payload_for_user_message(
                            &recall_data_path,
                            &recall_agents,
                            &recall_agent_id,
                            &recall_message,
                        )
                    })
                });
                match race_with_chat_stop(state, &round_stop_ids, recall_task).await {
                    Some(joined) => joined.map_err(|err| format!("记忆召回任务失败：{err}"))??,
                    None => UserMessageRecallPayload::default(),
                }
            } else {
                UserMessageRecallPayload::default()
            };
            if !recall_payload.stored_ids.is_empty() {
                write_retrieved_memory_ids_into_provider_meta(
                    &mut persisted.provider_meta,
                    &recall_payload.stored_ids,
                );
            }
            prepared_messages.push((persisted, recall_payload.raw_ids));
        }
        prepared_batches.push(prepared_messages);
    }
    let persisted_recent_messages_before_flush = conversation_service_v2()
        .get_conversation_recent_messages(state, conversation_id, 7)
        .unwrap_or_default();
    let commit_result = conversation_service_v2().commit_scheduler_history_flush(
        state,
        conversation_id,
        &events,
        prepared_batches,
        &history_flush_time,
        should_seed_summary_context,
        actual_message_count > 0,
    )?;
    let persisted_batch_messages = commit_result.persisted_batch_messages;
    let event_activate_flags = commit_result.event_activate_flags;

    // 2. 判断是否需要激活主助理。
    // 这一步故意放在“写历史之后”，避免出现前端先开流式、
    // 但本批消息还没正式落入历史的时序错乱。
    let all_activated_remote_im_sources =
        collect_activated_remote_im_sources(&events, &event_activate_flags);
    let mut secretary_remote_im_sources = all_activated_remote_im_sources
        .iter()
        .filter(|source| source.remote_contact_type.trim().eq_ignore_ascii_case("group"))
        .cloned()
        .collect::<Vec<_>>();
    // 私聊直接进入绑定会话的主助理串行轮次；群聊才由秘书独立判断，并创建或续用远程应答委托。
    let activated_remote_im_sources = all_activated_remote_im_sources
        .into_iter()
        .filter(|source| !source.remote_contact_type.trim().eq_ignore_ascii_case("group"))
        .collect::<Vec<_>>();
    let mut should_activate = events
        .iter()
        .zip(event_activate_flags.iter().copied())
        .any(|(event, should_activate)| {
            should_activate && (!matches!(event.source, ChatEventSource::RemoteIm)
                || !remote_im_event_requires_reply_delegate(event))
        });
    // 写历史是 worker 第一步；写完再看要不要激活。
    // 读到结束信号就不激活：不建轮次、不装配上下文、不发请求，直接落到下面的非激活收尾
    // （释放占位、看队列）。用户发的消息照常留在历史里，丢的只是这一轮的回复。
    //
    // 截止时间不在这一层判：它管的是 worker 还没起来的活，已挪到出队处（claim_queued_conversation_batches）。
    if should_activate && round_stop_requested(state, &round_stop_ids) {
        should_activate = false;
        runtime_log_info(format!(
            "[聊天调度] 本轮已被要求停止，这一批不激活 会话={}",
            conversation_id
        ));
    }
    let has_remote_group_messages = events.iter().any(remote_im_event_requires_reply_delegate);
    if has_remote_group_messages {
        process_persisted_remote_im_events_individually(
            state,
            conversation_id,
            &events,
            &event_activate_flags,
            &persisted_recent_messages_before_flush,
            &persisted_batch_messages,
            &scheduler_agents,
        )
        .await;
        // 远程应答委托不参与主轮次收尾。
        if !secretary_remote_im_sources.is_empty() {
            secretary_remote_im_sources.clear();
        }
    }
    let mut remote_im_skip_decision = None::<String>;
    let mut activating_session_info = events.first().map(|event| event.session_info.clone());
    if should_activate && !secretary_remote_im_sources.is_empty() {
        if let Some(contact) = remote_im_resolve_secretary_contact(state, &activated_remote_im_sources)? {
            match remote_im_resolve_contact_assistant_context(state, &contact) {
                Ok(resolved_assistant) => {
                    set_conversation_remote_im_assistant_context(
                        state,
                        conversation_id,
                        Some(resolved_assistant),
                    )?;
                }
                Err(err) => {
                    should_activate = false;
                    remote_im_skip_decision = Some("no_reply".to_string());
                    set_conversation_remote_im_assistant_context(state, conversation_id, None)?;
                    runtime_log_warn(format!(
                        "[聊天] 跳过：当前助理上下文非法 原因={}",
                        err
                    ));
                    remote_im_append_contact_log(
                        &contact,
                        "warn",
                        format!(
                            "[联系人入场] 跳过: contact={}, reason={}",
                            remote_im_contact_log_label(&contact),
                            err
                        ),
                    );
                    let follow_up_sources = remote_im_finalize_round_completion(
                        state,
                        &activated_remote_im_sources,
                        Some("no_reply"),
                        None,
                        None,
                        &history_flush_time,
                    )?;
                    if !follow_up_sources.is_empty() {
                        runtime_log_warn(format!(
                            "[聊天] 跳过：激活被跳过但仍有待办续跑，当前先不续 待办数={}",
                            follow_up_sources.len()
                        ));
                    }
                }
            }
            if should_activate {
                let current_assistant =
                    remote_im_secretary_current_assistant_context(state, conversation_id)?;
                activating_session_info = Some(ChatSessionInfo {
                    agent_id: current_assistant.agent_id.clone(),
                });
                let previous_history_messages = persisted_recent_messages_before_flush.as_slice();
                let secretary_recent_history = remote_im_collect_secretary_recent_messages(
                    previous_history_messages,
                    7,
                    &contact,
                    &scheduler_agents,
                    &current_assistant,
                );
                let secretary_new_batch_messages = remote_im_collect_secretary_recent_messages(
                    &persisted_batch_messages,
                    persisted_batch_messages.len(),
                    &contact,
                    &scheduler_agents,
                    &current_assistant,
                );
                let work_ledger = build_remote_im_assistant_work_ledger(
                    state,
                    &contact.id,
                    &conversation_id,
                )
                .unwrap_or_else(|err| {
                    runtime_log_warn(format!(
                        "[聊天] 降级：工作账本读取失败 原因={}",
                        err
                    ));
                    "（无）".to_string()
                });
                let active_remote_reply_delegate_ids =
                    remote_im_reply_delegate_active_ids_for_contact(state, &contact.id)?;
                // 环节 3：应答判断。本批消息交给快速模型；开始与结束各一条，结论不在这里展开。
                runtime_log_info(format!(
                    "[聊天] 开始 联系人={} 方式=快速模型",
                    remote_im_contact_log_label(&contact)
                ));
                let decision = match run_remote_im_secretary_decision(
                    state,
                    &contact,
                    &current_assistant,
                    &secretary_recent_history,
                    &secretary_new_batch_messages,
                    &work_ledger,
                    &active_remote_reply_delegate_ids,
                )
                .await
                {
                    Ok(result) => result,
                    Err(err) => {
                        runtime_log_warn(format!(
                            "[聊天] 降级：快速模型失败，按不回处理 原因={}",
                            err
                        ));
                        remote_im_append_contact_log(
                            &contact,
                            "warn",
                            format!(
                                "[应答判断] 失败: contact={}, 原因=快速模型调用失败, error={}",
                                remote_im_contact_log_label(&contact),
                                err
                            ),
                        );
                        RemoteImSecretaryDecision {
                            should_reply: false,
                            target_delegate_id: None,
                            reason: format!("秘书判断失败，已降级为不回复：{err}"),
                            model_name: String::new(),
                            emit_log: true,
                        }
                    }
                };
                if decision.emit_log {
                    runtime_log_info(format!(
                        "[聊天] 结束 联系人={} 应回={} 模型={} 原因={}",
                        remote_im_contact_log_label(&contact),
                        remote_im_yes_no(decision.should_reply),
                        if decision.model_name.trim().is_empty() {
                            "未调用"
                        } else {
                            decision.model_name.as_str()
                        },
                        decision.reason
                    ));
                    remote_im_append_contact_log(
                        &contact,
                        "info",
                        format!(
                            "[应答判断] 结束: contact={}, 应回={}, 模型={}, 原因={}",
                            remote_im_contact_log_label(&contact),
                            remote_im_yes_no(decision.should_reply),
                            if decision.model_name.trim().is_empty() {
                                "未调用"
                            } else {
                                decision.model_name.as_str()
                            },
                            decision.reason
                        ),
                    );
                }
                if !decision.should_reply {
                    should_activate = false;
                    remote_im_skip_decision = Some("no_reply".to_string());
                    let follow_up_sources = remote_im_finalize_round_completion(
                        state,
                        &activated_remote_im_sources,
                        Some("no_reply"),
                        None,
                        None,
                        &history_flush_time,
                    )?;
                    if !follow_up_sources.is_empty() {
                        runtime_log_warn(format!(
                            "[聊天] 跳过：判定不回复后仍有待办续跑，当前先不续 待办数={}",
                            follow_up_sources.len()
                        ));
                    }
                } else if let (Some(target_delegate_id), Some(guidance_message)) = (
                    decision.target_delegate_id.as_deref(),
                    persisted_batch_messages
                        .iter()
                        .rev()
                        .find(|message| message.role.trim().eq_ignore_ascii_case("user"))
                        .cloned(),
                ) {
                    match remote_im_reply_delegate_enqueue_guidance(
                        state,
                        target_delegate_id,
                        guidance_message,
                        None,
                    ) {
                        Ok(()) => {
                            should_activate = false;
                            remote_im_skip_decision =
                                Some("remote_reply_delegate_guidance".to_string());
                            runtime_log_info(format!(
                                "[聊天] 引导已投递 联系人={}",
                                remote_im_contact_log_label(&contact)
                            ));
                        }
                        Err(err) => runtime_log_warn(format!(
                            "[聊天] 引导投递降级：保留当前批次改走新委托 原因={}",
                            err
                        )),
                    }
                } else if let (Some(source), Some(trigger_message_id)) = (
                    activated_remote_im_sources.first().cloned(),
                    persisted_batch_messages
                        .iter()
                        .rev()
                        .find(|message| message.role.trim().eq_ignore_ascii_case("user"))
                        .map(|message| message.id.clone()),
                ) {
                    let should_apply_dynamic_wake =
                        effective_remote_im_contact_response_strategy(&contact) == "smart_judge";
                    let patience_seconds = remote_im_channel_behavior_settings_for_contact(state, &contact)
                        .patience_seconds;
                    if should_apply_dynamic_wake {
                        if let Err(err) = remote_im_mark_contact_present_and_schedule_after_entry_compaction(
                            state,
                            &contact.id,
                            conversation_id,
                            &trigger_message_id,
                            patience_seconds,
                            "应答判断决定发起答复",
                        ) {
                            runtime_log_warn(format!(
                                "[聊天] 降级：应答判断后刷新在场状态、压缩或计时失败 原因={}",
                                err
                            ));
                        }
                    } else {
                        remote_im_mark_contact_present_and_schedule(
                            state,
                            &contact.id,
                            patience_seconds,
                            "应答判断决定发起答复",
                        )?;
                    }
                    // 未来的自己请停手：这里会把触发消息塞进远程应答委托，
                    // 属于后端生成链路。绝对不能读取 frontend_display_only，
                    // 否则工具历史会被展示投影污染后继续进模型/持久化流程。
                    let trigger_message = conversation_service_v2().get_raw_message_by_id(
                        state,
                        conversation_id,
                        &trigger_message_id,
                    )?;
                    match spawn_remote_im_reply_delegate(
                        state,
                        &contact.id,
                        conversation_id,
                        &trigger_message,
                        &ChatSessionInfo {
                            agent_id: current_assistant.agent_id.clone(),
                        },
                        source,
                        remote_im_channel_behavior_settings_for_contact(state, &contact)
                            .patience_seconds,
                        effective_remote_im_contact_response_strategy(&contact) == "smart_judge",
                        false,
                        None,
                    ) {
                        Ok(_delegate_id) => {
                            should_activate = false;
                            remote_im_skip_decision = Some("remote_reply_delegate".to_string());
                            remote_im_append_contact_log(
                                &contact,
                                "info",
                                "[应答委托] 已转交应答".to_string(),
                            );
                        }
                        Err(err) => {
                            should_activate = false;
                            remote_im_skip_decision = Some("remote_reply_delegate_start_failed".to_string());
                            runtime_log_error(format!(
                                "[聊天] 失败：创建失败 原因={}",
                                err
                            ));
                        }
                    }
                }
            }
        } else {
            set_conversation_remote_im_assistant_context(state, conversation_id, None)?;
        }
    }
    let guided_event_ids = events
        .iter()
        .filter(|event| event.queue_mode == ChatQueueMode::Guided)
        .map(|event| event.id.clone())
        .collect::<Vec<_>>();
    let mut activating_runtime_context = events
        .iter()
        .zip(event_activate_flags.iter().copied())
        .rev()
        .find_map(|(event, should_activate)| {
            if should_activate {
                event.runtime_context.clone()
            } else {
                None
            }
        });
    // 本轮的号在批次入口已经定死，这里把它钉进激活上下文：下游 activate_main_assistant
    // 与 send_chat_message_inner 见到非空号会原样沿用，不会再另起一个号。
    if activating_runtime_context.is_none() && event_activate_flags.iter().any(|flag| *flag) {
        activating_runtime_context = Some(RuntimeContext::default());
    }
    if let Some(context) = activating_runtime_context.as_mut() {
        context.request_id = Some(round_request_id.clone());
    }
    let activating_assistant_message_id = events
        .iter()
        .zip(event_activate_flags.iter().copied())
        .rev()
        .find_map(|(event, should_activate)| {
            if should_activate {
                event.assistant_message_id.clone()
            } else {
                None
            }
        });

    let batch_message_count = events.iter().map(|e| e.messages.len()).sum::<usize>();
    let mut activations = take_queued_chat_activations(state, &event_ids)?;
    if activations.is_empty() {
        activations = collect_active_chat_view_activations(state, conversation_id)?;
    }
    let mut history_flushed_messages =
        Vec::<ChatMessage>::with_capacity(persisted_batch_messages.len());
    for message in &persisted_batch_messages {
        let (deferred_message, _, _) =
            defer_image_parts_for_history_flushed(message, &state.data_path, conversation_id);
        history_flushed_messages.push(project_message_for_frontend_display_only(deferred_message));
    }
    let history_flushed_payload = serde_json::json!({
        "conversationId": conversation_id,
        "messageCount": batch_message_count,
        "messages": history_flushed_messages,
        "activateAssistant": should_activate,
    });
    emit_history_flushed_event(state, &history_flushed_payload, conversation_id, &event_ids);

        round.should_activate = should_activate;
        round.activating_session_info = activating_session_info;
        round.activating_runtime_context = activating_runtime_context;
        round.activating_assistant_message_id = activating_assistant_message_id;
        round.activations = activations;
        round.guided_event_ids = guided_event_ids;
        round.activated_remote_im_sources = activated_remote_im_sources;
        round.remote_im_skip_decision = remote_im_skip_decision;
        Ok(HookOutcome::Next(DispatchState::PrepareContext))
    })
}

/// 状态 3：准备上下文。
///
/// 第一钩子：建轮次（原 `activate_main_assistant` 那段）。它是钩子，不占状态格子。
/// 它内部会一直跑到本轮执行器返回，所以 4~6 目前仍在它体内。
fn dispatch_hook_chat_activate_round<'a>(round: &'a mut DispatchRound) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        // 核心执行器路径：建轮次在进状态机之前已由调用方完成，这条钩子让位给同状态的
        // core.prepare_context。chat 外壳路径（core 为 None）仍由这里建轮次。
        if round.core.is_some() {
            return Ok(HookOutcome::Continue);
        }
        let state_owned = round.state.clone();
        let state = &state_owned;
        let conversation_id = round.conversation_id.clone();
        let conversation_id = conversation_id.as_str();
        let event_ids = round.event_ids.clone();
        let round_chat_key = round.round_chat_key.clone();
        let round_stop_ids = round.round_stop_ids.clone();
        let latest_user_text = round.latest_user_text.clone();
        let history_flush_time = round.history_flush_time.clone();
        let oldest_queue_created_at = round.oldest_queue_created_at.clone();
        let remote_im_skip_decision = round.remote_im_skip_decision.clone();
        let should_activate = round.should_activate;
        let activating_session_info = round.activating_session_info.clone();
        let activating_runtime_context = round.activating_runtime_context.clone();
        let activating_assistant_message_id = round.activating_assistant_message_id.clone();
        let activated_remote_im_sources = round.activated_remote_im_sources.clone();
        let guided_event_ids = round.guided_event_ids.clone();
        let mut activations = round.activations.clone();
    // 3. 如果需要激活，调用主助理。
    // 只有真正跑完一轮助理回复，才算"本轮有产出"；护航据此判断是否已到可审的最终态。
    let mut activated_round_completed = false;
    if should_activate {
        if let Some(activating_session_info) = activating_session_info.as_ref() {
            // 同一批里可能有多个激活请求，但前台主助理轮次只能有一个。
            // 因此这里只保留最后一个激活请求作为实际流式绑定对象。
            let activation = activations.pop();
            let main_request_id = runtime_context_request_id_or_new(
                activating_runtime_context.as_ref(),
                activation
                    .as_ref()
                    .map(|item| format!("queue-{}", item.event_id))
                    .as_deref(),
                "queue",
            );
            match activate_main_assistant(
                state,
                activating_session_info,
                conversation_id,
                activation.clone(),
                activating_assistant_message_id.clone(),
                (!guided_event_ids.is_empty()).then_some(guided_event_ids.as_slice()),
                activating_runtime_context.clone(),
                activated_remote_im_sources.clone(),
                &oldest_queue_created_at,
                // 本轮的状态 3~6 在本实例里跑完：把轮次透下去，不另起状态机实例。
                Some(&mut *round),
            )
            .await
            {
                Ok(activated) => {
                    let result = activated.result;
                    let mut follow_up_sources = match remote_im_finalize_round_completion(
                        state,
                        &activated_remote_im_sources,
                        result.remote_im_reply_decision.as_deref(),
                        result.remote_im_reply_target.as_ref(),
                        None,
                        &history_flush_time,
                    ) {
                        Ok(sources) => sources,
                        Err(finalize_err) => {
                            runtime_log_warn(format!(
                            "[聊天] 远程联系人轮次收尾失败（完成分支） 原因={}",
                            finalize_err
                            ));
                            Vec::new()
                        }
                    };
                    follow_up_sources = filter_remote_im_follow_up_sources_for_pending_queue(
                        state,
                        conversation_id,
                        follow_up_sources,
                    );
                    emit_round_completed_event(
                        state,
                        conversation_id,
                        &result,
                        Some(activated.activation_id.as_str()),
                        Some(activated.request_id.as_str()),
                    );
                    activated_round_completed = true;
                    complete_pending_chat_events_with_result(state, &event_ids, result)?;
                    while !follow_up_sources.is_empty() {
                        let follow_up_started_at = now_iso();
                        let mut follow_up_context =
                            runtime_context_new("remote_im", "remote_im_followup");
                        follow_up_context.request_id = Some(format!(
                            "remote-im-follow-up-{}",
                            Uuid::new_v4()
                        ));
                        let follow_up_request_id = runtime_context_request_id_or_new(
                            Some(&follow_up_context),
                            None,
                            "queue",
                        );
                        runtime_log_info(format!(
                            "[聊天] 开始 待办数={}",
                            follow_up_sources.len()
                        ));
                        match activate_main_assistant(
                            state,
                            activating_session_info,
                            conversation_id,
                            None,
                            None,
                            None,
                            Some(follow_up_context),
                            follow_up_sources.clone(),
                            &follow_up_started_at,
                            // 待办逐轮外发是另一轮独立调度，不共用本批的轮次。
                            None,
                        )
                        .await
                        {
                            Ok(follow_up_activated) => {
                                let follow_up_result = follow_up_activated.result;
                                follow_up_sources = match remote_im_finalize_round_completion(
                                    state,
                                    &follow_up_sources,
                                    follow_up_result.remote_im_reply_decision.as_deref(),
                                    follow_up_result.remote_im_reply_target.as_ref(),
                                    None,
                                    &follow_up_started_at,
                                ) {
                                    Ok(sources) => sources,
                                    Err(finalize_err) => {
                                        runtime_log_warn(format!(
                                            "[聊天] 远程联系人待办续跑收尾失败 原因={}",
                                            finalize_err
                                        ));
                                        Vec::new()
                                    }
                                };
                                follow_up_sources =
                                    filter_remote_im_follow_up_sources_for_pending_queue(
                                        state,
                                        conversation_id,
                                        follow_up_sources,
                                    );
                                emit_round_completed_event(
                                    state,
                                    conversation_id,
                                    &follow_up_result,
                                    Some(follow_up_activated.activation_id.as_str()),
                                    Some(follow_up_activated.request_id.as_str()),
                                );
                                activated_round_completed = true;
                            }
                            Err(err) => {
                                // 停止不走 Err：走到这里的续跑失败是真的失败，照常上报。
                                emit_round_failed_event(
                                    state,
                                    conversation_id,
                                    &err,
                                    Some(follow_up_request_id.as_str()),
                                    Some(follow_up_request_id.as_str()),
                                );
                                if let Err(finalize_err) = remote_im_finalize_round_completion(
                                    state,
                                    &follow_up_sources,
                                    None,
                                    None,
                                    Some(&err),
                                    &follow_up_started_at,
                                ) {
                                    runtime_log_warn(format!(
                                        "[聊天] 远程联系人待办续跑收尾失败（失败分支） 原始错误={} 收尾错误={}",
                                        err, finalize_err
                                    ));
                                }
                                return Err(err);
                            }
                        }
                    }
                }
                Err(err) => {
                    // 这里的 Err 只代表真正的失败：停止不再走 Err，worker 正常返回 Ok 收尾。
                    emit_round_failed_event(
                        state,
                        conversation_id,
                        &err,
                        Some(main_request_id.as_str()),
                        Some(main_request_id.as_str()),
                    );
                    complete_pending_chat_events_with_error(state, &event_ids, &err)?;
                    if let Err(finalize_err) = remote_im_finalize_round_completion(
                        state,
                        &activated_remote_im_sources,
                        None,
                        None,
                        Some(&err),
                        &history_flush_time,
                    ) {
                        runtime_log_warn(format!(
                            "[聊天] 远程联系人轮次收尾失败（失败分支） 原始错误={} 收尾错误={}",
                            err, finalize_err
                        ));
                    }
                    return Err(err);
                }
            }
        }
    } else {
        // 这一批没进激活就收口：登记还挂在表上，不擦掉的话下一次调度会报
        // 「同一键上已有在跑的轮次」，看起来像上一轮还活着。
        // 按本轮自己的号认领，摘不到别人的条目；摘掉后顺手清掉本轮留在待停列表里的号。
        unregister_inflight_chat_round(state, &round_chat_key, &round_stop_ids);
        set_conversation_remote_im_activation_sources(state, conversation_id, Vec::new())?;
        set_conversation_remote_im_assistant_context(state, conversation_id, None)?;
        if !guided_event_ids.is_empty() {
            let error_text = "引导消息未能触发助理回复";
            complete_pending_chat_events_with_error(state, &event_ids, error_text)?;
            return Err(error_text.to_string());
        }
        // 不激活时，本批消息依然已经是正式历史的一部分。
        // 这里只回传一个“已落地但未开启新轮次”的结果，前端应刷新历史，
        // 但不应启动新的主助理流式显示。
        complete_pending_chat_events_with_result(
            state,
            &event_ids,
            SendChatResult {
                conversation_id: conversation_id.to_string(),
                latest_user_text,
                assistant_text: String::new(),
                final_response_text: String::new(),
                archived_before_send: false,
                assistant_message: None,
                provider_prompt_tokens: None,
                estimated_prompt_tokens: None,
                effective_prompt_tokens: None,
                effective_prompt_source: None,
                context_window_tokens: None,
                max_output_tokens: None,
                context_usage_percent: None,
                remote_im_reply_decision: remote_im_skip_decision,
                remote_im_reply_target: None,
                usage: None,
                activation_request_id: None,
            },
        )?;
    }

        round.batch_outcome = Ok(activated_round_completed);
        Ok(HookOutcome::Next(DispatchState::CheckContinuation))
    })
}

/// 激活主助理
///
/// 注意：这里只负责启动“下一轮主助理”，不负责把新消息写进历史。
/// 新消息进入历史的动作已经在 process_conversation_batch 中完成。
async fn activate_main_assistant(
    state: &AppState,
    session_info: &ChatSessionInfo,
    conversation_id: &str,
    activation: Option<QueuedChatActivation>,
    assistant_message_id: Option<String>,
    guided_event_ids: Option<&[String]>,
    runtime_context: Option<RuntimeContext>,
    remote_im_activation_sources: Vec<RemoteImActivationSource>,
    oldest_queue_created_at: &str,
    // 外层调度轮次：chat 批次入口把状态机轮次透传下来，本轮的状态 3~6 在同一个实例里跑完。
    // 远程 IM 待办逐轮外发时传 None——那是另一轮独立调度。
    parent: Option<&mut DispatchRound>,
) -> Result<ActivatedAssistantResult, String> {
    // 这里不再看截止时间：它只管 worker 还没起来的活，已经在出队处判过。
    // worker 起来之后只认结束信号，上一层（写历史之后）已经判过。
    let mut runtime_context = runtime_context.unwrap_or_default();
    if runtime_context.bound_remote_im_activation_source.is_none() {
        runtime_context.bound_remote_im_activation_source =
            resolve_bound_remote_im_activation_source(&remote_im_activation_sources);
    }
    let activation_trace_id = activation
        .as_ref()
        .map(|item| format!("queue-{}", item.event_id));
    let activation_delta_channel = activation
        .as_ref()
        .and_then(|item| item.delta_channel.clone());
    let trace_id = runtime_context_request_id_or_new(
        Some(&runtime_context),
        activation_trace_id.as_deref(),
        "queue",
    );
    if runtime_context.request_id.is_none() {
        runtime_context.request_id = Some(trace_id.clone());
    }
    if runtime_context.target_conversation_id.is_none() {
        runtime_context.target_conversation_id = Some(conversation_id.to_string());
    }
    if runtime_context.executor_agent_id.is_none() {
        runtime_context.executor_agent_id = Some(session_info.agent_id.clone());
    }
    let executor_agent_id = runtime_context
        .executor_agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(session_info.agent_id.as_str())
        .to_string();

    // 这里曾经有一道 preflight：命中会话上的停止意图就整轮跳过。
    // 那条分支已整段删除——用户消息一旦发出就必须被激活，
    // 停止的目标由请求里的调度身份指定，不存在「留给下一轮消费」的意图。
    let activation_id = trace_id.clone();
    let activation_reason = resolve_activation_reason(&runtime_context);
    let stream_started_at = now_iso();
    let stream_started_at_ms = now_unix_ms();
    let assistant_message_id = assistant_message_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if let Some(latest_message) = conversation_service_v2()
        .get_conversation_recent_messages(state, conversation_id, 1)?
        .pop()
    {
        if main_assistant_activation_should_reject_latest_message(
            &latest_message,
            executor_agent_id.as_str(),
        ) {
            return Err("当前最后一条消息来自助理自身，无需重复激活。".to_string());
        }
    }
    conversation_service_v2().bootstrap_streaming_assistant_message(
        state,
        &AssistantMessageBootstrapInput {
            conversation_id: conversation_id.to_string(),
            assistant_message_id: assistant_message_id.clone(),
            speaker_agent_id: executor_agent_id.clone(),
            created_at: Some(stream_started_at.clone()),
            provider_meta_patch: None,
            compaction_preserved_messages: None,
        },
    )?;
    reset_conversation_stream_runtime_cache(
        state,
        conversation_id,
        activation_id.as_str(),
        trace_id.as_str(),
        executor_agent_id.as_str(),
        assistant_message_id.as_str(),
        stream_started_at.as_str(),
        stream_started_at_ms,
    )?;
    // 本轮所有权令牌：收尾只认它。停止命令会当场交还它、新一轮会换掉它，
    // 两种情况都意味着这一轮的收尾不许再动会话状态与流式缓存。
    let round_owner = begin_conversation_round_owner(state, conversation_id)?;
    // 令牌随运行上下文一路带到发送入口：那里要在发请求前自检「本轮是否还持有所有权」。
    // 停止命令认领会把槽上的令牌清掉，两处不一致就是「这一轮已被收走」。
    runtime_context.round_owner = Some(round_owner.clone());
    emit_round_started_event(
        state,
        conversation_id,
        activation_id.as_str(),
        trace_id.as_str(),
        assistant_message_id.as_str(),
        activation_reason.as_str(),
        executor_agent_id.as_str(),
        stream_started_at.as_str(),
        stream_started_at_ms,
    );

    // 设置状态为 AssistantStreaming
    set_conversation_runtime_state_and_emit(
        state,
        conversation_id,
        MainSessionState::AssistantStreaming,
    )?;
    set_conversation_remote_im_activation_sources(
        state,
        conversation_id,
        remote_im_activation_sources.clone(),
    )?;
    if let Some(event_ids) = guided_event_ids.filter(|items| !items.is_empty()) {
        let removed = remove_queue_events_by_ids(state, conversation_id, event_ids)?;
        emit_chat_queue_snapshot(state);
        runtime_log_info(format!(
            "[聊天] 完成 任务=remove_guided_queue_after_busy 事件数={} 移除数={}",
            event_ids.len(),
            removed
        ));
    }

    // 对 WeixinOc 渠道启动 typing 状态（对方正在输入）
    let weixin_oc_typing_sources: Vec<(String, String, WeixinOcCredentials)> = {
        let config = state_read_config_cached(state);
        let config = match config {
            Ok(c) => c,
            Err(err) => {
                runtime_log_warn(format!("[聊天] 读取配置失败，跳过 typing 启动 原因={}", err));
                AppConfig::default()
            }
        };
        remote_im_activation_sources
            .iter()
            .filter(|src| src.platform == RemoteImPlatform::WeixinOc)
            .filter_map(|src| {
                let channel = remote_im_channel_by_id(&config, &src.channel_id)?;
                let effective_channel =
                    remote_im_channel_with_effective_credentials(state, channel).ok()?;
                let credentials = WeixinOcCredentials::from_value(&effective_channel.credentials);
                if credentials.token.trim().is_empty() {
                    runtime_log_info(format!(
                        "[聊天] 跳过个人微信 typing: 缺少有效 token 渠道={}",
                        src.channel_id
                    ));
                    return None;
                }
                Some((
                    src.channel_id.clone(),
                    src.remote_contact_id.clone(),
                    credentials,
                ))
            })
            .collect()
    };
    for (ch_id, contact_id, credentials) in &weixin_oc_typing_sources {
        let ctx_token = weixin_oc_manager()
            .get_context_token(&ch_id, &contact_id)
            .await;
        weixin_oc_manager()
            .start_typing(&ch_id, credentials.clone(), &contact_id, ctx_token)
            .await;
    }

    // 对 QQ 官方机器人渠道发送「输入中」状态（主动消息路径，不占用被动回复配额）
    let qq_official_typing_sources: Vec<(RemoteImChannelConfig, String, String)> = {
        let config = state_read_config_cached(state);
        let config = match config {
            Ok(c) => c,
            Err(err) => {
                runtime_log_warn(format!(
                    "[聊天] 读取配置失败，跳过 QQ 官方机器人 typing 启动 原因={}",
                    err
                ));
                AppConfig::default()
            }
        };
        remote_im_activation_sources
            .iter()
            .filter(|src| src.platform == RemoteImPlatform::QqOfficial)
            .filter_map(|src| {
                let channel = remote_im_channel_by_id(&config, &src.channel_id)?;
                let effective_channel =
                    remote_im_channel_with_effective_credentials(state, channel).ok()?;
                let credentials = QqOfficialCredentials::from_value(&effective_channel.credentials);
                if credentials.normalized_app_id().is_empty()
                    || credentials.normalized_app_secret().is_empty()
                {
                    runtime_log_info(format!(
                        "[聊天] 跳过 QQ 官方机器人 typing: 缺少有效凭证 渠道={}",
                        src.channel_id
                    ));
                    return None;
                }
                Some((
                    effective_channel,
                    src.remote_contact_type.clone(),
                    src.remote_contact_id.clone(),
                ))
            })
            .collect()
    };
    for (channel, contact_type, contact_id) in &qq_official_typing_sources {
        qq_official_manager()
            .send_input_notify(channel, contact_type, contact_id)
            .await;
    }

    // 外部执行者与内置调度同级：这里拿到 binding 就直接进外部执行器，不再透传内置轮次。
    // 判据用发送入口那一份（`read_conversation_external_binding`），不另抄一份。
    let external_binding = read_conversation_external_binding(state, conversation_id);
    // 外部路径要的是这一条用户原话：队列入口已经把用户消息落库了，请求本身是
    // trigger_only、payload 全空。这里取的是这条用户消息的全部文本块——多段不丢、
    // 各段原有空白不裁、不带系统块；不是内置那套「只取首段且 trim」的 `latest_user_text`。
    // 内置路径的 payload 保持全空。
    let external_prompt = external_binding.as_ref().and_then(|_| {
        parent
            .as_ref()
            .and_then(|round| external_turn_prompt_from_events(&round.events))
    });
    // 附件与正文同源：这条 trigger_only 请求的 payload 是有意全空的，附件只在这条
    // 用户消息的 parts 里。取数入口只有 round_events 这一处，不再看 payload。
    let external_attachments = external_binding
        .as_ref()
        .and_then(|_| {
            parent
                .as_ref()
                .map(|round| external_turn_attachments_from_events(&round.events))
        })
        .unwrap_or_default();
    // 外部轮次的收尾不经过内置入口：那边的「摘本轮登记」写在发送入口收尾段里，
    // 外部在准备之前就转走了，登记会一直挂在表上——下一次调度看上去就像上一轮还活着。
    let external_round_ownership = external_binding.as_ref().and_then(|_| {
        parent
            .as_ref()
            .map(|round| (round.round_chat_key.clone(), round.round_stop_ids.clone()))
    });

    // 构造 trigger_only 请求
    let request = SendChatRequest {
        trigger_only: true, // 不写入新消息，只触发助理回复
        session: Some(SessionSelector {
            api_config_id: None,
            agent_id: executor_agent_id.clone(),
            conversation_id: Some(conversation_id.to_string()),
        }),
        payload: ChatInputPayload {
            // 外部执行者要的是这一条用户原话（全部文本块）；内置路径保持 None。
            text: external_prompt.clone(),
            display_text: None,
            parts: None,
            images: None,
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: None,
        },
        speaker_agent_id: None,
        trace_id: Some(trace_id.clone()),
        assistant_message_id: Some(assistant_message_id.clone()),
        oldest_queue_created_at: Some(oldest_queue_created_at.to_string()),
        remote_im_activation_sources,
        runtime_context: Some(runtime_context),
    };

    // 使用 emit 作为远程激活轮次的流式主通道，避免前端窗口重绑定造成 channel 失联。
    let state_for_delta = state.clone();
    let conversation_id_for_emit = conversation_id.to_string();
    let activation_delta_channel_for_emit = activation_delta_channel.clone();
    let stream_start_rebind_emitted = std::sync::Arc::new(std::sync::Mutex::new(false));
    let stream_start_rebind_emitted_for_channel = stream_start_rebind_emitted.clone();
    let active_channel: tauri::ipc::Channel<AssistantDeltaEvent> = tauri::ipc::Channel::new(
        move |body| {
            let parsed_event = match body {
                tauri::ipc::InvokeResponseBody::Json(json) => {
                    serde_json::from_str::<AssistantDeltaEvent>(&json).ok()
                }
                tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                    serde_json::from_slice::<AssistantDeltaEvent>(&bytes).ok()
                }
            };
            if let Some(mut event) = parsed_event {
                match update_conversation_stream_runtime_cache(
                    &state_for_delta,
                    &conversation_id_for_emit,
                    &event,
                ) {
                    Ok(Some(snapshot)) => {
                        event.stream_cache = Some(snapshot);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        runtime_log_warn(format!(
                            "[聊天] 更新失败 类型={} 原因={}",
                            event.kind.as_deref().unwrap_or("delta"),
                            err
                        ));
                    }
                }
                let mut stream_start_rebind_guard =
                    stream_start_rebind_emitted_for_channel.lock().ok();
                if stream_start_rebind_guard
                    .as_ref()
                    .map(|flag| !**flag)
                    .unwrap_or(true)
                    && is_visible_stream_progress_event(&event)
                {
                    if let Some(flag) = stream_start_rebind_guard.as_mut() {
                        **flag = true;
                    }
                }
                if event.kind.as_deref() == Some("stream_rebind_required") {
                    emit_stream_rebind_required_event(
                        &state_for_delta,
                        &conversation_id_for_emit,
                        event.request_id.as_deref(),
                        event.phase_id.as_deref(),
                        event.reason.as_deref().unwrap_or("tool_start"),
                    );
                } else {
                    let active_view_delivered = dispatch_assistant_delta_to_active_view(
                        &state_for_delta,
                        &conversation_id_for_emit,
                        &event,
                    );
                    if should_use_activation_delta_fallback(
                        active_view_delivered,
                        activation_delta_channel_for_emit.is_some(),
                    ) {
                        if let Some(channel) = activation_delta_channel_for_emit.as_ref() {
                            if let Err(err) = channel.send(event.clone()) {
                                runtime_log_warn(format!(
                                    "[聊天] 降级 任务=投递本次发送通道 类型={} 原因={}",
                                    event.kind.as_deref().unwrap_or("delta"),
                                    err
                                ));
                            }
                        }
                    }
                }
            }
            Ok(())
        },
    );

    // 同级分派：外部直接进外部执行器（它自己起进程、收流、落盘、写回 session_id），
    // 内置才进发送入口并透传本轮状态机。
    let result = match external_binding.as_ref() {
        Some(binding) => {
            run_external_turn(&request, &external_attachments, binding, state, &active_channel).await
        }
        None => send_chat_message_inner(request, state, &active_channel, parent).await,
    };

    // 外部轮次的收尾不经过内置入口：那边的「摘本轮登记」写在发送入口收尾段里，
    // 而外部在准备之前就转走了，登记会一直挂在表上——下一次调度看上去就像上一轮还活着。
    // 沿用同一个 helper：按本轮自己的号认领，摘不到已经被新一轮接手的条目。
    if let Some((round_chat_key, round_stop_ids)) = external_round_ownership.as_ref() {
        unregister_inflight_chat_round(state, round_chat_key, round_stop_ids);
    }

    // WeixinOc 渠道：回复结束后停止 typing
    for (ch_id, contact_id, _) in &weixin_oc_typing_sources {
        weixin_oc_manager().stop_typing(ch_id, contact_id).await;
    }

    if let Err(err) =
        set_conversation_remote_im_activation_sources(state, conversation_id, Vec::new())
    {
        runtime_log_error(format!(
            "[聊天] 清理远程IM激活来源失败 原因={}",
            err
        ));
    }
    if let Err(err) = set_conversation_remote_im_assistant_context(state, conversation_id, None) {
        runtime_log_error(format!(
            "[聊天] 清理远程IM当前助理失败 原因={}",
            err
        ));
    }

    // 收尾只认自己的令牌：这一轮若已被停止命令当场收走（会话已置就绪、内容已落盘），
    // 或用户紧接着发起了新一轮（令牌被换掉），这里必须静默退出，
    // 绝不能把新一轮的运行态与流式缓存擦掉。
    match finish_conversation_round(state, conversation_id, round_owner.as_str()) {
        Ok(true) => {}
        Ok(false) => runtime_log_info(format!(
            "[聊天] 跳过 任务=轮次收尾复位 原因=这一轮已被停止收走或已被新一轮接管 会话={conversation_id}"
        )),
        Err(err) => runtime_log_warn(format!(
            "[聊天] 轮次收尾复位失败 会话={conversation_id} 错误={err}"
        )),
    }

    // 后台会话活动标记：前台观看时不写 completed/failed，直接清标记
    let is_watched = state
        .active_chat_view_bindings
        .lock()
        .ok()
        .map(|bindings| {
            bindings.values().any(|b| b.conversation_id.trim() == conversation_id)
        })
        .unwrap_or(false)
        || detached_chat_window_for_conversation(conversation_id).is_some();
    if is_watched {
        clear_conversation_list_activity_mark(state, conversation_id);
    } else {
        match &result {
            Ok(_) => {
                set_conversation_list_activity_mark(
                    state,
                    conversation_id,
                    ConversationListActivityMark {
                        activity: "completed".to_string(),
                        failed_message: None,
                        completed_at: Some(now_iso()),
                    },
                );
            }
            Err(err) => {
                // 停止不走 Err；能走到这里的就是真失败，如实标记。
                set_conversation_list_activity_mark(
                    state,
                    conversation_id,
                    ConversationListActivityMark {
                        activity: "failed".to_string(),
                        failed_message: Some(err.clone()),
                        completed_at: None,
                    },
                );
            }
        }
    }

    // 活动标记只影响当前会话概览项，避免大列表全量广播。
    if let Err(err) = emit_unarchived_conversation_overview_item_updated_from_state(
        state,
        conversation_id,
    ) {
        runtime_log_debug(format!(
            "[聊天] 跳过 任务=活动标记更新后推送 原因={}",
            err
        ));
    }

    // 队员这一轮出错，转给它的队长：只看出错与否，与用户是否正在观看无关。
    if let Err(err) = &result {
        team_notify_leader_member_failed(state, conversation_id, err.as_str());
    }

    result.map(|result| {
        // 压缩重开会为新一轮重新生成 request_id，并用它发轮次开始事件；
        // 收尾事件必须沿用同一个标识，否则前端按「标识必须相等」判定时会丢弃终态。
        let final_activation_id = result
            .activation_request_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| activation_id.clone());
        ActivatedAssistantResult {
            result,
            activation_id: final_activation_id.clone(),
            request_id: final_activation_id,
        }
    })
}

include!("scheduler/round_events.rs");
fn collect_active_chat_view_activations(
    state: &AppState,
    conversation_id: &str,
) -> Result<Vec<QueuedChatActivation>, String> {
    let bindings = state
        .active_chat_view_bindings
        .lock()
        .map_err(|_| "Failed to lock active chat view bindings".to_string())?;
    let conversation_id = conversation_id.trim();
    let binding_snapshot = bindings
        .values()
        .map(|binding| {
            format!(
                "{}#{}=>{}",
                binding.window_label, binding.binding_id, binding.conversation_id,
            )
        })
        .collect::<Vec<_>>();
    runtime_log_debug(format!(
        "[聊天] 绑定快照 绑定={}",
        binding_snapshot.join("、")
    ));
    let exact = bindings
        .iter()
        .filter_map(|(window_label, binding)| {
            if binding.conversation_id != conversation_id {
                return None;
            }
            Some(QueuedChatActivation {
                event_id: format!("active-view:{window_label}"),
                delta_channel: None,
            })
        })
        .collect::<Vec<_>>();
    if !exact.is_empty() {
        runtime_log_info(format!(
            "[聊天] 绑定筛选命中(exact) 命中={}",
            exact.len()
        ));
        return Ok(exact);
    }

    runtime_log_info(format!(
        "[聊天] 绑定筛选未命中 绑定数={}",
        bindings.len()
    ));
    Ok(Vec::new())
}

fn take_queued_chat_activations(
    state: &AppState,
    event_ids: &[String],
) -> Result<Vec<QueuedChatActivation>, String> {
    let mut channels = state
        .pending_chat_delta_channels
        .lock()
        .map_err(|_| "Failed to lock pending chat delta channels".to_string())?;
    let mut activations = Vec::<QueuedChatActivation>::new();
    for event_id in event_ids {
        if let Some(delta_channel) = channels.remove(event_id) {
            activations.push(QueuedChatActivation {
                event_id: event_id.clone(),
                delta_channel: Some(delta_channel),
            });
        }
    }
    Ok(activations)
}

fn complete_pending_chat_events_with_result(
    state: &AppState,
    event_ids: &[String],
    result: SendChatResult,
) -> Result<(), String> {
    let mut channels = state
        .pending_chat_delta_channels
        .lock()
        .map_err(|_| "Failed to lock pending chat delta channels".to_string())?;
    let mut senders = state
        .pending_chat_result_senders
        .lock()
        .map_err(|_| "Failed to lock pending chat result senders".to_string())?;
    for event_id in event_ids {
        channels.remove(event_id);
        if let Some(sender) = senders.remove(event_id) {
            let _ = sender.send(Ok(result.clone()));
        }
    }
    Ok(())
}

fn complete_pending_chat_events_with_error(
    state: &AppState,
    event_ids: &[String],
    error: &str,
) -> Result<(), String> {
    let mut channels = state
        .pending_chat_delta_channels
        .lock()
        .map_err(|_| "Failed to lock pending chat delta channels".to_string())?;
    let mut senders = state
        .pending_chat_result_senders
        .lock()
        .map_err(|_| "Failed to lock pending chat result senders".to_string())?;
    for event_id in event_ids {
        channels.remove(event_id);
        if let Some(sender) = senders.remove(event_id) {
            let _ = sender.send(Err(error.to_string()));
        }
    }
    Ok(())
}

// ==================== 意外重启恢复 ====================

/// 意外退出后用来续跑的系统引导语。固定英文，不改写、不本地化。
const RECOVERY_SYSTEM_GUIDED_TEXT: &str = "System exited unexpectedly. Please continue.";

/// 启动时把崩溃前挂着的调度拉起来。只在后台 worker 里跑，不占主线程。
pub(crate) fn schedule_interrupted_dispatch_recovery(state: &AppState) {
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        recover_interrupted_active_dispatches(&state);
    });
}

/// 读一次重启原因，挑出这次复活要用的引导语：读到可用原因就用原因文本，读不到退回默认那句。
///
/// 单独成函数是为了让「原因 → 引导语」这一段能被单测直接打到，不必真起一轮调度。
fn resolve_recovery_guided_text(state: &AppState) -> String {
    take_restart_reason_text(state).unwrap_or_else(|| RECOVERY_SYSTEM_GUIDED_TEXT.to_string())
}

/// 读一遍运行态表：每条记录取出即删，还原队列，再塞一条系统引导消息激活会话。
fn recover_interrupted_active_dispatches(state: &AppState) {
    // 一次启动只读一次：这条原因服务所有会话，不逐条重读。
    let guided_text = resolve_recovery_guided_text(state);
    let records = match message_store::active_dispatch_list_all(&state.data_path) {
        Ok(records) => records,
        Err(err) => {
            // 恢复没跑成，原因先留着（有过期窗口兜底）；清掉会让下一次启动彻底失去线索。
            runtime_log_error(format!(
                "[聊天调度] 恢复失败 任务=读取调度运行态 错误={err}"
            ));
            return;
        }
    };
    if records.is_empty() {
        // 没有要复活的会话，这条原因已经没用了：留着只会在下一次启动被误读。
        clear_restart_reason(state);
        return;
    }
    runtime_log_info(format!(
        "[聊天调度] 开始 任务=意外重启恢复 会话数={}",
        records.len()
    ));
    for record in records {
        let conversation_id = record.conversation_id.trim().to_string();
        if conversation_id.is_empty() {
            continue;
        }
        // 取出即删：恢复只做一次，不留二次拉起的可能。
        if let Err(err) = message_store::active_dispatch_remove(&state.data_path, &conversation_id) {
            runtime_log_warn(format!(
                "[聊天调度] 恢复 清除运行态失败 会话={conversation_id} 错误={err}"
            ));
        }
        // 先发起调度：此刻内存队列还是空的，引导不会被排进队，而是直接开出这一轮。
        // 这一轮一旦起来，会话就在跑，队列里的话取不出来，只能等它收口。
        let Some(event) = build_recovery_system_guided_event(state, &conversation_id, &guided_text) else {
            runtime_log_warn(format!(
                "[聊天调度] 恢复 跳过 会话={conversation_id} 原因=会话不可用"
            ));
            continue;
        };
        match ingress_chat_event(state, event) {
            Ok(ingress) => {
                // 这一轮真正跑起来：引导直接开跑，由它把这轮带出来。
                let direct = matches!(ingress, ChatEventIngress::Direct(_));
                trigger_chat_event_after_ingress_with_delay(
                    state,
                    ingress,
                    std::time::Duration::ZERO,
                );
                if direct {
                    runtime_log_info(format!(
                        "[聊天调度] 恢复 已发起调度 会话={conversation_id}"
                    ));
                } else {
                    // 重启后内存是干净的，正常不会走到这里；真被排进队就如实记一笔。
                    runtime_log_warn(format!(
                        "[聊天调度] 恢复 引导被排进队列 会话={conversation_id}"
                    ));
                }
            }
            Err(err) => runtime_log_warn(format!(
                "[聊天调度] 恢复 发起调度失败 会话={conversation_id} 错误={err}"
            )),
        }
        // 再重新入队：崩溃前还排着的话放回队列，等这一轮收口后按平常的规矩出来。
        match serde_json::from_str::<Vec<ChatPendingEvent>>(&record.pending_queue_json) {
            Ok(events) if !events.is_empty() => {
                match lock_conversation_runtime_slots(state) {
                    Ok(mut slots) => {
                        let slot = conversation_slot_mut(&mut slots, &conversation_id);
                        let restored = events.len();
                        for event in events {
                            slot.pending_queue.push_back(event);
                        }
                        runtime_log_info(format!(
                            "[聊天调度] 恢复 队列已还原 会话={conversation_id} 条数={restored}"
                        ));
                    }
                    Err(err) => runtime_log_warn(format!(
                        "[聊天调度] 恢复 还原队列失败 会话={conversation_id} 错误={err}"
                    )),
                }
                // 队列动了就同步一次：这一轮中途再崩，还排着的话还能被接回来。
                sync_active_dispatch(state, &conversation_id);
            }
            Ok(_) => {}
            Err(err) => runtime_log_warn(format!(
                "[聊天调度] 恢复 队列反序列化失败 会话={conversation_id} 错误={err}"
            )),
        }
    }
    // 恢复循环全部走完之后清原因：一条原因服务全部会话，不在每条记录里删。
    clear_restart_reason(state);
    trigger_chat_queue_processing(state);
}

/// 构造那条固定英文的系统引导消息：系统身份、引导模式、写完历史就激活助理。
///
/// `guided_text` 由调用方给：启动时读一次重启原因，读到就用它，读不到才用默认常量。
fn build_recovery_system_guided_event(
    state: &AppState,
    conversation_id: &str,
    guided_text: &str,
) -> Option<ChatPendingEvent> {
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok()?;
    let now = now_iso();
    let message = ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "user".to_string(),
        created_at: now.clone(),
        speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
        parts: vec![MessagePart::Text {
            text: guided_text.to_string(),
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(serde_json::json!({ "messageKind": "unexpected_exit_recovery" })),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    };
    Some(ChatPendingEvent {
        id: Uuid::new_v4().to_string(),
        conversation_id: conversation_id.to_string(),
        created_at: now,
        created_at_ms: now_unix_ms(),
        source: ChatEventSource::System,
        queue_mode: ChatQueueMode::Guided,
        messages: vec![message],
        activate_assistant: true,
        assistant_message_id: None,
        session_info: ChatSessionInfo {
            agent_id: meta.agent_id,
        },
        runtime_context: Some(runtime_context_new(
            "system_message",
            "unexpected_exit_recovery",
        )),
        sender_info: None,
    })
}
