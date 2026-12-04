// ==================== 调度事件系统（事件式溯源） ====================
//
// 以「一轮调度」为边界的事件流，首阶段仅委托接入，调试页 LogTab 不动。
// 一轮调度 = 一次 send_chat_message_inner（chat_pipeline 生命周期，含多轮工具调用直到最终回答）。
// 这是面向全项目的事件系统首个域（调度域），后续扩展到任务、记忆等域共用同一事件基座。
// 缓存语义：按 conversation_id 分组，每会话保留最近 N 个 Run（普通 3，委托 10），进程退出清空。



#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleEvent {
    id: String,
    run_id: String,
    conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    delegate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_conversation_id: Option<String>,
    phase: String,
    created_at: String,
    elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    success: Option<bool>,
    #[serde(default)]
    detail: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleRun {
    run_id: String,
    conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    delegate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace_id: Option<String>,
    #[serde(default)]
    scene: String,
    #[serde(default)]
    request_format: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    headers: Vec<LlmRoundLogHeader>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Value>,
    status: String,
    started_at: String,
    updated_at: String,
    elapsed_ms: u64,
    request_count: usize,
    tool_call_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_model_name: Option<String>,
    events: Vec<ScheduleEvent>,
    #[serde(skip)]
    started_instant: Option<std::time::Instant>,
}

#[derive(Debug, Default)]
struct ScheduleEventStore {
    runs_by_conversation: std::collections::HashMap<String, std::collections::VecDeque<ScheduleRun>>,
}

fn schedule_event_capacity_for_state(state: &AppState) -> usize {
    llm_round_log_capacity_for_state(state)
}

fn schedule_event_apply_run_metadata_from_detail(run: &mut ScheduleRun, detail: &Value) {
    if run.trace_id.is_none() {
        if let Some(value) = detail.get("traceId").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.trace_id = Some(value.to_string());
        }
    }
    if run.scene.trim().is_empty() {
        if let Some(value) = detail.get("scene").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.scene = value.to_string();
        }
    }
    if run.request_format.trim().is_empty() {
        if let Some(value) = detail.get("requestFormat").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.request_format = value.to_string();
        }
    }
    if run.provider.trim().is_empty() {
        if let Some(value) = detail.get("provider").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.provider = value.to_string();
        } else if let Some(value) = detail.get("providerName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.provider = value.to_string();
        }
    }
    if run.model.trim().is_empty() {
        if let Some(value) = detail.get("model").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.model = value.to_string();
        } else if let Some(value) = detail.get("modelName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.model = value.to_string();
        }
    }
    if run.base_url.trim().is_empty() {
        if let Some(value) = detail.get("baseUrl").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.base_url = value.to_string();
        }
    }
    if let Some(value) = detail.get("headers").and_then(Value::as_array) {
        let mut headers = Vec::new();
        for item in value {
            let name = item.get("name").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty());
            let header_value = item.get("value").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty());
            if let (Some(name), Some(header_value)) = (name, header_value) {
                headers.push(LlmRoundLogHeader { name: name.to_string(), value: header_value.to_string() });
            }
        }
        if !headers.is_empty() {
            run.headers = headers;
        }
    }
    if let Some(value) = detail.get("tools").cloned() {
        if !value.is_null() {
            run.tools = Some(value);
        }
    } else if let Some(value) = detail.get("availableTools").cloned() {
        if !value.is_null() && run.tools.is_none() {
            run.tools = Some(value);
        }
    }
}

fn schedule_event_ensure_run_with_instant(
    state: &AppState,
    store: &mut ScheduleEventStore,
    conversation_id: &str,
    run_id: &str,
    delegate_id: Option<String>,
    root_conversation_id: Option<String>,
    started_at: &str,
    started_instant: Option<std::time::Instant>,
) {
    let key = conversation_id.trim().to_string();
    if key.is_empty() || run_id.trim().is_empty() {
        return;
    }
    let deque = store.runs_by_conversation.entry(key.clone()).or_default();
    if deque.iter().any(|run| run.run_id == run_id) {
        return;
    }
    let now = started_at.to_string();
    deque.push_back(ScheduleRun {
        run_id: run_id.to_string(),
        conversation_id: key.clone(),
        delegate_id: delegate_id.filter(|value| !value.trim().is_empty()),
        root_conversation_id: root_conversation_id.filter(|value| !value.trim().is_empty()),
        trace_id: None,
        scene: String::new(),
        request_format: String::new(),
        provider: String::new(),
        model: String::new(),
        base_url: String::new(),
        headers: Vec::new(),
        tools: None,
        status: "running".to_string(),
        started_at: now.clone(),
        updated_at: now,
        elapsed_ms: 0,
        request_count: 0,
        tool_call_count: 0,
        last_tool_name: None,
        last_model_name: None,
        events: Vec::new(),
        started_instant,
    });
    let capacity = schedule_event_capacity_for_state(state);
    while deque.len() > capacity {
        deque.pop_front();
    }
}

