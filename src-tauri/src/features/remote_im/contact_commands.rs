/// 远程联系人写入门闩。
///
/// 联系人的写命令今天都是同步命令，靠「主线程串行执行」顺带互斥。命令壳改 async 之后，
/// `remote_im_mutate_contact` 这种「读一条 → 改 → upsert」会被别的写命令插进来，
/// 表现为后写者用更旧的整条快照覆盖前写者的字段。`state_service_upsert_remote_im_contact`
/// 只保证单事务，管不到这一整段。
///
/// 只包「整条写命令」：锁在各写命令的 `_inner` 入口取，覆盖「读-改-写 + 后续会话绑定同步」
/// 整段。`remote_im_mutate_contact` 自己**不取锁**——它是所有写命令的公共内核，若它再取一次，
/// std 锁不可重入，立刻自锁死。调用方在返回之后跑的 CAS 解析
/// （`remote_im_resolve_contact_session_target_atomic` 自带基线比对重试）仍在同一把锁内，不重入。
static CONTACT_MUTATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_contact_mutation() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    CONTACT_MUTATION_LOCK.lock().map_err(|err| {
        named_lock_error(
            "CONTACT_MUTATION_LOCK",
            file!(),
            line!(),
            module_path!(),
            &err,
        )
    })
}

fn remote_im_list_channels_inner(state: &AppState) -> Result<Vec<RemoteImChannelConfig>, String> {
    let config = state_read_config_cached(state)?;
    Ok(config.remote_im_channels)
}

#[tauri::command]
async fn remote_im_list_channels(
    state: State<'_, AppState>,
) -> Result<Vec<RemoteImChannelConfig>, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_list_channels", move || {
        remote_im_list_channels_inner(&app_state)
    })
    .await
}

fn remote_im_list_contacts_inner(state: &AppState) -> Result<Vec<RemoteImContact>, String> {
    let mut contacts = state_service_list_remote_im_contacts(state, None)?;
    for contact in contacts.iter_mut() {
        remote_im_hydrate_contact_workspaces_from_conversation(state, contact);
    }
    contacts.sort_by(|a, b| {
        a.channel_id
            .cmp(&b.channel_id)
            .then_with(|| b.last_message_at.cmp(&a.last_message_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(contacts)
}

fn remote_im_hydrate_contact_workspaces_from_conversation(
    state: &AppState,
    contact: &mut RemoteImContact,
) {
    let Some(conversation_id) = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(meta) => contact.shell_workspaces = meta.shell_workspaces.clone(),
        Err(err) => runtime_log_warn(format!(
            "[远程IM] 联系人工作区读取失败 联系人={} 会话={} 原因={err}",
            contact.id, conversation_id
        )),
    }
}

/// 联系人工作区的唯一落点是绑定会话：设置页保存与批量改权限都走这里，
/// 联系人自身的 `shell_workspaces` 不再写入。
fn remote_im_write_contact_conversation_workspaces(
    state: &AppState,
    contact: &RemoteImContact,
    shell_workspaces: Vec<ShellWorkspaceConfig>,
) -> Result<(), String> {
    let conversation_id = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("联系人尚未绑定会话，无法保存工作区：{}", contact.id))?;
    conversation_service_v2().update_shell_workspace(
        state,
        conversation_id,
        None,
        Some(shell_workspaces),
        None,
        None,
        None,
        None,
        None,
    )?;
    mark_prompt_cache_rebuild_for_system_environment_by_conversation(state, conversation_id);
    Ok(())
}

/// 批量统一权限档：只改绑定会话；远程会话只有只读 / 完全，非 `full_access` 一律按只读写。
fn remote_im_apply_contact_workspace_access(
    state: &AppState,
    contact: &RemoteImContact,
    access: &str,
) -> Result<bool, String> {
    let Some(conversation_id) = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(false);
    };
    let meta = conversation_service_v2().get_conversation_meta(state, conversation_id)?;
    if meta.shell_workspaces.is_empty() {
        return Ok(false);
    }
    let target = if normalize_shell_workspace_access_text(access) == SHELL_WORKSPACE_ACCESS_FULL_ACCESS
    {
        SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string()
    } else {
        SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string()
    };
    let mut workspaces = meta.shell_workspaces.clone();
    let mut changed = false;
    for workspace in workspaces.iter_mut() {
        if workspace.access != target {
            workspace.access = target.clone();
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    remote_im_write_contact_conversation_workspaces(state, contact, workspaces)?;
    Ok(true)
}

fn remote_im_mutate_contact<T>(
    state: &AppState,
    contact_id: &str,
    mutate: impl FnOnce(&mut RemoteImContact) -> Result<T, String>,
) -> Result<T, String> {
    // 不取 CONTACT_MUTATION_LOCK：由调用它的写命令在入口持有，这里再取一次就是自锁死。
    let mut contact = state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("未找到远程联系人：{contact_id}"))?;
    let output = mutate(&mut contact)?;
    state_service_upsert_remote_im_contact(state, &contact)?;
    Ok(output)
}

fn remote_im_get_contact_by_id(
    state: &AppState,
    contact_id: &str,
) -> Result<RemoteImContact, String> {
    state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("未找到远程联系人：{contact_id}"))
}

// ========== 远程入站瞬时去重 ==========

const REMOTE_IM_INBOUND_RECENT_PLATFORM_MESSAGE_ID_LIMIT: usize = 10;

static REMOTE_IM_INBOUND_RECENT_PLATFORM_MESSAGE_IDS: OnceLock<
    Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>>,
> = OnceLock::new();

fn remote_im_inbound_recent_platform_message_ids(
) -> &'static Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>> {
    REMOTE_IM_INBOUND_RECENT_PLATFORM_MESSAGE_IDS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn remote_im_remember_inbound_platform_message_id(
    channel_id: &str,
    platform_message_id: Option<&str>,
) -> Result<bool, String> {
    let channel_id = channel_id.trim();
    let platform_message_id = platform_message_id
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(platform_message_id) = platform_message_id else {
        return Ok(false);
    };
    if channel_id.is_empty() {
        return Ok(false);
    }
    let mut store = remote_im_inbound_recent_platform_message_ids()
        .lock()
        .map_err(|_| "远程入站去重表不可用".to_string())?;
    let recent_ids = store
        .entry(channel_id.to_string())
        .or_insert_with(std::collections::VecDeque::new);
    if recent_ids.iter().any(|item| item == platform_message_id) {
        return Ok(true);
    }
    recent_ids.push_back(platform_message_id.to_string());
    while recent_ids.len() > REMOTE_IM_INBOUND_RECENT_PLATFORM_MESSAGE_ID_LIMIT {
        recent_ids.pop_front();
    }
    Ok(false)
}

// ========== 远程会话能量仪表盘 ==========

const REMOTE_IM_CONTACT_DASHBOARD_UPDATED_EVENT: &str =
    "easy-call:remote-im-contact-dashboard-updated";
const REMOTE_IM_CONTACT_DASHBOARD_PUSH_INTERVAL_SECONDS: u64 = 3;

#[derive(Default)]
struct RemoteImContactDashboardSubscriptions {
    contact_ids_by_window: std::collections::HashMap<String, String>,
    push_worker_running: bool,
}

static REMOTE_IM_CONTACT_DASHBOARD_SUBSCRIPTIONS: OnceLock<
    Mutex<RemoteImContactDashboardSubscriptions>,
> = OnceLock::new();

fn remote_im_contact_dashboard_subscriptions(
) -> &'static Mutex<RemoteImContactDashboardSubscriptions> {
    REMOTE_IM_CONTACT_DASHBOARD_SUBSCRIPTIONS
        .get_or_init(|| Mutex::new(RemoteImContactDashboardSubscriptions::default()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactDashboardSnapshot {
    contact_id: String,
    energy: f64,
    maximum_energy: f64,
    energy_percent: f64,
    energy_recovery_per_second: f64,
    presence: String,
    last_presence_at: Option<String>,
    watermark: String,
    updated_at: String,
    #[serde(default)]
    next_inspection_remaining_seconds: Option<f64>,
    #[serde(default)]
    next_inspection_kind: Option<String>,
    /// 前端胶囊用的「正在忙」类型集合：`inspection`（巡检执行中）、
    /// `expertReply`（专家会话正在应答）。空数组表示空闲。
    #[serde(default)]
    busy_kinds: Vec<String>,
    /// 最近一条需要让用户看见的提示：未触发原因（如「已入库、未触发」）或失败原因。
    #[serde(default)]
    notice: Option<RemoteImContactDashboardNotice>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactDashboardNotice {
    level: String,
    text: String,
    at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactDashboardInput {
    contact_id: String,
    #[serde(default)]
    known_watermark: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactDashboardSyncResult {
    snapshot: RemoteImContactDashboardSnapshot,
    changed: bool,
}

fn remote_im_contact_dashboard_presence_label(state: RemoteImPresenceState) -> &'static str {
    match state {
        RemoteImPresenceState::Away => "away",
        RemoteImPresenceState::Present => "present",
    }
}

/// 仪表盘「正在忙」的类型集合。只做展示。
fn remote_im_contact_dashboard_busy_kinds(
    state: &AppState,
    contact: &RemoteImContact,
    work_state: RemoteImWorkState,
) -> Vec<String> {
    let mut busy_kinds = Vec::new();
    if work_state == RemoteImWorkState::Busy {
        busy_kinds.push("inspection".to_string());
    }
    if remote_im_contact_expert_is_replaying(state, contact) {
        busy_kinds.push("expertReply".to_string());
    }
    busy_kinds
}

fn remote_im_contact_dashboard_snapshot_inner(
    state: &AppState,
    contact_id: &str,
) -> Result<RemoteImContactDashboardSnapshot, String> {
    let contact_id = contact_id.trim();
    if contact_id.is_empty() {
        return Err("远程联系人仪表盘读取失败：联系人ID为空".to_string());
    }
    let contact = state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("远程联系人仪表盘读取失败：未找到联系人：{contact_id}"))?;
    let checkpoint = state_service_get_remote_im_contact_checkpoint(state, contact_id)?;
    let pacing = effective_remote_im_group_reply_pacing(state, &contact);
    let energy = remote_im_group_energy_at(checkpoint.as_ref(), &pacing, now_utc());
    let presence_runtime = lock_remote_im_contact_runtime_states(state)?
        .get(contact_id)
        .cloned()
        .unwrap_or_default();
    let presence = remote_im_contact_dashboard_presence_label(presence_runtime.presence_state);
    let checkpoint_revision = checkpoint.map(|item| item.atomic_revision).unwrap_or_default();
    let last_presence_at = presence_runtime.last_presence_at.clone();
    let busy_kinds = remote_im_contact_dashboard_busy_kinds(
        state,
        &contact,
        presence_runtime.work_state,
    );
    let notice = presence_runtime.notice.as_ref().map(|notice| {
        RemoteImContactDashboardNotice {
            level: notice.level.as_str().to_string(),
            text: notice.text.clone(),
            at: notice.at.clone(),
        }
    });
    let watermark = format!(
        "checkpoint:{checkpoint_revision}|presence:{presence}|at:{}|work:{:?}|busy:{}|pending:{}|notice:{}:{}",
        last_presence_at.as_deref().unwrap_or(""),
        presence_runtime.work_state,
        busy_kinds.join(","),
        presence_runtime.has_pending,
        notice.as_ref().map(|item| item.level.as_str()).unwrap_or(""),
        notice.as_ref().map(|item| item.text.as_str()).unwrap_or(""),
    );
    // 巡检排期：观察员正等着看群时，把剩余时间和这一轮的用途一并给前端。
    let inspection_key = remote_im_group_reply_state_key(state, contact_id);
    let (next_inspection_remaining_seconds, next_inspection_kind) = {
        let store = lock_remote_im_inspection_schedule_store();
        match store.next_inspection.get(&inspection_key) {
            Some(schedule) => {
                let remaining = schedule
                    .due_at
                    .saturating_duration_since(std::time::Instant::now())
                    .as_secs_f64();
                if remaining > 0.0 {
                    (
                        Some(remaining),
                        Some(match schedule.kind {
                            RemoteImGroupReplyTimerKind::Mention => "点名".to_string(),
                            RemoteImGroupReplyTimerKind::NonMention => "常规巡检".to_string(),
                        }),
                    )
                } else {
                    (None, None)
                }
            }
            None => (None, None),
        }
    };
    let maximum_energy = pacing.maximum_energy;
    let energy_percent = if maximum_energy > 0.0 {
        energy / maximum_energy * 100.0
    } else {
        0.0
    };
    Ok(RemoteImContactDashboardSnapshot {
        contact_id: contact_id.to_string(),
        energy,
        maximum_energy,
        energy_percent,
        energy_recovery_per_second: pacing.energy_recovery_per_second,
        presence: presence.to_string(),
        last_presence_at,
        watermark,
        updated_at: now_iso(),
        next_inspection_remaining_seconds,
        next_inspection_kind,
        busy_kinds,
        notice,
    })
}

/// 面板提示的唯一写入口：写入后立刻推一次快照，前端无需另开通道。
fn remote_im_set_contact_activity_notice(
    state: &AppState,
    contact_id: &str,
    level: RemoteImContactNoticeLevel,
    text: String,
) {
    let contact_id = contact_id.trim();
    let text = text.trim();
    if contact_id.is_empty() || text.is_empty() {
        return;
    }
    match lock_remote_im_contact_runtime_states(state) {
        Ok(mut runtime_states) => {
            let runtime = remote_im_contact_runtime_state_mut(&mut runtime_states, contact_id);
            runtime.notice = Some(RemoteImContactNotice {
                level,
                text: text.to_string(),
                at: now_iso(),
            });
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 失败 任务=写入联系人面板提示 联系人={contact_id} 原因={err}"
            ));
            return;
        }
    }
    remote_im_emit_contact_dashboard_snapshot(state, contact_id);
}

fn remote_im_clear_contact_activity_notice(state: &AppState, contact_id: &str) {
    let contact_id = contact_id.trim();
    if contact_id.is_empty() {
        return;
    }
    let removed = match lock_remote_im_contact_runtime_states(state) {
        Ok(mut runtime_states) => runtime_states
            .get_mut(contact_id)
            .and_then(|runtime| runtime.notice.take())
            .is_some(),
        Err(_) => false,
    };
    if removed {
        remote_im_emit_contact_dashboard_snapshot(state, contact_id);
    }
}

fn remote_im_emit_contact_dashboard_snapshot(state: &AppState, contact_id: &str) {
    let (has_subscription, web_client_ids) = remote_im_contact_dashboard_subscriptions()
        .lock()
        .map(|subscriptions| {
            let mut web_client_ids = Vec::new();
            for (window_label, subscribed_contact_id) in &subscriptions.contact_ids_by_window {
                if subscribed_contact_id != contact_id {
                    continue;
                }
                if let Some(client_id) = window_label.strip_prefix("web:") {
                    if !client_id.trim().is_empty() {
                        web_client_ids.push(client_id.trim().to_string());
                    }
                }
            }
            (
                subscriptions
                    .contact_ids_by_window
                    .values()
                    .any(|item| item == contact_id),
                web_client_ids,
            )
        })
        .unwrap_or((false, Vec::new()));
    if !has_subscription {
        return;
    }
    let snapshot = match remote_im_contact_dashboard_snapshot_inner(state, contact_id) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            runtime_log_debug(format!(
                "[远程IM] 跳过 任务=构建推送快照 原因={}",
                err
            ));
            return;
        }
    };
    for client_id in web_client_ids {
        let _ = ide_chat_emit_notification_to_client(
            &client_id,
            "remoteIm.dashboard.updated",
            serde_json::json!(snapshot),
        );
    }
    if let Ok(guard) = state.app_handle.lock() {
        if let Some(app_handle) = guard.as_ref() {
            // 远程 IM 仪表盘的唯一消费者在对话页侧栏
            window_event_routing::emit_to_audience(
                app_handle,
                REMOTE_IM_CONTACT_DASHBOARD_UPDATED_EVENT,
                snapshot,
            );
        }
    }
}

