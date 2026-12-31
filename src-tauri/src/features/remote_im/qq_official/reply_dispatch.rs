fn qq_reply_mode(channel: &RemoteImChannelConfig, contact: &RemoteImContact) -> QqReplyMode {
    let default = match contact.remote_contact_type.as_str() {
        "guild" => channel.qq_scenes.guild.reply_mode,
        "group" => channel.qq_scenes.group.reply_mode,
        _ => return QqReplyMode::Direct,
    };
    qq_scene_override(channel, contact)
        .and_then(|item| item.reply_mode)
        .unwrap_or(default)
}

fn qq_start_reply_delegate(state: &AppState, event: ChatPendingEvent) -> Result<(), String> {
    if let Some((source, task_id)) = qq_claim_reply_event(state, &event)? {
        qq_spawn_reply_delegate(state, event, source, task_id);
    }
    Ok(())
}

fn qq_claim_reply_event(state: &AppState, event: &ChatPendingEvent)
    -> Result<Option<(RemoteImActivationSource, String)>, String> {
    let events = std::slice::from_ref(event);
    let sources = collect_remote_im_sources_matching(events, &[event.activate_assistant], |_| true);
    let [source] = sources.as_slice() else {
        return Err(QQ_MISSING_EVENT.into());
    };
    if source.platform != RemoteImPlatform::QqOfficial
        || !matches!(source.remote_contact_type.as_str(), "group" | "guild")
        || qq_check_activation(state, &event.conversation_id, events, &sources)?
    {
        return Err(QQ_MISSING_EVENT.into());
    }
    Ok(qq_claim_reply_task(state, source)?.map(|id| (source.clone(), id)))
}

fn qq_spawn_reply_delegate(state: &AppState, event: ChatPendingEvent, source: RemoteImActivationSource, task_id: String) {
    let state = state.clone();
    // 不写入主会话运行时槽。后续每一步只使用这条消息的来源。
    tauri::async_runtime::spawn(async move {
        let result = qq_run_reply_delegate(&state, &event, &source, &task_id).await;
        if let Err(err) = qq_finish_reply_delegate(&state, &event, &source, &task_id, result).await {
            runtime_log_warn(format!("[QQ] 委托结果记账失败 任务={task_id} 错误={err}"));
        }
    });
}

async fn qq_finish_reply_delegate(
    state: &AppState,
    event: &ChatPendingEvent,
    source: &RemoteImActivationSource,
    task_id: &str,
    result: Result<String, String>,
) -> Result<(), String> {
    use QqReplyDelivery::{Failed, Sent, Unknown};
    let (answer, delivery, reason) = match result {
        Err(err) => {
            runtime_log_warn(format!("[QQ] 委托执行失败 任务={task_id} 错误={err}"));
            (String::new(), Failed, "委托执行失败")
        }
        Ok(answer) => {
            let (delivery, reason) = match remote_im_auto_send_typed(state, source, &answer, None).await {
                Ok(Some(_)) => (Sent, ""),
                Ok(None) => (Failed, "没有可发送的回答"),
                Err(err) => match err.kind {
                    RemoteImSdkSendErrorKind::Uncertain => (Unknown, "未收到完整发送确认"),
                    RemoteImSdkSendErrorKind::DefinitelyNotSent => (Failed, "发送条件不满足或平台拒绝"),
                },
            };
            (answer, delivery, reason)
        }
    };
    // 发送已经结束，只重试幂等的本地追加，绝不重新进入发送路径。
    for delay in [100, 500] {
        match qq_record_delegate_result(state, event, source, task_id, &answer, delivery, reason).await {
            Ok(()) => return Ok(()),
            Err(err) => runtime_log_warn(format!("[QQ] 委托记账失败，稍后补写 任务={task_id} 错误={err}")),
        }
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
    }
    qq_record_delegate_result(state, event, source, task_id, &answer, delivery, reason).await
}