fn schedule_event_push_inner(
    state: &AppState,
    conversation_id: &str,
    run_id: &str,
    phase: &str,
    elapsed_ms: u64,
    success: Option<bool>,
    detail: Value,
) -> Result<(), String> {
    let key = conversation_id.trim();
    let normalized_run_id = run_id.trim();
    if key.is_empty() || normalized_run_id.is_empty() || phase.trim().is_empty() {
        return Ok(());
    }
    let Ok(mut store) = state.schedule_events.lock() else {
        return Err("Failed to lock schedule events".to_string());
    };
    let Some(deque) = store.runs_by_conversation.get_mut(key) else {
        return Ok(());
    };
    let Some(run) = deque.iter_mut().find(|item| item.run_id == normalized_run_id) else {
        return Ok(());
    };
    let normalized_phase = phase.trim();
    // 去重：同一 Run 内 headers/baseUrl/tools 等不变元数据仅在 dispatch_start 存一次，后续增量不再重复写入 Run 头
    if normalized_phase == "dispatch_start" || normalized_phase == "dispatch_end" || normalized_phase == "model_round_start" || normalized_phase == "model_round_end" {
        schedule_event_apply_run_metadata_from_detail(run, &detail);
    }
    if normalized_phase == "tool_call" {
        run.tool_call_count = run.tool_call_count.saturating_add(1);
        if let Some(name) = detail.get("toolName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.last_tool_name = Some(name.to_string());
        }
    }
    if normalized_phase == "model_round_start" {
        run.request_count = run.request_count.saturating_add(1);
    }
    if normalized_phase == "model_round_start" || normalized_phase == "model_round_end" {
        if let Some(name) = detail.get("modelName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            run.last_model_name = Some(name.to_string());
        }
    }
    // 兼容 fallback: 若 model_round 阶段漏打点，dispatch 维度也可在 compaction 阶段感知
    let event = ScheduleEvent {
        id: Uuid::new_v4().to_string(),
        run_id: normalized_run_id.to_string(),
        conversation_id: key.to_string(),
        delegate_id: run.delegate_id.clone(),
        root_conversation_id: run.root_conversation_id.clone(),
        phase: normalized_phase.to_string(),
        created_at: now_log_local_rfc3339(),
        elapsed_ms,
        success,
        detail: detail.clone(),
    };
    if normalized_phase == "dispatch_end" {
        if let Some(flag) = success {
            run.status = if flag { "success".to_string() } else { "error".to_string() };
        }
    }
    if normalized_phase == "model_round_end" {
        if let Some(flag) = success {
            if !flag {
                // 失败模型轮次不翻转整体 Run 状态，仅记录事件
            }
        }
    }
    run.elapsed_ms = elapsed_ms;
    run.updated_at = event.created_at.clone();
    run.events.push(event);
    Ok(())
}

fn schedule_event_resolve_target_run(
    store: &ScheduleEventStore,
    key: &str,
) -> Option<(String, usize)> {
    if let Some(deque) = store.runs_by_conversation.get(key) {
        let idx = deque
            .iter()
            .rposition(|run| run.status == "running")
            .or_else(|| if deque.is_empty() { None } else { Some(deque.len() - 1) })?;
        return Some((key.to_string(), idx));
    }
    let key_suffix = key.rsplit("::").next().unwrap_or(key).trim();
    let key_suffix_core = key_suffix.split(':').next_back().unwrap_or(key_suffix).trim();
    for (candidate_key, deque) in store.runs_by_conversation.iter() {
        let candidate_suffix = candidate_key
            .rsplit("::")
            .next()
            .unwrap_or(candidate_key.as_str())
            .trim();
        let suffix_match = !key_suffix.is_empty()
            && (key_suffix == candidate_suffix
                || key_suffix_core == candidate_suffix
                || key_suffix == candidate_key.as_str()
                || key_suffix_core == candidate_key.as_str());
        if suffix_match || key.contains(candidate_key.as_str()) || candidate_key.contains(key) {
            if let Some(idx) = deque.iter().rposition(|run| run.status == "running") {
                return Some((candidate_key.clone(), idx));
            }
            if !deque.is_empty() {
                return Some((candidate_key.clone(), deque.len() - 1));
            }
        }
    }
    for (candidate_key, deque) in store.runs_by_conversation.iter() {
        let has_match = deque
            .iter()
            .any(|run| run.delegate_id.as_deref() == Some(key) || key == run.conversation_id);
        if has_match && !deque.is_empty() {
            let idx = deque
                .iter()
                .rposition(|run| run.status == "running")
                .unwrap_or(deque.len().saturating_sub(1));
            return Some((candidate_key.clone(), idx));
        }
    }
    let mut running_candidates: Vec<(String, usize)> = Vec::new();
    for (candidate_key, deque) in store.runs_by_conversation.iter() {
        if let Some(idx) = deque.iter().rposition(|run| run.status == "running") {
            running_candidates.push((candidate_key.clone(), idx));
        }
    }
    if running_candidates.len() == 1 {
        return running_candidates.into_iter().next();
    }
    None
}