fn remote_im_start_contact_dashboard_push_worker(state: &AppState) {
    let should_start = match remote_im_contact_dashboard_subscriptions().lock() {
        Ok(mut subscriptions) => {
            if subscriptions.push_worker_running {
                false
            } else {
                subscriptions.push_worker_running = true;
                true
            }
        }
        Err(_) => false,
    };
    if !should_start {
        return;
    }
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(
                REMOTE_IM_CONTACT_DASHBOARD_PUSH_INTERVAL_SECONDS,
            ))
            .await;
            let contact_ids = match remote_im_contact_dashboard_subscriptions().lock() {
                Ok(mut subscriptions) => {
                    if subscriptions.contact_ids_by_window.is_empty() {
                        subscriptions.push_worker_running = false;
                        return;
                    }
                    subscriptions
                        .contact_ids_by_window
                        .values()
                        .cloned()
                        .collect::<std::collections::HashSet<_>>()
                }
                Err(_) => return,
            };
            for contact_id in contact_ids {
                remote_im_emit_contact_dashboard_snapshot(&state, &contact_id);
            }
        }
    });
}

#[tauri::command]
async fn remote_im_subscribe_contact_dashboard(
    input: RemoteImContactDashboardInput,
    state: State<'_, AppState>,
    window: tauri::Window,
) -> Result<RemoteImContactDashboardSnapshot, String> {
    let contact_id = input.contact_id.trim().to_string();
    let snapshot = remote_im_contact_dashboard_snapshot_inner(state.inner(), &contact_id)?;
    let window_label = window.label().to_string();
    {
        let mut subscriptions = remote_im_contact_dashboard_subscriptions()
            .lock()
            .map_err(|_| "远程联系人仪表盘订阅锁不可用".to_string())?;
        subscriptions
            .contact_ids_by_window
            .insert(window_label, contact_id);
    }
    remote_im_start_contact_dashboard_push_worker(state.inner());
    Ok(snapshot)
}

#[tauri::command]
async fn remote_im_sync_contact_dashboard(
    input: RemoteImContactDashboardInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContactDashboardSyncResult, String> {
    let snapshot = remote_im_contact_dashboard_snapshot_inner(state.inner(), &input.contact_id)?;
    let known = input.known_watermark.as_deref().unwrap_or("");
    Ok(RemoteImContactDashboardSyncResult {
        changed: known != snapshot.watermark,
        snapshot,
    })
}

#[tauri::command]
async fn remote_im_unsubscribe_contact_dashboard(
    input: RemoteImContactDashboardInput,
    window: tauri::Window,
) -> Result<(), String> {
    let contact_id = input.contact_id.trim();
    let window_label = window.label().to_string();
    let mut subscriptions = remote_im_contact_dashboard_subscriptions()
        .lock()
        .map_err(|_| "远程联系人仪表盘订阅锁不可用".to_string())?;
    if subscriptions
        .contact_ids_by_window
        .get(&window_label)
        .is_some_and(|current| current == contact_id)
    {
        subscriptions.contact_ids_by_window.remove(&window_label);
    }
    Ok(())
}

fn remote_im_subscribe_contact_dashboard_for_web(
    state: &AppState,
    params: serde_json::Value,
    client_id: &str,
) -> Result<serde_json::Value, String> {
    let input = serde_json::from_value::<RemoteImContactDashboardInput>(params)
        .map_err(|err| format!("解析远程联系人仪表盘订阅参数失败：{err}"))?;
    let contact_id = input.contact_id.trim().to_string();
    let snapshot = remote_im_contact_dashboard_snapshot_inner(state, &contact_id)?;
    let subscription_key = format!("web:{}", client_id.trim());
    if subscription_key != "web:" {
        let mut subscriptions = remote_im_contact_dashboard_subscriptions()
            .lock()
            .map_err(|_| "远程联系人仪表盘订阅锁不可用".to_string())?;
        subscriptions
            .contact_ids_by_window
            .insert(subscription_key, contact_id);
    }
    remote_im_start_contact_dashboard_push_worker(state);
    serde_json::to_value(snapshot).map_err(|err| format!("序列化远程联系人仪表盘快照失败：{err}"))
}

fn remote_im_sync_contact_dashboard_for_web(
    state: &AppState,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let input = serde_json::from_value::<RemoteImContactDashboardInput>(params)
        .map_err(|err| format!("解析远程联系人仪表盘同步参数失败：{err}"))?;
    let snapshot = remote_im_contact_dashboard_snapshot_inner(state, &input.contact_id)?;
    let known = input.known_watermark.as_deref().unwrap_or("");
    serde_json::to_value(RemoteImContactDashboardSyncResult {
        changed: known != snapshot.watermark,
        snapshot,
    })
    .map_err(|err| format!("序列化远程联系人仪表盘同步结果失败：{err}"))
}

fn remote_im_unsubscribe_contact_dashboard_for_web(
    params: serde_json::Value,
    client_id: &str,
) -> Result<serde_json::Value, String> {
    let input = serde_json::from_value::<RemoteImContactDashboardInput>(params)
        .map_err(|err| format!("解析远程联系人仪表盘取消订阅参数失败：{err}"))?;
    let subscription_key = format!("web:{}", client_id.trim());
    if let Ok(mut subscriptions) = remote_im_contact_dashboard_subscriptions().lock() {
        if subscriptions
            .contact_ids_by_window
            .get(&subscription_key)
            .is_some_and(|current| current == input.contact_id.trim())
        {
            subscriptions.contact_ids_by_window.remove(&subscription_key);
        }
    }
    Ok(serde_json::Value::Null)
}

#[derive(Clone)]
struct RemoteImContactBindingSnapshot {
    bound_agent_id: Option<String>,
    bound_conversation_id: Option<String>,
    route_mode: String,
}

fn remote_im_contact_binding_snapshot(
    contact: &RemoteImContact,
) -> RemoteImContactBindingSnapshot {
    RemoteImContactBindingSnapshot {
        bound_agent_id: contact.bound_agent_id.clone(),
        bound_conversation_id: contact.bound_conversation_id.clone(),
        route_mode: contact.route_mode.clone(),
    }
}

fn remote_im_contact_binding_matches(
    contact: &RemoteImContact,
    snapshot: &RemoteImContactBindingSnapshot,
) -> bool {
    contact.bound_agent_id == snapshot.bound_agent_id
        && contact.bound_conversation_id == snapshot.bound_conversation_id
        && contact.route_mode == snapshot.route_mode
}

fn remote_im_apply_contact_binding_snapshot(
    contact: &mut RemoteImContact,
    snapshot: &RemoteImContactBindingSnapshot,
) {
    contact.bound_agent_id = snapshot.bound_agent_id.clone();
    contact.bound_conversation_id = snapshot.bound_conversation_id.clone();
    contact.route_mode = snapshot.route_mode.clone();
}

fn remote_im_resolve_contact_session_target_atomic(
    state: &AppState,
    contact_id: &str,
    mut candidate: RemoteImContact,
) -> Result<(String, String, RemoteImContact), String> {
    for attempt in 0..4 {
        let baseline = remote_im_contact_binding_snapshot(&candidate);
        let runtime_snapshot = load_runtime_organization_snapshot(state)?;
        candidate.route_mode =
            remote_im_resolve_effective_route_mode(&runtime_snapshot.config, &candidate);
        let agent_id = remote_im_resolve_bound_agent(state, &candidate)?;
        candidate.bound_agent_id = Some(agent_id.clone());
        let route_resolved = remote_im_contact_binding_snapshot(&candidate);
        let route_commit = (|| -> Result<Result<RemoteImContact, RemoteImContact>, String> {
            let mut contact = state_service_get_remote_im_contact(state, contact_id)?
                .ok_or_else(|| format!("联系人不存在: {contact_id}"))?;
            if !remote_im_contact_binding_matches(&contact, &baseline) {
                return Ok(Err(contact));
            }
            remote_im_apply_contact_binding_snapshot(&mut contact, &route_resolved);
            state_service_upsert_remote_im_contact(state, &contact)?;
            Ok(Ok(contact))
        })()?;
        let committed = match route_commit {
            Ok(contact) => contact,
            Err(latest_contact) => {
                runtime_log_warn(format!(
                    "[远程IM] 联系人绑定并发变化，使用最新配置重新解析 尝试={}",
                    attempt + 1
                ));
                candidate = latest_contact;
                continue;
            }
        };
        let conversation_baseline = remote_im_contact_binding_snapshot(&committed);
        let mut resolved_contact = committed;
        let conversation_id = ensure_remote_im_contact_conversation_id(
            state,
            &mut resolved_contact,
        )?;
        let conversation_resolved = remote_im_contact_binding_snapshot(&resolved_contact);
        let conversation_commit = (|| -> Result<Result<RemoteImContact, RemoteImContact>, String> {
            let mut contact = state_service_get_remote_im_contact(state, contact_id)?
                .ok_or_else(|| format!("联系人不存在: {contact_id}"))?;
            if !remote_im_contact_binding_matches(&contact, &conversation_baseline) {
                return Ok(Err(contact));
            }
            remote_im_apply_contact_binding_snapshot(&mut contact, &conversation_resolved);
            state_service_upsert_remote_im_contact(state, &contact)?;
            Ok(Ok(contact))
        })()?;
        match conversation_commit {
            Ok(contact) => {
                if let Err(err) = sync_remote_im_contact_conversation_binding(
                    state,
                    &contact,
                    &conversation_id,
                ) {
                    runtime_log_warn(format!(
                        "[远程IM] 联系人路由已提交，会话绑定同步降级 原因={}",
                        err
                    ));
                }
                return Ok((agent_id, conversation_id, contact));
            }
            Err(latest_contact) => {
                runtime_log_warn(format!(
                    "[远程IM] 联系人会话绑定并发变化，使用最新配置重新解析 尝试={}",
                    attempt + 1
                ));
                candidate = latest_contact;
            }
        }
    }
    runtime_log_warn(format!(
        "[远程IM] 联系人绑定持续变化，本次按最新快照继续路由且不覆盖配置"
    ));
    let latest_contact = state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("联系人不存在: {contact_id}"))?;
    let mut fallback_contact = latest_contact;
    let (agent_id, conversation_id) = resolve_contact_session_target(
        state,
        &mut fallback_contact,
    )?;
    Ok((
        agent_id,
        conversation_id,
        fallback_contact,
    ))
}

