// ==================== 定时器命令层 ====================

// 四条命令都会落盘（`timer_store_*`）并可能触发事件推送，全部交给 blocking 线程池，
// 主线程只等结果：读一次定时器要扫目录并校验会话归属，放主线程会卡住消息循环。

#[tauri::command]
async fn timer_list_timers(
    conversation_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<TimerRecord>, String> {
    let app_state = state.inner().clone();
    offload_blocking("timer_list_timers", move || {
        let timers = timer_list_timers_inner(&app_state)?;
        Ok(timer_store_filter_by_conversation(
            timers,
            conversation_id.as_deref(),
        ))
    })
    .await
}

fn timer_list_timers_inner(state: &AppState) -> Result<Vec<TimerRecord>, String> {
    let timers = timer_store_list(&state.data_path)?;
    Ok(timer_store_filter_unknown_conversations(
        &state.data_path,
        timers,
    ))
}

#[tauri::command]
async fn timer_create_timer(
    input: TimerCreateInput,
    state: State<'_, AppState>,
) -> Result<TimerRecord, String> {
    let app_state = state.inner().clone();
    offload_blocking("timer_create_timer", move || {
        timer_create_timer_inner(input, &app_state)
    })
    .await
}

fn timer_create_timer_inner(
    input: TimerCreateInput,
    state: &AppState,
) -> Result<TimerRecord, String> {
    let timer = timer_store_create(state, &input)?;
    timer_scheduler_notify_changed(state);
    timer_publish_changed_event(state, "created", &timer.id, Some(&timer));
    Ok(timer)
}

#[tauri::command]
async fn timer_update_timer(
    input: TimerUpdateInput,
    state: State<'_, AppState>,
) -> Result<TimerRecord, String> {
    let app_state = state.inner().clone();
    offload_blocking("timer_update_timer", move || {
        timer_update_timer_inner(input, &app_state)
    })
    .await
}

fn timer_update_timer_inner(
    input: TimerUpdateInput,
    state: &AppState,
) -> Result<TimerRecord, String> {
    let timer = timer_store_update(state, &input)?;
    timer_scheduler_notify_changed(state);
    timer_publish_changed_event(state, "updated", &timer.id, Some(&timer));
    Ok(timer)
}

#[tauri::command]
async fn timer_delete_timer(
    input: TimerDeleteInput,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_state = state.inner().clone();
    offload_blocking("timer_delete_timer", move || {
        timer_delete_timer_inner(input, &app_state)
    })
    .await
}

fn timer_delete_timer_inner(input: TimerDeleteInput, state: &AppState) -> Result<(), String> {
    timer_store_delete(&state.data_path, &input.timer_id)?;
    timer_scheduler_notify_changed(state);
    timer_publish_changed_event(state, "deleted", input.timer_id.trim(), None);
    Ok(())
}
