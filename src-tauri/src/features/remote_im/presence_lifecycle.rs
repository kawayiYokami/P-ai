fn remote_im_mark_contact_present(
    state: &AppState,
    contact_id: &str,
    patience_seconds: u64,
    reason: &str,
) -> Result<(), String> {
    let contact = state_service_get_remote_im_contact(state, contact_id)?
        .ok_or_else(|| format!("远程联系人不存在：{contact_id}"))?;
    let mut states = lock_remote_im_contact_runtime_states(state)?;
    remote_im_apply_contact_runtime_state(
        &mut states,
        &contact,
        reason,
        Some(patience_seconds),
        |runtime| {
            runtime.presence_state = RemoteImPresenceState::Present;
            runtime.last_presence_at = Some(now_iso());
            runtime.consecutive_no_reply_count = 0;
        },
    );
    drop(states);
    remote_im_emit_contact_dashboard_snapshot(state, contact_id);
    Ok(())
}

fn remote_im_mark_contact_present_and_schedule(
    state: &AppState,
    contact_id: &str,
    patience_seconds: u64,
    reason: &str,
) -> Result<(), String> {
    remote_im_mark_contact_present(state, contact_id, patience_seconds, reason)?;
    remote_im_schedule_presence_timeout(state, contact_id, patience_seconds)
}

/// 联系人的专家会话是否仍在应答：运行态非 Idle，或还有排队的引导消息。
/// 离场超时与仪表盘「应答中」共用这一条判据。
fn remote_im_contact_expert_is_replaying(state: &AppState, contact: &RemoteImContact) -> bool {
    let Some(conversation_id) = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    match read_conversation_runtime_snapshot(state, conversation_id) {
        Ok(snapshot) => {
            snapshot.runtime_state != MainSessionState::Idle || snapshot.has_pending_queue
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 专家应答判据降级 原因=读取专家会话运行态失败 会话={} 详情={}",
                conversation_id, err
            ));
            false
        }
    }
}

fn remote_im_schedule_presence_timeout(
    state: &AppState,
    contact_id: &str,
    patience_seconds: u64,
) -> Result<(), String> {
    let expected_presence_at = lock_remote_im_contact_runtime_states(state)?
        .get(contact_id)
        .and_then(|runtime| runtime.last_presence_at.clone())
        .unwrap_or_else(now_iso);
    let state_clone = state.clone();
    let contact_id = contact_id.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(patience_seconds)).await;
        // 专家会话仍在应答就不离场，等专家自然收口，避免状态在应答中途被置成 Away。
        let contact = state_service_get_remote_im_contact(&state_clone, &contact_id)
            .ok()
            .flatten();
        let Some(contact) = contact else {
            return;
        };
        if remote_im_contact_expert_is_replaying(&state_clone, &contact) {
            runtime_log_info(format!(
                "[远程IM] 离场跳过 原因=专家会话仍在应答 会话={}",
                contact.bound_conversation_id.as_deref().unwrap_or("")
            ));
            return;
        }
        {
            let Ok(mut states) = lock_remote_im_contact_runtime_states(&state_clone) else {
                return;
            };
            let still_present = states
                .get(&contact_id)
                .map(|runtime| {
                    runtime.presence_state == RemoteImPresenceState::Present
                        && runtime.last_presence_at.as_deref() == Some(expected_presence_at.as_str())
                })
                .unwrap_or(false);
            if !still_present {
                return;
            }
            remote_im_apply_contact_runtime_state(
                &mut states,
                &contact,
                "耐心超时",
                None,
                |runtime| {
                    runtime.presence_state = RemoteImPresenceState::Away;
                },
            );
        }
        remote_im_emit_contact_dashboard_snapshot(&state_clone, &contact_id);
    });
    Ok(())
}