/// 频道同步专用：按 (channel.id, "guild", guild_id) 确保联系人存在并绑定独立会话。
///
/// 只建联系人与独立会话，不写任何消息、也不改 allow_send / allow_receive 等开关：
/// 新建联系人沿用与入站建联系人一致的默认值（收发关闭、激活策略 never、last_message_at 为空）。
/// 返回 `(contact_id, conversation_id, created)`，`created` 标明本次是否新建了联系人。
pub(crate) fn remote_im_ensure_guild_contact_and_conversation(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    guild_id: &str,
    guild_name: &str,
) -> Result<(String, String, bool), String> {
    let guild_id = guild_id.trim();
    if guild_id.is_empty() {
        return Err("频道 guild_id 为空".to_string());
    }
    let guild_name = guild_name.trim();
    let _contact_guard = lock_contact_mutation()?;
    let mut created = false;
    let contact_id = match state_service_find_remote_im_contact_by_identity(
        state,
        &channel.id,
        "guild",
        guild_id,
    )? {
        Some(mut contact) => {
            if !guild_name.is_empty() && contact.remote_contact_name != guild_name {
                contact.remote_contact_name = guild_name.to_string();
                state_service_upsert_remote_im_contact(state, &contact)?;
            }
            contact.id
        }
        None => {
            created = true;
            // 走 serde 默认值而不是手写几十个字段：与落盘旧联系人反序列化得到的默认值同源。
            let contact: RemoteImContact = serde_json::from_value(serde_json::json!({
                "id": Uuid::new_v4().to_string(),
                "channelId": channel.id,
                "platform": &channel.platform,
                "remoteContactType": "guild",
                "remoteContactId": guild_id,
                "remoteContactName": guild_name,
                "routeMode": "dedicated_contact_conversation",
            }))
            .map_err(|err| format!("构造频道联系人失败: {err}"))?;
            state_service_upsert_remote_im_contact(state, &contact)?;
            contact.id
        }
    };
    let contact = state_service_get_remote_im_contact(state, &contact_id)?
        .ok_or_else(|| format!("联系人不存在: {contact_id}"))?;
    let (_, conversation_id, _) = remote_im_resolve_contact_session_target_atomic(
        state,
        &contact_id,
        contact,
    )?;
    Ok((contact_id, conversation_id, created))
}

fn remote_im_resolve_contact_session_target_fail_soft(
    state: &AppState,
    input: &RemoteImEnqueueInput,
    contact_id: &str,
    candidate: RemoteImContact,
) -> Option<(String, String, RemoteImContact)> {
    match remote_im_resolve_contact_session_target_atomic(
        state,
        contact_id,
        candidate.clone(),
    ) {
        Ok(resolved) => return Some(resolved),
        Err(err) => runtime_log_warn(format!(
            "[远程IM] 入站路由解析降级 原因={}",
            err
        )),
    }

    // QQ 必须先确认真实绑定，不能用输入中的会话或上次自动填入的人格降级。
    if candidate.platform == RemoteImPlatform::QqOfficial {
        return None;
    }
    let mut fallback_contact = candidate;
    let agent_id = fallback_contact
        .bound_agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let value = input.session.agent_id.trim();
            if value.is_empty() {
                None
            } else {
                Some(value)
            }
        })
        .unwrap_or(DEFAULT_AGENT_ID)
        .to_string();
    fallback_contact.bound_agent_id = Some(agent_id.clone());
    fallback_contact.route_mode = "dedicated_contact_conversation".to_string();
    let conversation_id = fallback_contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            conversation_service_v2()
                .create_remote_im_contact_conversation(
                    state,
                    &remote_im_contact_conversation_title(&fallback_contact),
                    &agent_id,
                    &remote_im_contact_conversation_key(&fallback_contact),
                )
                .map(|conversation| conversation.id)
                .map_err(|err| {
                    runtime_log_warn(format!(
                        "[远程IM] 入站专属会话创建降级 原因={}",
                        err
                    ));
                    err
                })
                .ok()
        })
        .or_else(|| {
            input
                .session
                .conversation_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        });
    let Some(conversation_id) = conversation_id else {
        runtime_log_warn(format!(
            "[远程IM] 跳过 任务=接收入站消息 原因=无法取得可用会话"
        ));
        return None;
    };
    fallback_contact.bound_conversation_id = Some(conversation_id.clone());
    if let Err(err) = (|| -> Result<(), String> {
        let Some(mut contact) = state_service_get_remote_im_contact(state, contact_id)? else {
            return Ok(());
        };
        if contact.bound_agent_id == fallback_contact.bound_agent_id {
            contact.bound_conversation_id = Some(conversation_id.clone());
            contact.route_mode = fallback_contact.route_mode.clone();
            state_service_upsert_remote_im_contact(state, &contact)?;
        }
        Ok(())
    })() {
        runtime_log_warn(format!(
            "[远程IM] 入站降级路由继续执行，联系人会话绑定未落盘 原因={}",
            err
        ));
    }
    Some((
        agent_id,
        conversation_id,
        fallback_contact,
    ))
}

#[tauri::command]
async fn remote_im_list_contacts(
    state: State<'_, AppState>,
) -> Result<Vec<RemoteImContact>, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_list_contacts", move || {
        remote_im_list_contacts_inner(&app_state)
    })
    .await
}

/// 联系人处理模型存在哪：模型挂在联系人的会话上（会话 preferred_api_config_id），
/// 联系人自身不存模型。这里只做只读解析——会话被删/归档时 conversation_exists=false，
/// 前端据此禁用模型选择器，绝不顺手重建会话。
fn remote_im_get_contact_conversation_model_inner(
    state: &AppState,
    input: RemoteImContactConversationModelInput,
) -> Result<RemoteImContactConversationModelOutput, String> {
    let contact_id = input.contact_id.trim();
    if contact_id.is_empty() {
        return Err("contact_id 为必填项。".to_string());
    }
    let empty_output = RemoteImContactConversationModelOutput {
        conversation_id: None,
        conversation_exists: false,
        preferred_api_config_id: None,
    };
    // 这个命令名为读、实为写：会补会话 id 并把联系人 upsert 回去。
    let _contact_guard = lock_contact_mutation()?;
    let Some(mut contact) = state_service_get_remote_im_contact(state, contact_id)? else {
        return Ok(empty_output);
    };
    let conversation_id = ensure_remote_im_contact_conversation_id(state, &mut contact)?;
    let _ = state_service_upsert_remote_im_contact(state, &contact);

    let raw_model = conversation_service_v2()
        .get_conversation_meta(state, &conversation_id)
        .ok()
        .and_then(|conversation_meta| conversation_meta.preferred_api_config_id)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let config = state_read_config_cached(state)?;
    // 会话模型丢失时按统一兜底链补齐：自身 → 父链 → 主会话 → 专家模型 → 第一个可用聊天文本模型。
    // 写回的永远是具体模型 id，不再把专家模型当成会话自己的模型。
    let preferred_api_config_id =
        resolve_effective_conversation_model(state, &config, &conversation_id);
    if raw_model != preferred_api_config_id {
        let _ = conversation_service_v2().set_preferred_api_config_id(
            state,
            &conversation_id,
            preferred_api_config_id.clone(),
        );
    }
    Ok(RemoteImContactConversationModelOutput {
        conversation_id: Some(conversation_id),
        conversation_exists: true,
        preferred_api_config_id,
    })
}