fn schedule_event_push_to_latest_run(
    state: &AppState,
    conversation_id: &str,
    phase: &str,
    elapsed_ms: u64,
    success: Option<bool>,
    detail: Value,
) -> Result<bool, String> {
    let key = conversation_id.trim();
    let normalized_phase = phase.trim();
    if key.is_empty() || normalized_phase.is_empty() {
        return Ok(false);
    }
    let Ok(mut store) = state.schedule_events.lock() else {
        return Err("Failed to lock schedule events".to_string());
    };
    let Some((deque_key, idx)) = schedule_event_resolve_target_run(&store, key) else {
        return Ok(false);
    };
    let Some(deque) = store.runs_by_conversation.get_mut(deque_key.as_str()) else {
        return Ok(false);
    };
    // 计算 elapsed：若调用方传入了 elapsed 则直接使用，否则用 Instant 推导
    let computed_elapsed = if elapsed_ms > 0 {
        elapsed_ms
    } else if let Some(instant) = deque[idx].started_instant {
        instant.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    } else {
        deque[idx].elapsed_ms
    };
    // 去重：Run 头元数据仅首次写入，后续增量不再重复覆盖 headers/baseUrl/tools
    if normalized_phase == "dispatch_start"
        || normalized_phase == "dispatch_end"
        || normalized_phase == "model_round_start"
        || normalized_phase == "model_round_end"
    {
        schedule_event_apply_run_metadata_from_detail(&mut deque[idx], &detail);
    }
    let run_id = deque[idx].run_id.clone();
    let delegate_id = deque[idx].delegate_id.clone();
    let root_conversation_id = deque[idx].root_conversation_id.clone();
    let conversation_id_owned = deque[idx].conversation_id.clone();
    if normalized_phase == "tool_call" {
        deque[idx].tool_call_count = deque[idx].tool_call_count.saturating_add(1);
        if let Some(name) = detail.get("toolName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            deque[idx].last_tool_name = Some(name.to_string());
        }
    }
    if normalized_phase == "model_round_start" {
        deque[idx].request_count = deque[idx].request_count.saturating_add(1);
    }
    if normalized_phase == "model_round_start" || normalized_phase == "model_round_end" {
        if let Some(name) = detail.get("modelName").and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            deque[idx].last_model_name = Some(name.to_string());
        }
    }
    let event = ScheduleEvent {
        id: Uuid::new_v4().to_string(),
        run_id: run_id.clone(),
        conversation_id: conversation_id_owned,
        delegate_id,
        root_conversation_id,
        phase: normalized_phase.to_string(),
        created_at: now_log_local_rfc3339(),
        elapsed_ms: computed_elapsed,
        success,
        detail: detail.clone(),
    };
    deque[idx].elapsed_ms = computed_elapsed;
    deque[idx].updated_at = event.created_at.clone();
    deque[idx].events.push(event);
    Ok(true)
}

#[expect(dead_code)]
fn schedule_event_elapsed_from_run(
    store: &ScheduleEventStore,
    conversation_id: &str,
    run_id: &str,
) -> u64 {
    let key = conversation_id.trim();
    let normalized_run_id = run_id.trim();
    if key.is_empty() || normalized_run_id.is_empty() {
        return 0;
    }
    let Some(deque) = store.runs_by_conversation.get(key) else {
        return 0;
    };
    let Some(run) = deque.iter().find(|item| item.run_id == normalized_run_id) else {
        return 0;
    };
    if let Some(instant) = run.started_instant {
        instant.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    } else {
        run.elapsed_ms
    }
}

#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn schedule_event_run_start(
    state: &AppState,
    runtime_context: &RuntimeContext,
    conversation_id: &str,
    run_id: &str,
    started_at: &str,
    elapsed_ms: u64,
    detail: Value,
) -> Result<bool, String> {
    schedule_event_run_start_with_instant(
        state,
        runtime_context,
        conversation_id,
        run_id,
        started_at,
        None,
        elapsed_ms,
        detail,
    )
}

fn schedule_event_run_start_with_instant(
    state: &AppState,
    runtime_context: &RuntimeContext,
    conversation_id: &str,
    run_id: &str,
    started_at: &str,
    started_instant: Option<std::time::Instant>,
    elapsed_ms: u64,
    detail: Value,
) -> Result<bool, String> {
    // 已全量接入：不再按 is_delegate 过滤，普通会话与委托会话均落库，容量由 llmRoundLogCapacity 统一控制
    let delegate_id = runtime_context
        .remote_im_reply_delegate_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            let trimmed = conversation_id.trim();
            if trimmed.is_empty() {
                None
            } else if let Ok(Some(_)) = delegate_runtime_thread_get(state, trimmed) {
                Some(trimmed.to_string())
            } else {
                None
            }
        });
    let root_conversation_id = runtime_context
        .root_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            runtime_context
                .origin_conversation_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        });
    {
        let Ok(mut store) = state.schedule_events.lock() else {
            return Err("Failed to lock schedule events".to_string());
        };
        schedule_event_ensure_run_with_instant(
            state,
            &mut store,
            conversation_id,
            run_id,
            delegate_id.clone(),
            root_conversation_id.clone(),
            started_at,
            started_instant,
        );
    }
    schedule_event_push_inner(state, conversation_id, run_id, "dispatch_start", elapsed_ms, None, detail)?;
    Ok(true)
}

fn schedule_event_push_if_delegate(
    state: &AppState,
    _runtime_context: &RuntimeContext,
    conversation_id: &str,
    run_id: &str,
    phase: &str,
    elapsed_ms: u64,
    success: Option<bool>,
    detail: Value,
) -> Result<bool, String> {
    // 已全量接入：保持兼容名但不再过滤，直接落库
    schedule_event_push_inner(state, conversation_id, run_id, phase, elapsed_ms, success, detail)?;
    Ok(true)
}

fn clone_schedule_run_with_events_after(
    run: &ScheduleRun,
    after_event_index: Option<usize>,
) -> ScheduleRun {
    let sliced_events = match after_event_index {
        Some(idx) if idx <= run.events.len() => run.events[idx..].to_vec(),
        _ => run.events.clone(),
    };
    ScheduleRun {
        run_id: run.run_id.clone(),
        conversation_id: run.conversation_id.clone(),
        delegate_id: run.delegate_id.clone(),
        root_conversation_id: run.root_conversation_id.clone(),
        trace_id: run.trace_id.clone(),
        scene: run.scene.clone(),
        request_format: run.request_format.clone(),
        provider: run.provider.clone(),
        model: run.model.clone(),
        base_url: run.base_url.clone(),
        headers: run.headers.clone(),
        tools: run.tools.clone(),
        status: run.status.clone(),
        started_at: run.started_at.clone(),
        updated_at: run.updated_at.clone(),
        elapsed_ms: run.elapsed_ms,
        request_count: run.request_count,
        tool_call_count: run.tool_call_count,
        last_tool_name: run.last_tool_name.clone(),
        last_model_name: run.last_model_name.clone(),
        events: sliced_events,
        started_instant: run.started_instant,
    }
}

