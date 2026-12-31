/// 只读历史只能从当前实际绑定进入；不能按旧根键找回已解绑的会话。
fn qq_history_parent(
    state: &AppState,
    contact: &RemoteImContact,
) -> Result<ConversationMetaView, String> {
    if contact.platform != RemoteImPlatform::QqOfficial
        || !matches!(contact.remote_contact_type.as_str(), "group" | "guild")
    {
        return Err("仅 QQ 频道和群聊支持查看历史消息。".into());
    }
    let parent_id = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or("该联系人已解绑，无法访问历史消息。")?;
    let service = conversation_service_v2();
    let parent = service.get_conversation_meta(state, parent_id)?;
    if !service.conversation_meta_is_unarchived_meta_view(&parent)
        || !parent.is_remote_im_contact
        || parent.root_conversation_id.as_deref()
            != Some(remote_im_contact_conversation_key(contact).as_str())
    {
        return Err("该会话已归档或绑定已变化，无法访问历史消息。".into());
    }
    Ok(parent)
}

/// 在投递前记录已受理的频道原文。保留本地消息 ID，不改待投递的主会话消息。
async fn qq_store_claimed_guild_history<F, Fut>(
    state: &AppState,
    event: &ChatPendingEvent,
    source: &RemoteImActivationSource,
    mut append: F,
) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    if append().await.is_ok() {
        return Ok(());
    }
    // 只重试历史追加。失败可能源于解绑，继续应答前必须复核当前授权，不再认领。
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    if let Err(err) = append().await {
        runtime_log_warn(format!(
            "[QQ] 频道历史写入失败 会话={} 错误={err}",
            event.conversation_id
        ));
    }
    let app = state.clone();
    let event = event.clone();
    let source = source.clone();
    tokio::task::spawn_blocking(move || {
        qq_check_activation(
            &app,
            &event.conversation_id,
            std::slice::from_ref(&event),
            &[source],
        )
        .map(|_| ())
    })
    .await
    .map_err(|err| err.to_string())?
}

async fn qq_append_guild_history(
    state: &AppState,
    contact: &RemoteImContact,
    message: &ChatMessage,
) -> Result<(), String> {
    if contact.platform != RemoteImPlatform::QqOfficial
        || contact.remote_contact_type != "guild"
        || message.role != "user"
    {
        return Err("只能记录 QQ 频道收到的成员消息。".into());
    }
    let app = state.clone();
    let contact = contact.clone();
    let mut original = message.clone();
    // 查当前绑定、建侧会话和媒体外部化都涉及磁盘 I/O。
    let prepared = tokio::task::spawn_blocking(move || {
        let current = state_service_get_remote_im_contact(&app, &contact.id)?
            .ok_or("该频道已解绑，无法记录历史消息。")?;
        if current.bound_conversation_id != contact.bound_conversation_id
            || remote_im_contact_conversation_key(&current)
                != remote_im_contact_conversation_key(&contact)
        {
            return Err("频道绑定已变化，无法记录历史消息。".to_string());
        }
        let parent = qq_history_parent(&app, &current)?;
        let history_id =
            remote_im_resolve_or_create_secretary_conversation(&app, &parent.id, &current)?;
        // 上一次可能已落盘，仅后续的元数据更新失败。按本地消息号避免重复追加。
        let paths = message_store::message_store_paths(&app.data_path, &history_id)?;
        if message_store::chat_store_read_message_sequence(&paths, &original.id)?.is_some() {
            return Ok(None);
        }
        if let Some(origin) = original
            .provider_meta
            .as_mut()
            .and_then(|meta| meta.get_mut("origin"))
            .and_then(Value::as_object_mut)
        {
            origin.insert("conversation_id".into(), Value::String(history_id.clone()));
        }
        externalize_message_parts_to_media_refs(&mut original.parts, &app.data_path, &history_id)?;
        Ok(Some((history_id, original)))
    })
    .await
    .map_err(|err| format!("准备频道历史消息失败：{err}"))??;
    let Some((history_id, original)) = prepared else {
        return Ok(());
    };
    conversation_service_v2()
        .append_remote_im_user_message(state, &history_id, &original)
        .await?;
    Ok(())
}

/// 只展示已发送的正文和附件名，不复制本地路径、媒体数据或下载链接。
fn qq_sent_history_text(payload: &Value) -> String {
    let mut parts = Vec::new();
    for item in payload["content"].as_array().into_iter().flatten() {
        let kind = match item["type"].as_str() {
            Some("text") => {
                if let Some(text) = item["text"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    parts.push(text.to_owned());
                }
                continue;
            }
            Some("image") => "图片",
            Some("file") => "文件",
            _ => continue,
        };
        let name = item["name"].as_str().unwrap_or_default();
        let leaf = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
        if leaf.is_empty() || leaf.contains(char::is_control) || name.contains("://") {
            parts.push(format!("[{kind}]"));
        } else {
            parts.push(format!("[{kind}] {leaf}"));
        }
    }
    parts.join("\n")
}

/// 只由 QQ 发送成功的出口调用；写入实际送达的正文，不从专家会话倒推回复内容。
async fn qq_append_sent_history(
    state: &AppState,
    source: &RemoteImActivationSource,
    text: &str,
) -> Result<(), String> {
    if source.platform != RemoteImPlatform::QqOfficial || text.trim().is_empty() {
        return Err("记录 QQ 回复需要已发送的正文。".into());
    }
    let app = state.clone();
    let pending = source.clone();
    // 发送回执可能晚于改绑，按本轮会话反查唯一绑定（SQLite），不改投其他会话。
    let (history_id, agent_id) = tokio::task::spawn_blocking(move || {
        let source = pending;
        let parent_id = source
            .qq_conversation_id
            .as_deref()
            .ok_or("缺少本轮 QQ 会话。")?;
        let contact = remote_im_contact_bound_to_conversation(&app, parent_id)?
            .ok_or("QQ 联系人已解绑，无法记录回复。")?;
        if contact.channel_id != source.channel_id
            || contact.remote_contact_type != source.remote_contact_type
            || contact.remote_contact_id != source.remote_contact_id
        {
            return Err("QQ 来源与当前绑定不符，无法记录回复。".to_string());
        }
        let parent = qq_history_parent(&app, &contact)?;
        let history_id = remote_im_find_secretary_conversation(&app, &parent.id)?
            .ok_or("原历史会话已不存在，无法记录回复。")?;
        Ok((history_id, parent.agent_id))
    })
    .await
    .map_err(|err| format!("定位 QQ 回复历史失败：{err}"))??;
    let mut reply = remote_im_build_secretary_mirrored_assistant_message(
        Some(agent_id),
        vec![MessagePart::Text {
            text: text.to_owned(),
            reasoning_content: None,
        }],
        None,
    )
    .ok_or("QQ 回复正文为空。")?;
    reply.provider_meta = Some(match source.remote_contact_type.as_str() {
        "guild" => serde_json::json!({
            "guildId": source.remote_contact_id,
            "channelId": source.qq_board_id,
            "replyToMessageId": source.qq_message_id,
        }),
        _ => serde_json::json!({
            "groupId": source.remote_contact_id,
            "replyToMessageId": source.qq_message_id,
        }),
    });
    conversation_service_v2()
        .append_message(state, &history_id, &reply)
        .await
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod qq_history_tests;