#[tauri::command]
async fn remote_im_get_contact_conversation_model(
    input: RemoteImContactConversationModelInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContactConversationModelOutput, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_get_contact_conversation_model", move || {
        remote_im_get_contact_conversation_model_inner(&app_state, input)
    })
    .await
}

#[tauri::command]
fn remote_im_get_default_group_response_guidance() -> String {
    default_remote_im_contact_response_guidance()
}

// QQ 的接管、授权和人格只由场景设置写入；工作区和备注仍走原命令。
fn remote_im_mutate_legacy_settings<T>(
    state: &AppState,
    contact_id: &str,
    mutate: impl FnOnce(&mut RemoteImContact) -> Result<T, String>,
) -> Result<T, String> {
    remote_im_mutate_contact(state, contact_id, |contact| {
        if contact.platform == RemoteImPlatform::QqOfficial {
            return Err("请在对应的 QQ 场景中修改接管设置".into());
        }
        mutate(contact)
    })
}

fn remote_im_update_contact_allow_send_inner(
    state: &AppState,
    input: RemoteImContactAllowSendUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        contact.allow_send = input.allow_send;
        contact.allow_receive = input.allow_send;
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_allow_send(
    input: RemoteImContactAllowSendUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_allow_send", move || {
        remote_im_update_contact_allow_send_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_allow_send_files_inner(
    state: &AppState,
    input: RemoteImContactAllowSendFilesUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        contact.allow_send_files = input.allow_send_files;
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_allow_send_files(
    input: RemoteImContactAllowSendFilesUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_allow_send_files", move || {
        remote_im_update_contact_allow_send_files_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_blocked_message_prefixes_inner(
    state: &AppState,
    input: RemoteImContactBlockedMessagePrefixesUpdateInput,
) -> Result<RemoteImContact, String> {
    let _ = input.blocked_message_prefixes;
    runtime_log_info(format!(
        "[远程IM] 已忽略旧联系人消息头过滤保存，请改用渠道统一行为设置"
    ));
    remote_im_get_contact_by_id(state, &input.contact_id)
}

#[tauri::command]
async fn remote_im_update_contact_blocked_message_prefixes(
    input: RemoteImContactBlockedMessagePrefixesUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_blocked_message_prefixes", move || {
        remote_im_update_contact_blocked_message_prefixes_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_behavior_inner(
    state: &AppState,
    input: RemoteImContactBehaviorUpdateInput,
) -> Result<RemoteImContact, String> {
    let contact_id = input.contact_id;
    runtime_log_info(format!(
        "[远程IM] 已忽略旧联系人行为保存，请改用渠道统一行为设置"
    ));
    remote_im_get_contact_by_id(state, &contact_id)
}

#[tauri::command]
async fn remote_im_update_contact_behavior(
    input: RemoteImContactBehaviorUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_behavior", move || {
        remote_im_update_contact_behavior_inner(&app_state, input)
    })
    .await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImChannelBehaviorReconfigureResult {
    reconfigured_contacts: usize,
    skipped_contacts: usize,
}

fn remote_im_reconfigure_channel_behavior_inner(
    state: &AppState,
    channel_id: &str,
) -> RemoteImChannelBehaviorReconfigureResult {
    let channel_id = channel_id.trim();
    if channel_id.is_empty() {
        runtime_log_warn("[远程IM] 渠道行为重排跳过 原因=渠道ID为空".to_string());
        return RemoteImChannelBehaviorReconfigureResult {
            reconfigured_contacts: 0,
            skipped_contacts: 0,
        };
    }
    // 重排会逐个改联系人记录，与单条写命令抢同一批行，必须走同一把门闩。
    let _contact_guard = match lock_contact_mutation() {
        Ok(guard) => guard,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 渠道行为重排跳过 原因=联系人写锁不可用 {err}"
            ));
            return RemoteImChannelBehaviorReconfigureResult {
                reconfigured_contacts: 0,
                skipped_contacts: 0,
            };
        }
    };
    let contacts = match state_service_list_remote_im_contacts(state, Some(channel_id)) {
        Ok(contacts) => contacts,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 渠道行为已保存，但联系人快照读取失败，跳过本次重排并保持业务继续 渠道={} 原因={}",
                channel_id, err
            ));
            return RemoteImChannelBehaviorReconfigureResult {
                reconfigured_contacts: 0,
                skipped_contacts: 0,
            };
        }
    };
    let mut reconfigured_contacts = 0usize;
    let mut skipped_contacts = 0usize;
    for contact in contacts.iter().filter(|contact| {
        contact.remote_contact_type
            .trim()
            .eq_ignore_ascii_case("group")
    }) {
        match remote_im_group_reply_reconfigure_contact(state, contact) {
            Ok(()) => reconfigured_contacts = reconfigured_contacts.saturating_add(1),
            Err(err) => {
                skipped_contacts = skipped_contacts.saturating_add(1);
                runtime_log_warn(format!(
                    "[远程IM] 渠道行为保存后单联系人重排降级 渠道={} 原因={}",
                    channel_id, err
                ));
            }
        }
    }
    runtime_log_info(format!(
        "[远程IM] 渠道行为重排完成 渠道={} 重排联系人={} 跳过联系人={}",
        channel_id, reconfigured_contacts, skipped_contacts
    ));
    RemoteImChannelBehaviorReconfigureResult {
        reconfigured_contacts,
        skipped_contacts,
    }
}

#[tauri::command]
async fn remote_im_reconfigure_channel_behavior(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<RemoteImChannelBehaviorReconfigureResult, String> {
    let app_state = state.inner().clone();
    // 原命令永不失败：任务异常时也返回零，不把内部错误抛给界面。
    // 外层 Result 是 Tauri 的硬性要求（带 State 引用的 async 命令必须返回 Result），
    // 不是这层要表达什么错误分类：Err 分支永远不会走到，去掉它会让 tauri 直接拒绝编译。
    match offload_blocking("remote_im_reconfigure_channel_behavior", move || {
        Ok(remote_im_reconfigure_channel_behavior_inner(
            &app_state,
            &channel_id,
        ))
    })
    .await
    {
        Ok(result) => Ok(result),
        Err(err) => {
            runtime_log_warn(format!("[远程IM] 渠道行为重排任务异常 原因={err}"));
            Ok(RemoteImChannelBehaviorReconfigureResult {
                reconfigured_contacts: 0,
                skipped_contacts: 0,
            })
        }
    }
}

fn remote_im_patch_contact_settings_inner(
    state: &AppState,
    input: RemoteImContactSettingsPatchInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    let runtime_snapshot = match load_runtime_organization_snapshot(state) {
        Ok(snapshot) => Some(snapshot),
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 联系人完整设置读取组织配置失败，本次保存用户输入并延后校验 原因={}",
                err
            ));
            None
        }
    };
    let next_agent_id = input
        .agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let next_agent = if let Some(agent_id) = next_agent_id.as_deref() {
        if runtime_snapshot.is_some() {
            Some(resolve_contact_agent_id(state, Some(agent_id))?)
        } else {
            Some(agent_id.to_string())
        }
    } else {
        None
    };
    let output = remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        let is_private = remote_im_contact_is_private(contact);
        contact.bound_agent_id = next_agent.clone();
        contact.route_mode = runtime_snapshot
            .as_ref()
            .map(|snapshot| remote_im_resolve_effective_route_mode(&snapshot.config, contact))
            .unwrap_or_else(|| "dedicated_contact_conversation".to_string());
        contact.processing_mode = normalize_contact_processing_mode(&input.processing_mode);
        if is_private {
            contact.activation_mode = "always".to_string();
            contact.activation_keywords.clear();
            contact.response_strategy = "always_reply".to_string();
        } else {
            contact.activation_mode = normalize_contact_activation_mode(&input.activation_mode);
            contact.activation_keywords =
                normalize_contact_activation_keywords(&input.activation_keywords);
            contact.response_strategy =
                normalize_contact_response_strategy(&input.response_strategy);
        }
        let communication_enabled = input.allow_receive || input.allow_send;
        contact.allow_receive = communication_enabled;
        contact.allow_send = communication_enabled;
        contact.allow_send_files = input.allow_send_files;
        Ok(contact.clone())
    })?;

    if let Some(conversation_id) = output
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let resolved_agent = runtime_snapshot.as_ref().map_or_else(
            || {
                Err(
                    "组织配置暂时不可读，已保存联系人设置并延后同步会话路由"
                        .to_string(),
                )
            },
            |_snapshot| resolve_contact_agent_id(state, output.bound_agent_id.as_deref()),
        );
        match resolved_agent {
            Ok(_agent_id) => {
                if let Err(err) = sync_remote_im_contact_conversation_binding(
                    state,
                    &output,
                    conversation_id,
                ) {
                    runtime_log_warn(format!(
                        "[远程IM] 联系人设置已保存，会话绑定同步降级 原因={}",
                        err
                    ));
                }
            }
            Err(err) => runtime_log_warn(format!(
                "[远程IM] 联系人设置已保存，会话路由解析降级 原因={}",
                err
            )),
        }
    }
    Ok(output)
}

#[tauri::command]
async fn remote_im_patch_contact_settings(
    input: RemoteImContactSettingsPatchInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_patch_contact_settings", move || {
        remote_im_patch_contact_settings_inner(&app_state, input)
    })
    .await
}

// ==================== 联系人自定义分组 ====================

const REMOTE_IM_CONTACT_GROUP_NAME_MAX_CHARS: usize = 20;

fn normalize_remote_im_contact_group_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("分组名不能为空".to_string());
    }
    if name.chars().count() > REMOTE_IM_CONTACT_GROUP_NAME_MAX_CHARS {
        return Err(format!(
            "分组名最多 {} 个字",
            REMOTE_IM_CONTACT_GROUP_NAME_MAX_CHARS
        ));
    }
    Ok(name.to_string())
}

/// 去重并剔除空白项；全空时拒绝，避免把空 id 带进事务。
fn normalize_remote_im_contact_ids(raw: &[String]) -> Result<Vec<String>, String> {
    let mut contact_ids: Vec<String> = Vec::new();
    for item in raw {
        let id = item.trim();
        if id.is_empty() {
            continue;
        }
        if !contact_ids.iter().any(|existing| existing == id) {
            contact_ids.push(id.to_string());
        }
    }
    if contact_ids.is_empty() {
        return Err("contactIds 不能为空".to_string());
    }
    Ok(contact_ids)
}

fn remote_im_list_contact_groups_inner(
    state: &AppState,
    channel_id: &str,
) -> Result<Vec<RemoteImContactGroup>, String> {
    let channel_id = channel_id.trim();
    if channel_id.is_empty() {
        return Err("channelId 不能为空".to_string());
    }
    state_service_list_remote_im_contact_groups(state, channel_id)
}

#[tauri::command]
async fn remote_im_list_contact_groups(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<RemoteImContactGroup>, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_list_contact_groups", move || {
        remote_im_list_contact_groups_inner(&app_state, &channel_id)
    })
    .await
}