fn schedule_event_list_runs_inner(
    state: &AppState,
    conversation_id: &str,
    delegate_id: Option<&str>,
) -> Result<Vec<ScheduleRun>, String> {
    schedule_event_list_runs_after_inner(state, conversation_id, delegate_id, None)
}

fn schedule_event_list_runs_after_inner(
    state: &AppState,
    conversation_id: &str,
    delegate_id: Option<&str>,
    after_event_index: Option<usize>,
) -> Result<Vec<ScheduleRun>, String> {
    let conversation_key = conversation_id.trim();
    let delegate_key = delegate_id.map(str::trim).filter(|value| !value.is_empty());
    if conversation_key.is_empty() && delegate_key.is_none() {
        return Ok(Vec::new());
    }
    let store = state
        .schedule_events
        .lock()
        .map_err(|_| "Failed to lock schedule events".to_string())?;
    // 应答委托的 run 以联系人会话为入队键，同一会话下堆着多条委托的 run；
    // 委托详情给了 delegateId 就只认 delegate_id，不按会话聚合，否则会读到别人的轮次。
    let in_memory: Vec<ScheduleRun> = match delegate_key {
        Some(delegate_key) => {
            let mut refs: Vec<&ScheduleRun> = store
                .runs_by_conversation
                .values()
                .flatten()
                .filter(|run| run.delegate_id.as_deref() == Some(delegate_key))
                .collect();
            refs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
            refs.into_iter()
                .enumerate()
                .map(|(idx, run)| {
                    clone_schedule_run_with_events_after(
                        run,
                        if idx == 0 { after_event_index } else { None },
                    )
                })
                .collect()
        }
        None => store
            .runs_by_conversation
            .get(conversation_key)
            .map(|deque| {
                deque
                    .iter()
                    .enumerate()
                    .map(|(idx, run)| {
                        clone_schedule_run_with_events_after(
                            run,
                            if idx == 0 { after_event_index } else { None },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    if !in_memory.is_empty() {
        return Ok(in_memory);
    }
    drop(store);
    // 重启后内存事件已清空：从持久化委托消息折叠合成结构 Run（无耗时时间线）。
    // 整读依据：合成时间线天然依赖全部 assistant 消息的完整 toolCall 事件集，
    // 轻量路径（block page / metadata）不提供 toolCall 展开；仅在内存查空的冷路径触发。
    let persisted_key = delegate_key.unwrap_or(conversation_key);
    if persisted_key.starts_with("delegate-") {
        if let Ok(Some(conversation)) =
            delegate_conversation_store_read(&state.data_path, persisted_key)
        {
            if let Some(mut run) = schedule_run_from_persisted_conversation(&conversation) {
                if let Some(idx) = after_event_index {
                    if idx <= run.events.len() {
                        run.events = run.events.split_off(idx);
                    }
                }
                return Ok(vec![run]);
            }
        }
    }
    Ok(Vec::new())
}

// ==================== 持久化委托消息 → 结构 Run ====================

fn schedule_run_message_text(message: &ChatMessage) -> String {
    let mut texts: Vec<&str> = Vec::new();
    for part in &message.parts {
        if let MessagePart::Text { text, .. } = part {
            if !text.trim().is_empty() {
                texts.push(text.as_str());
            }
        }
    }
    texts.join("\n\n")
}

fn schedule_run_persisted_event(
    run_id: &str,
    conversation_id: &str,
    delegate_id: Option<String>,
    root_conversation_id: Option<String>,
    phase: &str,
    created_at: &str,
    success: Option<bool>,
    detail: Value,
) -> ScheduleEvent {
    ScheduleEvent {
        id: Uuid::new_v4().to_string(),
        run_id: run_id.to_string(),
        conversation_id: conversation_id.to_string(),
        delegate_id: delegate_id.clone(),
        root_conversation_id: root_conversation_id.clone(),
        phase: phase.to_string(),
        created_at: created_at.to_string(),
        elapsed_ms: 0,
        success,
        detail,
    }
}

fn schedule_run_parse_persisted_elapsed(started_at: &str, updated_at: &str) -> u64 {
    let Ok(start) = chrono::DateTime::parse_from_rfc3339(started_at) else {
        return 0;
    };
    let Ok(end) = chrono::DateTime::parse_from_rfc3339(updated_at) else {
        return 0;
    };
    (end - start).num_milliseconds().max(0) as u64
}

// 从持久化委托 Conversation 折叠合成结构 Run：
// 第一条 user 消息 → dispatch_start；toolCall 历史逐轮 → model_round_end / tool_call / tool_result；
// assistant 正文 → dispatch_end（含 provider_meta 用量）。各阶段无耗时（elapsed=0），仅 Run 级保留首尾锚点差。
fn schedule_run_from_persisted_conversation(conversation: &Conversation) -> Option<ScheduleRun> {
    let run_id = format!("persisted-{}", conversation.id.trim());
    let conversation_id = conversation.id.trim().to_string();
    let delegate_id = conversation
        .delegate_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            let trimmed = conversation_id.as_str();
            if trimmed.starts_with("delegate-") {
                Some(trimmed.to_string())
            } else {
                None
            }
        });
    let root_conversation_id = conversation.root_conversation_id.clone();

    let mut events: Vec<ScheduleEvent> = Vec::new();
    let mut request_count = 0_usize;
    let mut tool_call_count = 0_usize;
    let mut last_tool_name: Option<String> = None;
    let mut started_at: Option<String> = None;
    let mut updated_at: Option<String> = None;
    // 委托创建时间为界：界前是唤醒/归档搬入的历史对话，时间线只覆盖本次调度
    let run_boundary = chrono::DateTime::parse_from_rfc3339(conversation.created_at.trim()).ok();

    for message in &conversation.messages {
        let created_at = message.created_at.trim();
        if let Some(boundary) = run_boundary {
            if let Ok(created) = chrono::DateTime::parse_from_rfc3339(created_at) {
                if created < boundary {
                    continue;
                }
            }
        }
        if started_at.is_none() && !created_at.is_empty() {
            started_at = Some(created_at.to_string());
        }
        if !created_at.is_empty() {
            updated_at = Some(created_at.to_string());
        }
        if message.role.trim() != "assistant" && !events.iter().any(|event| event.phase == "dispatch_start") {
            let text = schedule_run_message_text(message);
            if text.is_empty() {
                continue;
            }
            events.push(schedule_run_persisted_event(
                &run_id,
                &conversation_id,
                delegate_id.clone(),
                root_conversation_id.clone(),
                "dispatch_start",
                created_at,
                None,
                serde_json::json!({ "textPreview": text }),
            ));
            continue;
        }
        if message.role.trim() != "assistant" {
            continue;
        }
        if let Some(tool_events) = &message.tool_call {
            let mut pending_calls: Vec<(String, String)> = Vec::new();
            for event in tool_events {
                let role = event.get("role").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
                if role == "assistant" {
                    request_count = request_count.saturating_add(1);
                    let reasoning = event.get("reasoning_content").and_then(Value::as_str).unwrap_or("");
                    let content = event.get("content").and_then(Value::as_str).unwrap_or("");
                    let calls = event.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
                    let mut round_tool_names: Vec<String> = Vec::new();
                    for call in &calls {
                        if let Some(name) = log_tool_call_name(call) {
                            push_unique_log_name(&mut round_tool_names, name);
                        }
                    }
                    // 与实时路径逐轮配对一致：每轮先 model_round_start 再 model_round_end，才配得出轮次。
                    events.push(schedule_run_persisted_event(
                        &run_id,
                        &conversation_id,
                        delegate_id.clone(),
                        root_conversation_id.clone(),
                        "model_round_start",
                        created_at,
                        None,
                        serde_json::json!({}),
                    ));
                    let mut round_end_detail = serde_json::json!({
                        "reasoningPreview": reasoning,
                        "textPreview": content,
                        "assistantTextLength": content.chars().count(),
                        "reasoningLength": reasoning.chars().count(),
                        "toolCallCount": calls.len(),
                    });
                    if !round_tool_names.is_empty() {
                        if let Some(obj) = round_end_detail.as_object_mut() {
                            obj.insert("toolCallNames".to_string(), log_tool_call_names_value(round_tool_names));
                        }
                    }
                    events.push(schedule_run_persisted_event(
                        &run_id,
                        &conversation_id,
                        delegate_id.clone(),
                        root_conversation_id.clone(),
                        "model_round_end",
                        created_at,
                        Some(true),
                        round_end_detail,
                    ));
                    for call in &calls {
                        let call_id = call.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
                        let name = call
                            .get("function")
                            .and_then(|function| function.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let arguments = call
                            .get("function")
                            .and_then(|function| function.get("arguments"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if !name.is_empty() {
                            last_tool_name = Some(name.clone());
                        }
                        pending_calls.push((call_id, name.clone()));
                        tool_call_count = tool_call_count.saturating_add(1);
                        events.push(schedule_run_persisted_event(
                            &run_id,
                            &conversation_id,
                            delegate_id.clone(),
                            root_conversation_id.clone(),
                            "tool_call",
                            created_at,
                            None,
                            serde_json::json!({
                                "toolName": name,
                                "argPreview": arguments,
                                "argLength": arguments.chars().count(),
                            }),
                        ));
                    }
                } else if role == "tool" {
                    let call_id = event.get("tool_call_id").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    let name = pending_calls
                        .iter()
                        .rev()
                        .find(|(pending_id, _)| pending_id == &call_id)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default();
                    let text = event.get("content").and_then(Value::as_str).unwrap_or("");
                    let mut detail = serde_json::json!({
                        "toolName": name,
                        "textPreview": text,
                        "textLength": text.chars().count(),
                    });
                    if let Some(metadata) = event.get("metadata") {
                        if let Some(is_error) = metadata.get("isError").and_then(Value::as_bool) {
                            detail["isError"] = serde_json::json!(is_error);
                        }
                    }
                    events.push(schedule_run_persisted_event(
                        &run_id,
                        &conversation_id,
                        delegate_id.clone(),
                        root_conversation_id.clone(),
                        "tool_result",
                        created_at,
                        None,
                        detail,
                    ));
                }
            }
        }
        let final_text = schedule_run_message_text(message);
        if final_text.is_empty() {
            continue;
        }
        let mut detail = serde_json::json!({
            "assistantTextLength": final_text.chars().count(),
            "textPreview": final_text,
        });
        if let Some(provider_meta) = &message.provider_meta {
            if provider_meta.is_object() {
                detail["usage"] = provider_meta.clone();
            }
        }
        events.push(schedule_run_persisted_event(
            &run_id,
            &conversation_id,
            delegate_id.clone(),
            root_conversation_id.clone(),
            "dispatch_end",
            created_at,
            Some(true),
            detail,
        ));
    }
    if events.is_empty() {
        return None;
    }
    let status = if conversation
        .last_error
        .as_deref()
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        "error"
    } else {
        "success"
    };
    let start = started_at.unwrap_or_default();
    let updated = updated_at.unwrap_or(start.clone());
    Some(ScheduleRun {
        run_id,
        conversation_id,
        delegate_id,
        root_conversation_id,
        trace_id: None,
        scene: String::new(),
        request_format: String::new(),
        provider: String::new(),
        model: String::new(),
        base_url: String::new(),
        headers: Vec::new(),
        tools: None,
        status: status.to_string(),
        started_at: start.clone(),
        updated_at: updated.clone(),
        elapsed_ms: schedule_run_parse_persisted_elapsed(&start, &updated),
        request_count,
        tool_call_count,
        last_tool_name,
        last_model_name: None,
        events,
        started_instant: None,
    })
}

fn schedule_event_update_run_metadata(
    state: &AppState,
    conversation_id: &str,
    run_id: &str,
    detail: Value,
) -> Result<bool, String> {
    let key = conversation_id.trim();
    let normalized_run_id = run_id.trim();
    if key.is_empty() || normalized_run_id.is_empty() {
        return Ok(false);
    }
    let Ok(mut store) = state.schedule_events.lock() else {
        return Err("Failed to lock schedule events".to_string());
    };
    let Some(deque) = store.runs_by_conversation.get_mut(key) else {
        return Ok(false);
    };
    let Some(run) = deque.iter_mut().find(|item| item.run_id == normalized_run_id) else {
        return Ok(false);
    };
    schedule_event_apply_run_metadata_from_detail(run, &detail);
    Ok(true)
}

fn schedule_run_to_llm_entry(run: &ScheduleRun) -> LlmRoundLogEntry {
    let scene = if run.scene.trim().is_empty() { "chat_pipeline".to_string() } else { run.scene.clone() };
    let request_format = if run.request_format.trim().is_empty() { "openai".to_string() } else { run.request_format.clone() };
    let provider = run.provider.clone();
    let model = run.model.clone();
    let base_url = run.base_url.clone();
    let headers = run.headers.clone();
    let tools = run.tools.clone();
    let success = run.status != "error" && run.status != "failed";
    let mut error: Option<String> = None;
    let mut response: Option<Value> = None;
    let mut timeline: Option<Vec<LlmRoundLogStage>> = None;
    if !run.events.is_empty() {
        let mut stages = Vec::new();
        let mut prev_elapsed = 0_u64;
        for event in &run.events {
            let since = event.elapsed_ms.saturating_sub(prev_elapsed);
            let detail = if event.detail.is_null() { None } else { Some(event.detail.clone()) };
            stages.push(LlmRoundLogStage { stage: event.phase.clone(), elapsed_ms: event.elapsed_ms, since_prev_ms: since, detail });
            prev_elapsed = event.elapsed_ms;
            if event.phase == "dispatch_end" {
                if let Some(flag) = event.success {
                    if !flag {
                        error = event.detail.get("error").and_then(Value::as_str).map(ToOwned::to_owned).or_else(|| Some("dispatch failed".to_string()));
                    }
                }
                // 合成 pipeline response：取 dispatch_end 的文本与 usage
                if error.is_none() {
                    let mut obj = serde_json::Map::new();
                    if let Some(v) = event.detail.get("assistantTextLength") { obj.insert("assistantTextLength".to_string(), v.clone()); }
                    if let Some(v) = event.detail.get("reasoningLength") { obj.insert("reasoningLength".to_string(), v.clone()); }
                    if let Some(v) = event.detail.get("textPreview").and_then(Value::as_str) {
                        obj.insert("assistantText".to_string(), Value::String(v.to_string()));
                    }
                    if let Some(v) = event.detail.get("reasoningPreview").and_then(Value::as_str) {
                        obj.insert("reasoningContent".to_string(), Value::String(v.to_string()));
                        obj.insert("activityReasoningText".to_string(), Value::String(v.to_string()));
                    }
                    if let Some(v) = event.detail.get("usage") { obj.insert("usage".to_string(), v.clone()); }
                    if let Some(v) = event.detail.get("toolCallCount") { obj.insert("toolCallCount".to_string(), v.clone()); }
                    if !obj.is_empty() { response = Some(Value::Object(obj)); }
                } else {
                    // 失败时也保留 error 字段，response 置空
                }
            }
        }
        timeline = Some(stages);
    }
    if response.is_none() && run.events.iter().any(|e| e.phase == "model_round_end") {
        // 回退：取最后一次 model_round_end 的预览作为 pipeline response
        if let Some(ev) = run.events.iter().rev().find(|e| e.phase == "model_round_end") {
            let mut obj = serde_json::Map::new();
            if let Some(v) = ev.detail.get("assistantTextLength") { obj.insert("assistantTextLength".to_string(), v.clone()); }
            if let Some(v) = ev.detail.get("reasoningLength") { obj.insert("reasoningLength".to_string(), v.clone()); }
            if let Some(v) = ev.detail.get("textPreview").and_then(Value::as_str) {
                obj.insert("assistantText".to_string(), Value::String(v.to_string()));
            }
            if let Some(v) = ev.detail.get("reasoningPreview").and_then(Value::as_str) {
                obj.insert("reasoningContent".to_string(), Value::String(v.to_string()));
                obj.insert("activityReasoningText".to_string(), Value::String(v.to_string()));
            }
            if let Some(v) = ev.detail.get("toolCallCount") { obj.insert("toolCallCount".to_string(), v.clone()); }
            if let Some(v) = ev.detail.get("usage") { obj.insert("usage".to_string(), v.clone()); }
            if !obj.is_empty() { response = Some(Value::Object(obj)); }
        }
    }
    // 合成 rounds：以 model_round_start/end 配对
    let mut rounds: Option<Vec<LlmRoundLogEntry>> = None;
    let mut round_entries = Vec::new();
    let mut idx = 0_usize;
    while idx < run.events.len() {
        let ev = &run.events[idx];
        if ev.phase == "model_round_start" {
            let start = ev;
            // 寻找对应的 end
            let mut end_opt: Option<&ScheduleEvent> = None;
            let mut tool_names: Vec<String> = Vec::new();
            let mut tool_count = 0_usize;
            let mut j = idx + 1;
            while j < run.events.len() {
                let nxt = &run.events[j];
                if nxt.phase == "tool_call" {
                    if let Some(name) = nxt.detail.get("toolName").and_then(Value::as_str) { push_unique_log_name(&mut tool_names, name); }
                    tool_count = tool_count.saturating_add(1);
                }
                if nxt.phase == "model_round_end" {
                    end_opt = Some(nxt);
                    break;
                }
                if nxt.phase == "model_round_start" {
                    break;
                }
                j += 1;
            }
            if let Some(end) = end_opt {
                // 逐轮打点后，model_round_end 先于该轮工具事件落库，区间扫描扫不到工具，
                // 因此以 end.detail 携带的该轮计数与名称为准，缺省时才用扫描结果。
                if let Some(explicit) = end.detail.get("toolCallCount").and_then(Value::as_u64) {
                    tool_count = explicit as usize;
                }
                if let Some(names) = end.detail.get("toolCallNames").and_then(Value::as_array) {
                    tool_names.clear();
                    for name in names {
                        if let Some(name) = name.as_str() {
                            push_unique_log_name(&mut tool_names, name);
                        }
                    }
                }
                let round_id = format!("{}-round-{}", run.run_id, round_entries.len() + 1);
                let assistant_text = end.detail.get("textPreview").and_then(Value::as_str).unwrap_or("").to_string();
                let reasoning_text = end.detail.get("reasoningPreview").and_then(Value::as_str).unwrap_or("").to_string();
                let assistant_len = end.detail.get("assistantTextLength").and_then(Value::as_u64).unwrap_or(assistant_text.chars().count() as u64);
                let reasoning_len = end.detail.get("reasoningLength").and_then(Value::as_u64).unwrap_or(reasoning_text.chars().count() as u64);
                let success = end.success.unwrap_or(true);
                let err = end.detail.get("error").and_then(Value::as_str).map(ToOwned::to_owned);
                let mut resp_obj = serde_json::Map::new();
                resp_obj.insert("assistantText".to_string(), Value::String(assistant_text.clone()));
                if !reasoning_text.is_empty() {
                    resp_obj.insert("reasoningContent".to_string(), Value::String(reasoning_text.clone()));
                    resp_obj.insert("activityReasoningText".to_string(), Value::String(reasoning_text));
                }
                resp_obj.insert("assistantTextLength".to_string(), serde_json::json!(assistant_len));
                resp_obj.insert("reasoningContentLength".to_string(), serde_json::json!(reasoning_len));
                resp_obj.insert("toolCallCount".to_string(), serde_json::json!(tool_count));
                if !tool_names.is_empty() { resp_obj.insert("toolCallNames".to_string(), log_tool_call_names_value(tool_names.clone())); }
                let round_tools = start
                    .detail
                    .get("availableTools")
                    .or_else(|| start.detail.get("tools"))
                    .cloned()
                    .or_else(|| tools.clone());
                let round_headers = if headers.is_empty() {
                    start.detail.get("headers").and_then(Value::as_array).map(|arr| {
                        let mut hdrs = Vec::new();
                        for item in arr {
                            if let (Some(n), Some(v)) = (
                                item.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()),
                                item.get("value").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()),
                            ) {
                                hdrs.push(LlmRoundLogHeader { name: n.to_string(), value: v.to_string() });
                            }
                        }
                        hdrs
                    }).unwrap_or_default()
                } else {
                    headers.clone()
                };
                let round = LlmRoundLogEntry {
                    id: round_id,
                    created_at: start.created_at.clone(),
                    trace_id: run.trace_id.clone(),
                    scene: "chat".to_string(),
                    request_format: request_format.clone(),
                    provider: if provider.is_empty() { start.detail.get("providerName").and_then(Value::as_str).unwrap_or("").to_string() } else { provider.clone() },
                    model: if model.is_empty() { start.detail.get("modelName").and_then(Value::as_str).unwrap_or("").to_string() } else { model.clone() },
                    base_url: base_url.clone(),
                    headers: round_headers,
                    tools: round_tools,
                    response: Some(Value::Object(resp_obj)),
                    error: err.clone(),
                    elapsed_ms: end.elapsed_ms.saturating_sub(start.elapsed_ms),
                    timeline: None,
                    round_count: None,
                    tool_call_count: Some(tool_count),
                    rounds: None,
                    success,
                };
                round_entries.push(round);
                idx = j + 1;
                continue;
            }
        }
        idx += 1;
    }
    if !round_entries.is_empty() { rounds = Some(round_entries); }
    // 若无 rounds 但有工具调用，仍提供空 rounds 占位以免前端误判
    let round_count_val = rounds.as_ref().map(|v| v.len()).unwrap_or(0);
    let tool_call_count_val = run.tool_call_count;
    // 未设置 provider/model 时回退到 last_model_name
    let final_provider = if provider.is_empty() { run.last_model_name.clone().unwrap_or_default() } else { provider };
    let final_model = if model.is_empty() { run.last_model_name.clone().unwrap_or_default() } else { model };
    LlmRoundLogEntry {
        id: run.run_id.clone(),
        created_at: run.started_at.clone(),
        trace_id: run.trace_id.clone(),
        scene,
        request_format,
        provider: final_provider,
        model: final_model,
        base_url,
        headers,
        tools,
        response,
        error,
        elapsed_ms: run.elapsed_ms,
        timeline,
        round_count: Some(round_count_val),
        tool_call_count: Some(tool_call_count_val),
        rounds,
        success,
    }
}

fn schedule_event_collect_llm_entries(state: &AppState, capacity: usize) -> Vec<LlmRoundLogEntry> {
    let Ok(store) = state.schedule_events.lock() else { return Vec::new(); };
    let mut all: Vec<LlmRoundLogEntry> = Vec::new();
    for deque in store.runs_by_conversation.values() {
        for run in deque.iter() {
            all.push(schedule_run_to_llm_entry(run));
        }
    }
    // 按创建时间排序，最新的在后，再按 capacity 截断，每会话窗口已由 Run 容量控制，这里再全局按 capacity 过滤以兼容旧语义（pipeline_logs + other_logs 各 capacity）
    all.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    if all.len() > capacity.saturating_mul(2) {
        let skip = all.len().saturating_sub(capacity.saturating_mul(2));
        all.drain(0..skip);
    }
    // 映射为 UI 兼容的紧凑结构（tools 压缩等由 compact_llm_round_log_entry_for_ui 处理，上层会再处理）
    all.into_iter().map(|entry| compact_llm_round_log_entry_for_ui(&entry)).collect()
}

fn schedule_event_find_entry_by_id(state: &AppState, id: &str) -> Option<LlmRoundLogEntry> {
    let trimmed = id.trim();
    if trimmed.is_empty() { return None; }
    let Ok(store) = state.schedule_events.lock() else { return None; };
    for deque in store.runs_by_conversation.values() {
        for run in deque.iter() {
            let entry = schedule_run_to_llm_entry(run);
            if let Some(found) = find_llm_round_log_entry_by_id(&entry, trimmed) { return Some(found.clone()); }
        }
    }
    None
}

fn schedule_event_clear_all(state: &AppState) -> Result<bool, String> {
    let mut store = state.schedule_events.lock().map_err(|_| "Failed to lock schedule events".to_string())?;
    store.runs_by_conversation.clear();
    Ok(true)
}

#[tauri::command]
async fn list_schedule_runs(
    state: State<'_, AppState>,
    conversation_id: String,
    delegate_id: Option<String>,
    after_event_index: Option<usize>,
) -> Result<Vec<ScheduleRun>, String> {
    let app_state = state.inner().clone();
    // 内存查空后的冷路径要读整份委托会话（`delegate_conversation_store_read`），
    // 重启后第一次打开日程面板就走这里，不能在主线程读。
    offload_blocking("list_schedule_runs", move || {
        schedule_event_list_runs_after_inner(
            &app_state,
            &conversation_id,
            delegate_id.as_deref(),
            after_event_index,
        )
    })
    .await
}

fn schedule_event_estimated_json_bytes(store: &ScheduleEventStore) -> usize {
    estimate_json_bytes(&store.runs_by_conversation)
}

#[cfg(test)]
mod schedule_events_slice_tests {
    use super::*;

    fn sample_schedule_run(event_count: usize) -> ScheduleRun {
        let events = (0..event_count)
            .map(|idx| ScheduleEvent {
                id: format!("ev-{idx}"),
                run_id: "run-1".to_string(),
                conversation_id: "delegate-1".to_string(),
                delegate_id: Some("delegate-1".to_string()),
                root_conversation_id: Some("root-1".to_string()),
                phase: "tool_call".to_string(),
                created_at: "2026-12-04T07:00:00Z".to_string(),
                elapsed_ms: idx as u64,
                success: None,
                detail: serde_json::json!({ "idx": idx }),
            })
            .collect();
        ScheduleRun {
            run_id: "run-1".to_string(),
            conversation_id: "delegate-1".to_string(),
            delegate_id: Some("delegate-1".to_string()),
            root_conversation_id: Some("root-1".to_string()),
            trace_id: None,
            scene: "delegate".to_string(),
            request_format: String::new(),
            provider: String::new(),
            model: "test-model".to_string(),
            base_url: String::new(),
            headers: Vec::new(),
            tools: None,
            status: "running".to_string(),
            started_at: "2026-12-04T07:00:00Z".to_string(),
            updated_at: "2026-12-04T07:00:01Z".to_string(),
            elapsed_ms: 1000,
            request_count: 1,
            tool_call_count: event_count,
            last_tool_name: None,
            last_model_name: None,
            events,
            started_instant: None,
        }
    }

    #[test]
    fn clone_schedule_run_with_events_after_should_return_requested_slice() {
        let run = sample_schedule_run(5);

        let full = clone_schedule_run_with_events_after(&run, None);
        assert_eq!(full.events.len(), 5);

        let tail = clone_schedule_run_with_events_after(&run, Some(3));
        assert_eq!(tail.events.len(), 2);
        assert_eq!(tail.events[0].id, "ev-3");
        assert_eq!(tail.events[1].id, "ev-4");

        let empty_tail = clone_schedule_run_with_events_after(&run, Some(5));
        assert!(empty_tail.events.is_empty());

        let reset_fallback = clone_schedule_run_with_events_after(&run, Some(9));
        assert_eq!(reset_fallback.events.len(), 5);
    }
}