fn remote_im_create_contact_group_inner(
    state: &AppState,
    input: RemoteImContactGroupCreateInput,
) -> Result<RemoteImContactGroup, String> {
    let _contact_guard = lock_contact_mutation()?;
    let channel_id = input.channel_id.trim();
    if channel_id.is_empty() {
        return Err("channelId 不能为空".to_string());
    }
    let name = normalize_remote_im_contact_group_name(&input.name)?;
    if state_service_remote_im_contact_group_name_exists(state, channel_id, &name, None)? {
        return Err(format!("分组名已存在：{name}"));
    }
    let now = now_iso();
    let group = RemoteImContactGroup {
        id: Uuid::new_v4().to_string(),
        channel_id: channel_id.to_string(),
        name: name.clone(),
        sort_order: state_service_next_remote_im_contact_group_sort_order(state, channel_id)?,
        created_at: now.clone(),
        updated_at: now,
    };
    state_service_upsert_remote_im_contact_group(state, &group)?;
    runtime_log_info(format!(
        "[远程IM] 联系人分组创建完成 渠道={channel_id} 群={} 名称={name}",
        group.id
    ));
    Ok(group)
}

#[tauri::command]
async fn remote_im_create_contact_group(
    input: RemoteImContactGroupCreateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContactGroup, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_create_contact_group", move || {
        remote_im_create_contact_group_inner(&app_state, input)
    })
    .await
}

fn remote_im_rename_contact_group_inner(
    state: &AppState,
    input: RemoteImContactGroupRenameInput,
) -> Result<(), String> {
    let _contact_guard = lock_contact_mutation()?;
    let group_id = input.group_id.trim();
    if group_id.is_empty() {
        return Err("groupId 不能为空".to_string());
    }
    let name = normalize_remote_im_contact_group_name(&input.name)?;
    let channel_id = state_service_remote_im_contact_group_channel_id(state, group_id)?
        .ok_or_else(|| "联系人分组不存在".to_string())?;
    if state_service_remote_im_contact_group_name_exists(state, &channel_id, &name, Some(group_id))? {
        return Err(format!("分组名已存在：{name}"));
    }
    if !state_service_rename_remote_im_contact_group(state, group_id, &name, &now_iso())? {
        return Err("联系人分组不存在".to_string());
    }
    runtime_log_info(format!(
        "[远程IM] 联系人分组重命名完成 群={group_id} 名称={name}"
    ));
    Ok(())
}

#[tauri::command]
async fn remote_im_rename_contact_group(
    input: RemoteImContactGroupRenameInput,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_rename_contact_group", move || {
        remote_im_rename_contact_group_inner(&app_state, input)
    })
    .await
}

fn remote_im_delete_contact_group_inner(
    state: &AppState,
    input: RemoteImContactGroupDeleteInput,
) -> Result<RemoteImContactGroupDeleteResult, String> {
    let _contact_guard = lock_contact_mutation()?;
    let group_id = input.group_id.trim();
    if group_id.is_empty() {
        return Err("groupId 不能为空".to_string());
    }
    if state_service_remote_im_contact_group_channel_id(state, group_id)?.is_none() {
        return Err("联系人分组不存在".to_string());
    }
    let detached_contact_count = state_service_delete_remote_im_contact_group(state, group_id)?;
    runtime_log_info(format!(
        "[远程IM] 联系人分组删除完成 群={group_id} 回落未分组联系人={detached_contact_count}"
    ));
    Ok(RemoteImContactGroupDeleteResult {
        detached_contact_count,
    })
}

#[tauri::command]
async fn remote_im_delete_contact_group(
    input: RemoteImContactGroupDeleteInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContactGroupDeleteResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_delete_contact_group", move || {
        remote_im_delete_contact_group_inner(&app_state, input)
    })
    .await
}

fn remote_im_set_contact_group_inner(
    state: &AppState,
    input: RemoteImSetContactGroupInput,
) -> Result<RemoteImSetContactGroupResult, String> {
    let _contact_guard = lock_contact_mutation()?;
    let channel_id = input.channel_id.trim();
    if channel_id.is_empty() {
        return Err("channelId 不能为空".to_string());
    }
    let contact_ids = normalize_remote_im_contact_ids(&input.contact_ids)?;
    let group_id = input
        .group_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(group_id) = group_id {
        let group_channel_id = state_service_remote_im_contact_group_channel_id(state, group_id)?
            .ok_or_else(|| "联系人分组不存在".to_string())?;
        if group_channel_id != channel_id {
            return Err("联系人分组不属于该渠道".to_string());
        }
    }
    let moved_contact_count =
        state_service_set_remote_im_contacts_group(state, channel_id, &contact_ids, group_id)?;
    runtime_log_info(format!(
        "[远程IM] 联系人分组移动完成 渠道={channel_id} 群={} 联系人数量={moved_contact_count}",
        group_id.unwrap_or("")
    ));
    Ok(RemoteImSetContactGroupResult {
        moved_contact_count,
    })
}

#[tauri::command]
async fn remote_im_set_contact_group(
    input: RemoteImSetContactGroupInput,
    state: State<'_, AppState>,
) -> Result<RemoteImSetContactGroupResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_set_contact_group", move || {
        remote_im_set_contact_group_inner(&app_state, input)
    })
    .await
}

// ==================== 联系人批量设置 ====================

fn remote_im_batch_patch_contact_settings_inner(
    state: &AppState,
    input: RemoteImBatchContactSettingsInput,
) -> Result<RemoteImBatchContactSettingsResult, String> {
    if input.agent_id.is_none()
        && input.processing_mode.is_none()
        && input.activation_mode.is_none()
        && input.activation_keywords.is_none()
        && input.response_strategy.is_none()
        && input.allow_communication.is_none()
        && input.allow_send_files.is_none()
        && input.workspace_access.is_none()
    {
        return Err("批量设置至少要包含一项变更".to_string());
    }
    let contact_ids = normalize_remote_im_contact_ids(&input.contact_ids)?;
    let _contact_guard = lock_contact_mutation()?;
    let runtime_snapshot = match load_runtime_organization_snapshot(state) {
        Ok(snapshot) => Some(snapshot),
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 联系人批量设置读取组织配置失败，本次按输入保存并延后校验 原因={err}"
            ));
            None
        }
    };
    let next_agent = match input
        .agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(agent_id) if runtime_snapshot.is_some() => {
            Some(resolve_contact_agent_id(state, Some(agent_id))?)
        }
        Some(agent_id) => Some(agent_id.to_string()),
        None => None,
    };
    let next_processing_mode = input
        .processing_mode
        .as_deref()
        .map(normalize_contact_processing_mode);
    let next_activation_mode = input
        .activation_mode
        .as_deref()
        .map(normalize_contact_activation_mode);
    let next_activation_keywords = input
        .activation_keywords
        .as_ref()
        .map(|keywords| normalize_contact_activation_keywords(keywords));
    let next_response_strategy = input
        .response_strategy
        .as_deref()
        .map(normalize_contact_response_strategy);
    let next_workspace_access = input
        .workspace_access
        .as_deref()
        .map(normalize_shell_workspace_access_text);

    let mut contacts = Vec::with_capacity(contact_ids.len());
    let mut updated_workspace_contact_count = 0usize;
    let targets = contact_ids.iter().map(|id| remote_im_get_contact_by_id(state, id))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(qq) = targets.iter().find(|c| c.platform == RemoteImPlatform::QqOfficial) {
        if targets.iter().any(|c| c.channel_id != qq.channel_id || c.platform != qq.platform
            || c.remote_contact_type != qq.remote_contact_type) {
            return Err("不能跨机器人或跨场景批量修改 QQ 设置".into());
        }
        if input.agent_id.is_some() || input.allow_communication.is_some() || input.allow_send_files.is_some()
            || input.activation_mode.is_some() || input.activation_keywords.is_some() || input.response_strategy.is_some() {
            return Err("请在对应的 QQ 场景中修改接管设置".into());
        }
    }
    for mut contact in targets {
        let is_private = remote_im_contact_is_private(&contact);
        if input.agent_id.is_some() {
            contact.bound_agent_id = next_agent.clone();
            contact.route_mode = runtime_snapshot
                .as_ref()
                .map(|snapshot| remote_im_resolve_effective_route_mode(&snapshot.config, &contact))
                .unwrap_or_else(|| "dedicated_contact_conversation".to_string());
        }
        if let Some(mode) = &next_processing_mode {
            contact.processing_mode = mode.clone();
        }
        if input.activation_mode.is_some()
            || input.activation_keywords.is_some()
            || input.response_strategy.is_some()
        {
            // 私有联系人恒为始终入场 + 始终回复，与单联系人设置保持同一口径
            if is_private {
                contact.activation_mode = "always".to_string();
                contact.activation_keywords.clear();
                contact.response_strategy = "always_reply".to_string();
            } else {
                if let Some(mode) = &next_activation_mode {
                    contact.activation_mode = mode.clone();
                }
                if let Some(keywords) = &next_activation_keywords {
                    contact.activation_keywords = keywords.clone();
                }
                if let Some(strategy) = &next_response_strategy {
                    contact.response_strategy = strategy.clone();
                }
            }
        }
        if let Some(enabled) = input.allow_communication {
            contact.allow_receive = enabled;
            contact.allow_send = enabled;
        }
        if let Some(allow_send_files) = input.allow_send_files {
            contact.allow_send_files = allow_send_files;
        }
        if let Some(access) = &next_workspace_access {
            match remote_im_apply_contact_workspace_access(state, &contact, access) {
                Ok(true) => {
                    updated_workspace_contact_count =
                        updated_workspace_contact_count.saturating_add(1);
                }
                Ok(false) => {}
                Err(err) => runtime_log_warn(format!(
                    "[远程IM] 联系人批量设置工作区权限降级 联系人={} 原因={err}",
                    contact.id
                )),
            }
        }
        contacts.push(contact);
    }

    state_service_upsert_remote_im_contacts(state, &contacts)?;

    // 会话侧绑定同步与单联系人设置一致：失败只降级记录，不回滚已保存的联系人字段
    for contact in &contacts {
        let conversation_id = contact
            .bound_conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let Some(conversation_id) = conversation_id else {
            continue;
        };
        if let Err(err) = sync_remote_im_contact_conversation_binding(state, contact, conversation_id) {
            runtime_log_warn(format!(
                "[远程IM] 联系人批量设置已保存，会话绑定同步降级 原因={err}"
            ));
        }
    }

    runtime_log_info(format!(
        "[远程IM] 联系人批量设置完成 联系人数量={} 工作区变更联系人={updated_workspace_contact_count}",
        contacts.len()
    ));
    Ok(RemoteImBatchContactSettingsResult {
        updated_contact_ids: contacts.iter().map(|contact| contact.id.clone()).collect(),
        updated_workspace_contact_count,
    })
}

#[tauri::command]
async fn remote_im_batch_patch_contact_settings(
    input: RemoteImBatchContactSettingsInput,
    state: State<'_, AppState>,
) -> Result<RemoteImBatchContactSettingsResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_batch_patch_contact_settings", move || {
        remote_im_batch_patch_contact_settings_inner(&app_state, input)
    })
    .await
}

/// 单条开关：原来直接写在命令体里，迁出主线程后要有个能在 blocking 线程跑的内核。
fn remote_im_update_contact_allow_receive_inner(
    state: &AppState,
    input: RemoteImContactAllowReceiveUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        contact.allow_receive = input.allow_receive;
        contact.allow_send = input.allow_receive;
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_allow_receive(
    input: RemoteImContactAllowReceiveUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_allow_receive", move || {
        remote_im_update_contact_allow_receive_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_activation_inner(
    state: &AppState,
    input: RemoteImContactActivationUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        contact.activation_mode = normalize_contact_activation_mode(&input.activation_mode);
        contact.activation_keywords =
            normalize_contact_activation_keywords(&input.activation_keywords);
        if remote_im_contact_is_private(contact) {
            contact.response_strategy = "always_reply".to_string();
        } else {
            contact.response_strategy =
                normalize_contact_response_strategy(&input.response_strategy);
        }
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_activation(
    input: RemoteImContactActivationUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_activation", move || {
        remote_im_update_contact_activation_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_remark_inner(
    state: &AppState,
    input: RemoteImContactRemarkUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_contact(state, &input.contact_id, |contact| {
        contact.remark_name = input.remark_name.trim().to_string();
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_remark(
    input: RemoteImContactRemarkUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_remark", move || {
        remote_im_update_contact_remark_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_route_mode_inner(
    state: &AppState,
    input: RemoteImContactRouteModeUpdateInput,
) -> Result<RemoteImContact, String> {
    // 读配置要放在取锁之前：配置侧与联系人侧是两把锁，别在持联系人锁时去等配置。
    let config = state_read_config_cached(state)?;
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        let requested_mode = normalize_contact_route_mode(&input.route_mode);
        let final_mode = remote_im_resolve_effective_route_mode(&config, contact);
        if requested_mode != final_mode {
            runtime_log_info(format!(
                "[远程IM] 联系人路由模式已被约束修正 请求={} 最终={}",
                requested_mode, final_mode
            ));
        }
        contact.route_mode = final_mode;
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_route_mode(
    input: RemoteImContactRouteModeUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_route_mode", move || {
        remote_im_update_contact_route_mode_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_agent_binding_inner(
    state: &AppState,
    input: RemoteImContactAgentBindingUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    let runtime_snapshot = match load_runtime_organization_snapshot(state) {
        Ok(snapshot) => Some(snapshot),
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 更新联系人处理人格时组织配置读取失败，本次保存原始绑定并延后校验 原因={}",
                err
            ));
            None
        }
    };
    let next_agent_id = input
        .agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let next_agent = if let Some(agent_id) = next_agent_id.as_deref() {
        if runtime_snapshot.is_some() {
            Some(resolve_contact_agent_id(state, Some(agent_id))?)
        } else {
            Some(agent_id.to_string())
        }
    } else {
        None
    };
    let output = remote_im_mutate_legacy_settings(state, &input.contact_id, |contact| {
        contact.bound_agent_id = next_agent.clone();
        contact.route_mode = runtime_snapshot
            .as_ref()
            .map(|snapshot| remote_im_resolve_effective_route_mode(&snapshot.config, contact))
            .unwrap_or_else(|| "dedicated_contact_conversation".to_string());
        Ok(contact.clone())
    })?;
    let resolved = match remote_im_resolve_contact_session_target_atomic(
        state,
        &input.contact_id,
        output.clone(),
    ) {
        Ok((_, _, resolved)) => resolved,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 联系人处理人格已保存，会话绑定修复降级 原因={}",
                err
            ));
            return Ok(output);
        }
    };
    runtime_log_info("[远程IM] 完成 任务=更新联系人处理人格".to_string());
    Ok(resolved)
}

#[tauri::command]
async fn remote_im_update_contact_agent_binding(
    input: RemoteImContactAgentBindingUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_agent_binding", move || {
        remote_im_update_contact_agent_binding_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_processing_mode_inner(
    state: &AppState,
    input: RemoteImContactProcessingModeUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    remote_im_mutate_contact(state, &input.contact_id, |contact| {
        contact.processing_mode = normalize_contact_processing_mode(&input.processing_mode);
        Ok(contact.clone())
    })
}

#[tauri::command]
async fn remote_im_update_contact_processing_mode(
    input: RemoteImContactProcessingModeUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_processing_mode", move || {
        remote_im_update_contact_processing_mode_inner(&app_state, input)
    })
    .await
}

fn remote_im_update_contact_workspace_inner(
    state: &AppState,
    input: RemoteImContactWorkspaceUpdateInput,
) -> Result<RemoteImContact, String> {
    let _contact_guard = lock_contact_mutation()?;
    let contact = remote_im_get_contact_by_id(state, &input.contact_id)?;
    remote_im_write_contact_conversation_workspaces(state, &contact, input.shell_workspaces)?;
    let mut output = contact;
    remote_im_hydrate_contact_workspaces_from_conversation(state, &mut output);
    Ok(output)
}

#[tauri::command]
async fn remote_im_update_contact_workspace(
    input: RemoteImContactWorkspaceUpdateInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContact, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_update_contact_workspace", move || {
        remote_im_update_contact_workspace_inner(&app_state, input)
    })
    .await
}

#[tauri::command]
async fn remote_im_list_contact_conversations(
    state: State<'_, AppState>,
) -> Result<Vec<RemoteImContactConversationSummary>, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_list_contact_conversations", move || {
        let started_at = std::time::Instant::now();
        runtime_log_debug("[远程IM] 联系人会话列表开始".to_string());
        let items =
            conversation_service_v2().list_remote_im_contact_conversations(&app_state)?;
        runtime_log_debug(format!(
            "[远程IM] 联系人会话列表完成 联系人数量={} 耗时={}ms",
            items.len(),
            started_at.elapsed().as_millis()
        ));
        Ok(items)
    })
    .await
}

#[tauri::command]
async fn remote_im_get_contact_conversation_messages(
    input: RemoteImContactConversationMessagesInput,
    state: State<'_, AppState>,
) -> Result<Vec<ChatMessage>, String> {
    let contact_id = input.contact_id.trim().to_string();
    if contact_id.is_empty() {
        return Err("contact_id 为必填项。".to_string());
    }
    let app_state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        let started_at = std::time::Instant::now();
        runtime_log_debug(format!(
            "[远程IM] 联系人会话读取开始"
        ));
        let messages = conversation_service_v2()
            .get_remote_im_contact_conversation_messages(&app_state, &contact_id)?;
        runtime_log_debug(format!(
            "[远程IM] 联系人会话读取完成 消息数量={} 耗时={}ms",
            messages.len(),
            started_at.elapsed().as_millis()
        ));
        Ok(messages)
    })
    .await
    .map_err(|err| format!("读取远程 IM 联系人会话消息任务异常：{err}"))?
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RemoteImMessageTrack {
    #[default]
    Conversation,
    History,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactConversationBlockPageInput {
    contact_id: String,
    #[serde(default)]
    block_id: Option<u32>,
    #[serde(default)]
    track: RemoteImMessageTrack,
    #[serde(default)]
    anchor_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactConversationBlockSummaryOutput {
    block_id: u32,
    message_count: usize,
    first_message_id: String,
    last_message_id: String,
    first_created_at: Option<String>,
    last_created_at: Option<String>,
    is_latest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteImContactConversationBlockPageOutput {
    blocks: Vec<RemoteImContactConversationBlockSummaryOutput>,
    selected_block_id: u32,
    messages: Vec<ChatMessage>,
    has_prev_block: bool,
    has_next_block: bool,
}

#[tauri::command]
async fn remote_im_get_contact_conversation_block_page(
    input: RemoteImContactConversationBlockPageInput,
    state: State<'_, AppState>,
) -> Result<RemoteImContactConversationBlockPageOutput, String> {
    let app_state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        remote_im_get_contact_conversation_block_page_inner(input, &app_state)
    })
    .await
    .map_err(|err| format!("读取远程 IM 联系人会话块分页任务异常：{err}"))?
}

fn remote_im_get_contact_conversation_block_page_inner(
    input: RemoteImContactConversationBlockPageInput,
    state: &AppState,
) -> Result<RemoteImContactConversationBlockPageOutput, String> {
    let contact_id = input.contact_id.trim();
    if contact_id.is_empty() {
        return Err("contact_id 为必填项。".to_string());
    }
    let started_at = std::time::Instant::now();
    runtime_log_debug(format!(
        "[远程IM] 联系人会话块分页开始 请求块={}",
        input.block_id
            .map(|value| value.to_string())
            .unwrap_or_else(|| "latest".to_string())
    ));
    let page = conversation_service_v2().get_remote_im_contact_conversation_block_page(
        state,
        contact_id,
        input.track,
        input.block_id,
        input.anchor_message_id.as_deref().map(str::trim).filter(|id| !id.is_empty()),
    )?;
    runtime_log_debug(format!(
        "[远程IM] 联系人会话块分页完成 选中块={} 消息数量={} 耗时={}ms",
        page.selected_block_id,
        page.messages.len(),
        started_at.elapsed().as_millis()
    ));
    Ok(RemoteImContactConversationBlockPageOutput {
        blocks: page
            .blocks
            .into_iter()
            .map(|item| RemoteImContactConversationBlockSummaryOutput {
                block_id: item.block_id,
                message_count: item.message_count,
                first_message_id: item.first_message_id,
                last_message_id: item.last_message_id,
                first_created_at: item.first_created_at,
                last_created_at: item.last_created_at,
                is_latest: item.is_latest,
            })
            .collect(),
        selected_block_id: page.selected_block_id,
        messages: page.messages,
        has_prev_block: page.has_prev_block,
        has_next_block: page.has_next_block,
    })
}

fn remote_im_delete_contact_inner(
    state: &AppState,
    input: RemoteImContactDeleteInput,
) -> Result<bool, String> {
    let contact_id = input.contact_id.trim();
    if contact_id.is_empty() {
        return Err("contact_id 为必填项。".to_string());
    }
    let _contact_guard = lock_contact_mutation()?;
    let removed = state_service_remove_remote_im_contact(state, contact_id)?;
    if removed {
        if let Err(err) = clear_remote_im_debounces_for_contact(state, contact_id) {
            runtime_log_warn(format!(
                "[远程IM] 删除联系人后清理状态失败 原因={}",
                err
            ));
        }
    }
    Ok(removed)
}

#[tauri::command]
async fn remote_im_delete_contact(
    input: RemoteImContactDeleteInput,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_delete_contact", move || {
        remote_im_delete_contact_inner(&app_state, input)
    })
    .await
}

#[tauri::command]
async fn remote_im_clear_contact_conversation(
    input: RemoteImContactDeleteInput,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let app_state = state.inner().clone();
    offload_blocking("remote_im_clear_contact_conversation", move || {
        remote_im_clear_contact_conversation_inner(input, &app_state)
    })
    .await
}

fn remote_im_clear_contact_conversation_inner(
    input: RemoteImContactDeleteInput,
    state: &AppState,
) -> Result<bool, String> {
    let contact_id = input.contact_id.trim();
    if contact_id.is_empty() {
        return Err("contact_id 为必填项。".to_string());
    }
    let _contact_guard = lock_contact_mutation()?;
    let started_at = std::time::Instant::now();
    runtime_log_info(format!(
        "[远程IM] 联系人会话清空开始"
    ));
    let cleared =
        conversation_service_v2().clear_remote_im_contact_conversation(state, contact_id)?;
    runtime_log_info(format!(
        "[远程IM] 联系人会话清空完成 耗时={}ms",
        started_at.elapsed().as_millis()
    ));
    Ok(cleared)
}

#[tauri::command]
async fn remote_im_enqueue_message(
    input: RemoteImEnqueueInput,
    state: State<'_, AppState>,
) -> Result<RemoteImEnqueueResult, String> {
    let config = state_read_config_cached(state.inner())?;
    let (_, channel) = resolve_channel_config(&input, &config)?;
    if channel.platform == RemoteImPlatform::QqOfficial {
        return Err("QQ 消息只能由已连接的官方机器人接收".into());
    }
    remote_im_enqueue_message_internal(input, state.inner()).await
}

fn remote_im_stale_cached_config_best_effort(state: &AppState) -> Option<AppConfig> {
    match state.cached_config.lock() {
        Ok(cached) => cached.clone(),
        Err(poisoned) => {
            runtime_log_warn(
                "[远程IM] 渠道配置缓存锁中毒，恢复锁但不使用不确定权限快照".to_string(),
            );
            state.cached_config.clear_poison();
            drop(poisoned.into_inner());
            None
        }
    }
}

// ========== 入站缓冲：去重 + 多段消息合并 ==========
//
// 口径：入站先进缓冲、不落库；每来一条就重置窗口；1 秒内没有新消息才把缓冲里的
// 消息按平台消息 ID 去重后一次性入库。
// 代价：缓冲是内存态，进程在窗口内崩溃会丢这 1 秒内的消息。

/// 入站缓冲静默窗口：窗口内没有新消息才统一入库。
#[cfg(not(test))]
const REMOTE_IM_INBOUND_BUFFER_QUIET_MS: u64 = 1_000;

#[derive(Default)]
#[cfg(not(test))]
struct RemoteImInboundBucket {
    entries: Vec<RemoteImEnqueueInput>,
    seen_platform_message_ids: std::collections::HashSet<String>,
    /// 每次入缓冲自增；窗口到期时与当前值不一致说明被后来的消息顺延了。
    window: u64,
}

#[cfg(not(test))]
static REMOTE_IM_INBOUND_BUFFERS: OnceLock<
    Mutex<std::collections::HashMap<String, RemoteImInboundBucket>>,
> = OnceLock::new();

#[cfg(not(test))]
fn remote_im_inbound_buffers(
) -> &'static Mutex<std::collections::HashMap<String, RemoteImInboundBucket>> {
    REMOTE_IM_INBOUND_BUFFERS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

#[cfg(not(test))]
fn remote_im_inbound_buffer_key(input: &RemoteImEnqueueInput) -> String {
    if input.platform == RemoteImPlatform::QqOfficial && input.remote_contact_type == "guild" {
        return format!("{}::guild::{}::{}", input.channel_id, input.remote_contact_id, qq_input_board(input).unwrap_or_default());
    }
    format!(
        "{}::{}::{}",
        input.channel_id.trim(),
        input.remote_contact_type.trim().to_ascii_lowercase(),
        input.remote_contact_id.trim()
    )
}

#[cfg(not(test))]
fn remote_im_empty_enqueue_result() -> RemoteImEnqueueResult {
    RemoteImEnqueueResult {
        event_id: String::new(),
        conversation_id: String::new(),
        activate_assistant: false,
        contact_id: String::new(),
    }
}

/// 入站入口：先进缓冲，窗口安静后再统一入库。
///
/// 测试直接走落库实现，避免 1 秒窗口让测试变慢或引入时序抖动。
pub(crate) async fn remote_im_enqueue_message_internal(
    input: RemoteImEnqueueInput,
    state: &AppState,
) -> Result<RemoteImEnqueueResult, String> {
    #[cfg(test)]
    {
        return remote_im_enqueue_message_direct(input, state).await;
    }

    #[cfg(not(test))]
    {
        if input.platform == RemoteImPlatform::QqOfficial && input.remote_contact_type == "private" {
            let config = state_read_config_cached(state)?;
            if remote_im_channel_by_id(&config, &input.channel_id).is_some_and(|c| !c.qq_scenes.private.merge_messages) {
                return remote_im_enqueue_message_direct(input, state).await;
            }
        }
        let key = remote_im_inbound_buffer_key(&input);
        let platform_message_id = input
            .platform_message_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        let window = {
            let mut buffers = remote_im_inbound_buffers()
                .lock()
                .map_err(|_| "远程IM入站缓冲不可用".to_string())?;
            let bucket = buffers.entry(key.clone()).or_default();
            if let Some(platform_message_id) = platform_message_id.as_deref() {
                // 窗口内重推按平台消息 ID 去重；重推只发生在同一窗口内。
                if !bucket.seen_platform_message_ids.insert(platform_message_id.to_string()) {
                    runtime_log_info(format!(
                        "[远程IM] 窗口内重复消息已丢弃 键={} 平台消息={}",
                        key, platform_message_id
                    ));
                    return Ok(remote_im_empty_enqueue_result());
                }
            }
            bucket.entries.push(input);
            bucket.window = bucket.window.saturating_add(1);
            bucket.window
        };
        let state_for_window = state.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(
                REMOTE_IM_INBOUND_BUFFER_QUIET_MS,
            ))
            .await;
            let entries = {
                let Ok(mut buffers) = remote_im_inbound_buffers().lock() else {
                    runtime_log_warn(
                        "[远程IM] 缓冲锁不可用，窗口内消息未能入库".to_string(),
                    );
                    return;
                };
                let Some(bucket) = buffers.get_mut(&key) else {
                    return;
                };
                // 窗口被后来的消息顺延：交给更晚的那次窗口收口。
                if bucket.window != window {
                    return;
                }
                let entries = std::mem::take(&mut bucket.entries);
                bucket.seen_platform_message_ids.clear();
                buffers.remove(&key);
                entries
            };
            runtime_log_info(format!(
                "[远程IM] 窗口安静，开始入库 键={} 数量={}",
                key,
                entries.len()
            ));
            for entry in entries {
                if let Err(err) = remote_im_enqueue_message_direct(entry, &state_for_window).await {
                    runtime_log_error(format!(
                        "[远程IM] 入库失败 键={} 原因={}",
                        key, err
                    ));
                }
            }
        });
        Ok(remote_im_empty_enqueue_result())
    }
}

/// 内部入队实现（真正落库）。
async fn remote_im_enqueue_message_direct(
    input: RemoteImEnqueueInput,
    state: &AppState,
) -> Result<RemoteImEnqueueResult, String> {
    remote_im_enqueue_with_guild_delegate(input, state, qq_spawn_reply_delegate).await
}

async fn remote_im_enqueue_with_guild_delegate(
    input: RemoteImEnqueueInput,
    state: &AppState,
    start_delegate: impl FnOnce(&AppState, ChatPendingEvent, RemoteImActivationSource, String) + Send,
) -> Result<RemoteImEnqueueResult, String> {
    let validated = match state_read_config_cached(state) {
        Ok(config) => validate_enqueue_input(&input, &config)?,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 入站渠道配置读取失败，尝试使用最后可信快照 渠道={} 原因={}",
                input.channel_id.trim(), err
            ));
            let Some(config) = remote_im_stale_cached_config_best_effort(state) else {
                runtime_log_warn(format!(
                    "[远程IM] 跳过 任务=接收入站消息 渠道={} 原因=没有可信渠道权限快照",
                    input.channel_id.trim()
                ));
                return Ok(RemoteImEnqueueResult {
                    event_id: String::new(),
                    conversation_id: String::new(),
                    activate_assistant: false,
                    contact_id: String::new(),
                });
            };
            match validate_enqueue_input(&input, &config) {
                Ok(validated) => validated,
                Err(permission_err) => {
                    runtime_log_warn(format!(
                        "[远程IM] 跳过 任务=接收入站消息 渠道={} 原因=最后可信权限快照拒绝 详情={}",
                        input.channel_id.trim(), permission_err
                    ));
                    return Ok(RemoteImEnqueueResult {
                        event_id: String::new(),
                        conversation_id: String::new(),
                        activate_assistant: false,
                        contact_id: String::new(),
                    });
                }
            }
        }
    };
    let channel = validated.channel;
    let channel_label = if channel.name.trim().is_empty() {
        input.im_name.trim().to_string()
    } else {
        channel.name.trim().to_string()
    };
    let text = validated.text;
    let images = validated.images;
    let audios = validated.audios;
    let attachments = validated.attachments;

    let blocked_prefixes = match (&channel.platform, input.remote_contact_type.as_str()) {
        (RemoteImPlatform::QqOfficial, "group") => channel.qq_scenes.group.behavior.blocked_message_prefixes.clone(),
        (RemoteImPlatform::QqOfficial, _) => Vec::new(),
        _ => remote_im_channel_behavior_settings_from_channel(&channel).blocked_message_prefixes,
    };
    if let Some(prefix) = remote_im_blocked_inbound_message_prefix(&text, &blocked_prefixes) {
        let contact_label = input
            .remote_contact_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("未知联系人")
            .to_string();
        runtime_log_info(format!(
            "[远程IM] 入站消息跳过 渠道={} 联系人={} 原因=命中消息头过滤 过滤前缀={} 文本长度={}",
            channel_label,
            contact_label,
            prefix,
            text.chars().count()
        ));
        let log_message = format!(
                "[远程IM] 联系人消息 过滤跳过: contact={}, prefix={}, text_len={}",
                contact_label,
                prefix,
                text.chars().count()
            );
        remote_im_append_channel_log(input.channel_id.trim(), "info", log_message);
        return Ok(RemoteImEnqueueResult {
            event_id: String::new(),
            conversation_id: String::new(),
            activate_assistant: false,
            contact_id: String::new(),
        });
    }
    let dedup_channel = if channel.platform == RemoteImPlatform::QqOfficial {
        format!("{:?}", (input.channel_id.trim(), input.remote_contact_type.trim(),
            input.remote_contact_id.trim(), qq_input_board(&input)))
    } else {
        input.channel_id.trim().to_owned()
    };
    if remote_im_remember_inbound_platform_message_id(
        &dedup_channel,
        input.platform_message_id.as_deref(),
    )? {
        runtime_log_info(format!(
            "[远程IM] 入站消息跳过 渠道={} 原因=命中最近平台消息去重 平台消息={}",
            channel_label,
            input
                .platform_message_id
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
        ));
        remote_im_append_channel_log(
            input.channel_id.trim(),
            "info",
            format!(
                "[远程IM] 联系人消息 去重跳过: channel={}, platform_message_id={}",
                channel_label,
                input
                    .platform_message_id
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or_default()
            ),
        );
        return Ok(RemoteImEnqueueResult {
            event_id: String::new(),
            conversation_id: String::new(),
            activate_assistant: false,
            contact_id: String::new(),
        });
    }

    let now = now_iso();
    let persisted_contact = (|| -> Result<(String, RemoteImContact, bool), String> {
        let contact_id = remote_im_upsert_contact_for_inbound(state, &input, &now)?;
        let contact = state_service_get_remote_im_contact(state, &contact_id)?
            .ok_or_else(|| format!("联系人不存在: {contact_id}"))?;
        let allow_receive = contact.allow_receive;
        Ok((contact_id, contact, allow_receive))
    })();
    let (contact_id, detached_contact, allow_receive) = match persisted_contact {
        Ok(result) => result,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 入站联系人落盘失败，使用临时联系人继续接入 渠道={} 原因={}",
                input.channel_id.trim(), err
            ));
            let contact_id = match remote_im_upsert_contact_for_inbound(state, &input, &now) {
                Ok(contact_id) => contact_id,
                Err(fallback_err) => {
                    runtime_log_error(format!(
                        "[远程IM] 跳过 任务=接收入站消息 渠道={} 原因=临时联系人创建失败 详情={}",
                        input.channel_id.trim(), fallback_err
                    ));
                    return Ok(RemoteImEnqueueResult {
                        event_id: String::new(),
                        conversation_id: String::new(),
                        activate_assistant: false,
                        contact_id: String::new(),
                    });
                }
            };
            let Some(contact) = state_service_get_remote_im_contact(state, &contact_id).ok().flatten()
            else {
                runtime_log_error(format!(
                    "[远程IM] 跳过 任务=接收入站消息 渠道={} 原因=临时联系人创建失败",
                    input.channel_id.trim()
                ));
                return Ok(RemoteImEnqueueResult {
                    event_id: String::new(),
                    conversation_id: String::new(),
                    activate_assistant: false,
                    contact_id,
                });
            };
            let allow_receive = contact.allow_receive;
            (contact_id, contact, allow_receive)
        }
    };
    let allow_receive = if channel.platform == RemoteImPlatform::QqOfficial {
        qq_accept_inbound(&channel, &detached_contact, &input)
    } else {
        allow_receive
    };
    if !allow_receive {
        runtime_log_info(format!(
            "[远程IM] 入站消息忽略 渠道={} 联系人={} 原因=联系人未开启收信",
            channel_label,
            remote_im_contact_log_label(&detached_contact)
        ));
        remote_im_append_contact_log(
            &detached_contact,
            "info",
            format!(
                "[远程IM] 联系人消息 忽略: channel={}, contact={}, reason=联系人未开启收信",
                channel_label,
                remote_im_contact_log_label(&detached_contact)
            ),
        );
        return Ok(RemoteImEnqueueResult {
            event_id: String::new(),
            conversation_id: detached_contact
                .bound_conversation_id
                .clone()
                .unwrap_or_default(),
            activate_assistant: false,
            contact_id,
        });
    }
    let Some((agent_id, conversation_id, mut contact_for_log)) =
        remote_im_resolve_contact_session_target_fail_soft(
            state,
            &input,
            &contact_id,
            detached_contact,
        )
    else {
        return Ok(RemoteImEnqueueResult {
            event_id: String::new(),
            conversation_id: String::new(),
            activate_assistant: false,
            contact_id,
        });
    };
    if channel.platform == RemoteImPlatform::QqOfficial && contact_for_log.remote_contact_type == "group" {
        qq_apply_group_rules(&channel, &mut contact_for_log, input.payload.provider_meta.as_ref());
    }
    let sender_label = if input.sender_name.trim().is_empty() {
        "未知发送人".to_string()
    } else {
        input.sender_name.trim().to_string()
    };
    runtime_log_info(format!(
        "[远程IM] 入站路由完成 联系人={} 处理模式={} 应答策略={}",
        remote_im_contact_log_label(&contact_for_log),
        contact_for_log.route_mode,
        contact_for_log.response_strategy
    ));
    let total_image_count = images.len() + validated.parts_image_count;
    let total_audio_count = audios.len() + validated.parts_audio_count;
    let total_attachment_count = attachments.len() + validated.parts_attachment_count;

    // 只留一条「收到」日志：窗口已经限定在某个渠道的某个联系人上，
    // 正文只写「谁说了什么」，附件信息有值时才补一句。
    let received_preview = remote_im_preview_text(&text, 100);
    let extras_text = [
        (total_image_count, "图片"),
        (total_audio_count, "音频"),
        (total_attachment_count, "附件"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, label)| format!("{label}{count}"))
    .collect::<Vec<_>>();
    let extras_text = if extras_text.is_empty() {
        String::new()
    } else {
        format!("（{}）", extras_text.join("，"))
    };
    remote_im_append_contact_log(
        &contact_for_log,
        "info",
        format!(
            "[远程IM] 联系人消息 收到: {} : {}{}",
            sender_label,
            if received_preview.trim().is_empty() {
                "（无文字）"
            } else {
                received_preview.as_str()
            },
            extras_text
        ),
    );
    let group_inbound = input.remote_contact_type.trim().eq_ignore_ascii_case("group");
    let guild_inbound = channel.platform == RemoteImPlatform::QqOfficial
        && input.remote_contact_type == "guild";
    // 群聊全量流水落秘书子会话，专家会话只接收搬运来的片段；其他类型仍直接进绑定会话。
    let storage_conversation_id = if group_inbound {
        remote_im_resolve_or_create_secretary_conversation(
            state,
            &conversation_id,
            &contact_for_log,
        )?
    } else {
        conversation_id.clone()
    };
    let message = build_chat_message_from_input(
        state,
        &input,
        &storage_conversation_id,
        &contact_for_log,
        &now,
        &text,
        &images,
        &audios,
        &attachments,
    );
    let event_id = Uuid::new_v4().to_string();
    let session_info = ChatSessionInfo {
                agent_id,
    };
    let sender_info = RemoteImMessageSource {
        channel_id: input.channel_id.trim().to_string(),
        platform: input.platform,
        im_name: input.im_name,
        remote_contact_type: input.remote_contact_type,
        remote_contact_id: input.remote_contact_id,
        remote_contact_name: input.remote_contact_name.unwrap_or_default(),
        sender_id: input.sender_id,
        sender_name: input.sender_name,
        sender_avatar_url: input.sender_avatar_url,
        platform_message_id: input.platform_message_id,
    };
    if group_inbound {
        let mut persisted_message = message.clone();
        if let Err(err) =
            externalize_message_parts_to_media_refs(
                &mut persisted_message.parts,
                &state.data_path,
                &storage_conversation_id,
            )
        {
            runtime_log_warn(format!(
                "[远程IM] 入站附件外部化降级 原因={}",
                err
            ));
        }
        let persisted_message = conversation_service_v2()
            .append_remote_im_user_message(state, &storage_conversation_id, &persisted_message)
            .await?;
        // 入库完成要留痕：消息到底进没进来，这是排查整条链的第一个锚点。
        remote_im_append_contact_log(
            &contact_for_log,
            "info",
            "[远程IM] 入库完成，交给巡检判定".to_string(),
        );
        if let Err(err) = (|| -> Result<(), String> {
            let mut checkpoint = state_service_get_remote_im_contact_checkpoint(
                state,
                &contact_id,
            )?
            .unwrap_or_else(|| RemoteImContactCheckpoint {
                contact_id: contact_id.clone(),
                ..Default::default()
            });
            remote_im_update_checkpoint_latest_seen_in_checkpoint(
                &mut checkpoint,
                Some(&persisted_message.id),
                &now,
            );
            state_service_set_remote_im_contact_checkpoint(state, &checkpoint)
        })() {
            runtime_log_warn(format!(
                "[远程IM] 已收消息标记更新失败 渠道={} 联系人={} 内容={} 原因={}",
                channel_label,
                remote_im_contact_log_label(&contact_for_log),
                remote_im_preview_text(&text, 100),
                err
            ));
        }
        let (activate_assistant, entry_reason) = match remote_im_prepare_enqueue_runtime_state(
            state,
            &contact_for_log,
            &text,
        ) {
            Ok(result) => result,
            Err(err) => {
                runtime_log_warn(format!(
                    "[远程IM] 入库后入场判定失败，本次只保留消息 原因={}",
                    err
                ));
                (false, "入场判定失败，仅保留已入库消息".to_string())
            }
        };
        // 面板要能回答「消息进没进来、为什么没触发」，不能是一片空白。
        if activate_assistant {
            remote_im_clear_contact_activity_notice(state, &contact_for_log.id);
        } else {
            remote_im_set_contact_activity_notice(
                state,
                &contact_for_log.id,
                RemoteImContactNoticeLevel::Info,
                format!("已入库、未触发：{entry_reason}"),
            );
        }
        // 环节 2：巡检判定。入场判定只回答「这条消息要不要交给观察员」，
        // 观察员自己决定起新一轮还是静默入库，并把自己的当前状态写进联系人日志。
        if activate_assistant {
            let event = create_pending_event(
                event_id.clone(),
                conversation_id.clone(),
                vec![persisted_message],
                true,
                session_info,
                sender_info,
            );
            observe_remote_im_persisted_event(state, &contact_for_log, &event);
        }
        return Ok(RemoteImEnqueueResult {
            event_id,
            conversation_id,
            activate_assistant,
            contact_id,
        });
    }
    runtime_log_info(format!(
        "[远程IM] 完成 任务=入站交接 类型={} 渠道={} 联系人={} 发送人={} 内容={}",
        if guild_inbound { "频道独立委托" } else { "私聊直接投递" },
        channel_label,
        remote_im_contact_log_label(&contact_for_log),
        sender_label,
        remote_im_preview_text(&text, 100)
    ));
    let event = create_pending_event(
        event_id.clone(),
        conversation_id.clone(),
        vec![message],
        true,
        session_info,
        sender_info,
    );
    if guild_inbound {
        let app = state.clone();
        // 绑定复验与持久化去重访问 SQLite，不能阻塞网关线程。
        let (event, claim) = tokio::task::spawn_blocking(move || {
            let claim = qq_claim_reply_event(&app, &event)?;
            Ok::<_, String>((event, claim))
        }).await.map_err(|err| err.to_string())??;
        let Some((source, task_id)) = claim else {
            return Ok(RemoteImEnqueueResult { event_id, conversation_id, activate_assistant: false, contact_id });
        };
        qq_store_claimed_guild_history(state, &event, &source, || {
            qq_append_guild_history(state, &contact_for_log, &event.messages[0])
        }).await?;
        start_delegate(state, event, source, task_id);
        return Ok(RemoteImEnqueueResult { event_id, conversation_id, activate_assistant: false, contact_id });
    }
    let ingress = ingress_chat_event(state, event)?;
    remote_im_append_contact_log(
        &contact_for_log,
        "info",
        format!(
            "[远程IM] 联系人状态 已交接: action=绑定会话引导, channel={}, contact={}, message={}",
            channel_label,
            remote_im_contact_log_label(&contact_for_log),
            remote_im_preview_text(&text, 100)
        ),
    );
    if matches!(&ingress, ChatEventIngress::Queued { .. }) {
        trigger_guided_queue_processing(state, &conversation_id);
    } else {
        trigger_chat_event_after_ingress(state, ingress);
    }
    Ok(RemoteImEnqueueResult {
        event_id,
        conversation_id,
        activate_assistant: true,
        contact_id,
    })
}
