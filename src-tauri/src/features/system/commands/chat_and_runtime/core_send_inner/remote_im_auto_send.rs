fn remote_im_is_reply_decision_action(action: &str) -> bool {
    matches!(
        action.trim().to_ascii_lowercase().as_str(),
        "reply_async" | "send_async"
    )
}

#[derive(Debug, Clone)]
struct RemoteImReplyDecisionSummary {
    action: String,
    target: Option<RemoteImReplyTarget>,
}

fn remote_im_extract_reply_decision_from_tool_history(
    _events: &[Value],
) -> Option<RemoteImReplyDecisionSummary> {
    None
}

fn remote_im_message_has_reply_decision(message: &ChatMessage) -> bool {
    if let Some(action) = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("remoteImDecision"))
        .and_then(|value| value.get("action"))
        .and_then(Value::as_str)
    {
        if remote_im_is_reply_decision_action(action) {
            return true;
        }
    }
    message
        .tool_call
        .as_ref()
        .and_then(|events| remote_im_extract_reply_decision_from_tool_history(events))
        .map(|summary| summary.action)
        .is_some()
}

fn remote_im_activation_source_summary_line(source: &RemoteImActivationSource) -> String {
    let mut parts = vec![
        format!("channel_id={}", source.channel_id.trim()),
        format!("contact_id={}", source.remote_contact_id.trim()),
    ];
    if !source.remote_contact_name.trim().is_empty() {
        parts.push(format!("contact_name={}", source.remote_contact_name.trim()));
    }
    if !source.remote_contact_type.trim().is_empty() {
        parts.push(format!("contact_type={}", source.remote_contact_type.trim()));
    }
    parts.join(" | ")
}

fn build_remote_im_activation_runtime_block(
    sources: &[RemoteImActivationSource],
    ui_language: &str,
) -> Option<String> {
    if sources.is_empty() {
        return None;
    }
    let source_lines = sources
        .iter()
        .map(|source| remote_im_activation_source_summary_line(source))
        .collect::<Vec<_>>()
        .join("\n");
    let block = match (ui_language.trim(), sources.len()) {
        ("en-US", 1) => format!(
            "This round was activated by exactly one remote IM source, and this round is now bound to that current contact.\n{}\nThe system may automatically send your final assistant reply to the bound current contact at the end of this round.",
            source_lines
        ),
        ("en-US", _) => format!(
            "This round was activated by multiple remote IM sources.\n{}\nThe system will not auto-send any final reply in this round.\nDo not send anything outward in this round unless a later stage narrows the target to one current contact.",
            source_lines
        ),
        ("zh-TW", 1) => format!(
            "本輪由唯一一個遠端 IM 來源啟動，且本輪已綁定該目前聯絡人。\n{}\n系統可能會在本輪結束後自動將最終回覆發送給本輪綁定聯絡人。",
            source_lines
        ),
        ("zh-TW", _) => format!(
            "本輪由多個遠端 IM 來源共同啟動。\n{}\n系統不會自動外發本輪最終回覆。\n此時不要對外發送任何內容，應等待後續流程先收斂到唯一目前聯絡人。",
            source_lines
        ),
        (_, 1) => format!(
            "本轮由唯一一个远程 IM 来源激活，且本轮已绑定该当前联系人。\n{}\n系统可能会在本轮结束后自动将最终回复发送给本轮绑定联系人。",
            source_lines
        ),
        _ => format!(
            "本轮由多个远程 IM 来源共同激活。\n{}\n系统不会自动外发本轮最终回复。\n此时不要对外发送任何内容，应等待后续流程先收敛到唯一当前联系人。",
            source_lines
        ),
    };
    Some(prompt_xml_block("remote im runtime activation", block))
}

fn resolve_remote_im_auto_send_target(
    assistant_text: &str,
    activation_sources: &[RemoteImActivationSource],
    is_remote_reply_delegate: bool,
) -> Result<Option<RemoteImActivationSource>, String> {
    if !is_remote_reply_delegate {
        return Ok(None);
    }
    if activation_sources.is_empty() {
        return Ok(None);
    }
    if activation_sources.len() >= 2 {
        return Ok(None);
    }
    if assistant_text.trim().is_empty() {
        return Ok(None);
    }
    Ok(activation_sources.first().cloned())
}

fn effective_bound_remote_im_activation_source(
    runtime_context: Option<&RuntimeContext>,
    activation_sources: &[RemoteImActivationSource],
) -> Option<RemoteImActivationSource> {
    runtime_context
        .and_then(|context| context.bound_remote_im_activation_source.clone())
        .or_else(|| resolve_bound_remote_im_activation_source(activation_sources))
}

fn remote_im_trim_conversation_for_qa_mode(conversation: &Conversation) -> Conversation {
    let last_processed_index = conversation
        .messages
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, message)| {
            if message.role.trim() == "assistant" && remote_im_message_has_reply_decision(message) {
                Some(index)
            } else {
                None
            }
        });

    let Some(boundary_index) = last_processed_index else {
        return conversation.clone();
    };

    let mut trimmed = conversation.clone();
    trimmed.messages = conversation
        .messages
        .iter()
        .skip(boundary_index + 1)
        .cloned()
        .collect();
    trimmed
}

fn conversation_upsert_final_assistant_message(
    conversation: &mut Conversation,
    current_agent_id: &str,
    assistant_message: ChatMessage,
    now: &str,
) -> Result<ChatMessage, String> {
    let target_id = assistant_message.id.trim();
    if target_id.is_empty() {
        return Err("assistantMessageId is required.".to_string());
    }
    let target_idx = conversation
        .messages
        .iter()
        .rposition(|message| message.id.trim() == target_id)
        .ok_or_else(|| format!("目标 assistant message 不存在：{target_id}"))?;
    let existing = conversation
        .messages
        .get_mut(target_idx)
        .ok_or_else(|| format!("目标 assistant message 不存在：{target_id}"))?;
    if existing.role.trim() != "assistant" {
        return Err(format!(
            "目标消息不是 assistant，assistantMessageId={target_id}"
        ));
    }
    let existing_agent_id = existing
        .speaker_agent_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default();
    if existing_agent_id != current_agent_id.trim() {
        return Err(format!(
            "目标 assistant message 的 speaker_agent_id 不匹配，assistantMessageId={}，expectedAgentId={}，actualAgentId={}",
            target_id,
            current_agent_id.trim(),
            existing_agent_id
        ));
    }
    let existing_id = existing.id.clone();
    let existing_created_at = existing.created_at.clone();
    let existing_tool_call = existing.tool_call.take();
    *existing = assistant_message;
    existing.id = existing_id;
    existing.created_at = existing_created_at;
    if existing
        .tool_call
        .as_ref()
        .map(|items| items.is_empty())
        .unwrap_or(true)
    {
        existing.tool_call = existing_tool_call;
    }
    conversation.updated_at = now.to_string();
    conversation.last_assistant_at = Some(now.to_string());
    Ok(existing.clone())
}

fn remote_im_contact_bound_to_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<RemoteImContact>, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(None);
    }
    let conn = state_db_open(&state.data_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT config_json FROM remote_im_contacts
         WHERE json_extract(config_json, '$.boundConversationId') = ?1 LIMIT 2",
        )
        .map_err(|err| format!("准备查询会话绑定失败：{err}"))?;
    let mut rows = stmt
        .query(rusqlite::params![conversation_id])
        .map_err(|err| format!("查询会话绑定失败：{err}"))?;
    let Some(row) = rows
        .next()
        .map_err(|err| format!("读取会话绑定失败：{err}"))?
    else {
        return Ok(None);
    };
    let json: String = row
        .get(0)
        .map_err(|err| format!("读取会话联系人失败：{err}"))?;
    if rows
        .next()
        .map_err(|err| format!("检查会话绑定失败：{err}"))?
        .is_some()
    {
        return Err("会话绑定了多个联系人，无法确定唯一目标".into());
    }
    deserialize_remote_im_contact(&conn, &json).map(Some)
}

/// 绑定只能核对身份；消息 ID 和来源板块只能由本轮入站事件提供。
fn qq_check_remote_source(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    conversation_id: &str,
    source: &RemoteImActivationSource,
) -> Result<(), String> {
    if !qq_contact_enabled(channel, contact) {
        return Err("QQ 机器人、场景或联系人已停用".into());
    }
    if source.platform != RemoteImPlatform::QqOfficial
        || source.channel_id != contact.channel_id
        || source.remote_contact_type != contact.remote_contact_type
        || source.remote_contact_id != contact.remote_contact_id
        || source.qq_conversation_id.as_deref() != Some(conversation_id.trim())
        || conversation_id.trim().is_empty()
        || contact.bound_conversation_id.as_deref().map(str::trim) != Some(conversation_id.trim())
    {
        return Err("本轮 QQ 来源与当前绑定不符".into());
    }
    if source
        .qq_message_id
        .as_deref()
        .is_none_or(|id| id.trim().is_empty())
    {
        return Err("本轮缺少 QQ 触发消息 ID".into());
    }
    match (
        source.remote_contact_type.as_str(),
        source.qq_board_id.as_deref(),
    ) {
        ("private" | "group", None) => Ok(()),
        ("guild", Some(board))
            if qq_query_id(board).is_ok() && qq_board_event_allowed(channel, contact, board, source.qq_message_id.as_deref()) =>
        {
            Ok(())
        }
        _ => Err("本轮没有唯一且获准的 QQ 来源板块".into()),
    }
}

fn resolve_remote_im_auto_send_source(
    state: &AppState,
    conversation_id: &str,
    is_remote_im_contact_conversation: bool,
) -> Result<Option<RemoteImActivationSource>, String> {
    if !is_remote_im_contact_conversation {
        return Ok(None);
    }
    let Some(contact) = remote_im_contact_bound_to_conversation(state, conversation_id)? else {
        return Ok(None);
    };
    if contact.platform != RemoteImPlatform::QqOfficial {
        return Ok(Some(RemoteImActivationSource {
            qq_board_id: None,
            qq_message_id: None,
            qq_conversation_id: None,
            channel_id: contact.channel_id,
            platform: contact.platform,
            remote_contact_type: contact.remote_contact_type,
            remote_contact_id: contact.remote_contact_id,
            remote_contact_name: contact.remote_contact_name,
        }));
    }
    let sources = get_conversation_remote_im_activation_sources(state, conversation_id)?;
    if sources.is_empty() {
        return Ok(None);
    }
    let config = state_read_config_cached(state)?;
    let checked = (|| {
        let source =
            resolve_bound_remote_im_activation_source(&sources).ok_or("本轮 QQ 来源不唯一")?;
        let channel =
            remote_im_channel_by_id(&config, &contact.channel_id).ok_or("QQ 渠道已删除")?;
        qq_check_remote_source(channel, &contact, conversation_id, &source)?;
        Ok::<_, String>(source)
    })();
    // 失去外发权限不应打断本机对话。
    match checked {
        Ok(source) => Ok(Some(source)),
        Err(reason) => {
            remote_im_append_contact_log(
                &contact,
                "warn",
                format!("[远程IM] 跳过自动回复：{reason}"),
            );
            Ok(None)
        }
    }
}

fn remote_im_contact_tool_history_events(
    tool_name: &str,
    args_value: Value,
    tool_result: &str,
) -> Vec<Value> {
    let tool_call_id = format!("{}_auto_{}", tool_name, Uuid::new_v4());
    vec![
        serde_json::json!({
            "role": "assistant",
            "content": Value::Null,
            "tool_calls": [{
                "id": tool_call_id,
                "type": "function",
                "function": {
                    "name": tool_name,
                    "arguments": args_value
                }
            }]
        }),
        serde_json::json!({
            "role": "tool",
            "tool_call_id": tool_call_id,
            "content": tool_result
        }),
    ]
}

// ==================== 图像回退 ====================

const IMAGE_FALLBACK_RECENT_USER_MESSAGE_LIMIT: usize = 7;

/// 外发正文的表情库归属人格：优先取消息说话人，取不到时退回联系人会话的当前人格。
///
/// 表情库按人格私有，人格为空等于整条表情通道失效——`:表情名:` 会原样发给对方。
/// 逐轮外发是正文产出点直接发出的，不携带 assistant 消息，所以这个兜底是常规路径，
/// 不是异常路径：远程应答里「发消息的人格」就是这个联系人会话的人格。
fn remote_im_outbound_speaker_agent_id(
    state: &AppState,
    contact: &RemoteImContact,
    assistant_message: Option<&ChatMessage>,
) -> Option<String> {
    assistant_message
        .and_then(|message| message.speaker_agent_id.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            contact
                .bound_conversation_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .and_then(|conversation_id| {
                    conversation_service_v2()
                        .get_conversation_meta(state, conversation_id)
                        .ok()
                        .map(|meta| meta.agent_id.trim().to_string())
                })
                .filter(|value| !value.is_empty())
        })
}

fn qq_reply_delivery(
    contact: &RemoteImContact,
    source: &RemoteImActivationSource,
) -> Result<RemoteImContact, String> {
    let mut delivery = contact.clone();
    if contact.remote_contact_type == "guild" {
        delivery.remote_contact_id = source.qq_board_id.clone().ok_or("本轮没有唯一来源板块")?;
        delivery.remote_contact_type = "channel".into();
    }
    Ok(delivery)
}

async fn remote_im_auto_send_assistant_reply_to_source(
    state: &AppState,
    source: &RemoteImActivationSource,
    assistant_text: &str,
    assistant_message: Option<&ChatMessage>,
) -> Result<Option<(String, Vec<Value>)>, String> {
    remote_im_auto_send_typed(state, source, assistant_text, assistant_message).await.map_err(|err| err.message)
}

async fn remote_im_auto_send_typed(
    state: &AppState,
    source: &RemoteImActivationSource,
    assistant_text: &str,
    assistant_message: Option<&ChatMessage>,
) -> Result<Option<(String, Vec<Value>)>, RemoteImSdkSendError> {
    let message_text = if let Some(message) = assistant_message {
        message
            .parts
            .iter()
            .find_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .unwrap_or(assistant_text)
    } else {
        assistant_text
    };
    let config = state_read_config_cached(state)?;
    let channel = remote_im_channel_by_id(&config, &source.channel_id)
        .ok_or_else(|| "自动发送目标渠道不存在或已删除".to_string())?
        .clone();
    if !channel.enabled {
        return Err("自动发送目标渠道未启用".to_string().into());
    }
    let contact = state_service_find_remote_im_contact_by_identity(
        state,
        &source.channel_id,
        &source.remote_contact_type,
        &source.remote_contact_id,
    )?
    .ok_or_else(|| {
        format!(
            "未找到自动发送目标联系人：{}",
            remote_im_activation_source_log_label(source)
        )
    })?;
    let qq = source.platform == RemoteImPlatform::QqOfficial;
    if qq {
        qq_check_remote_source(
            &channel,
            &contact,
            source.qq_conversation_id.as_deref().unwrap_or_default(),
            source,
        )?;
    } else if !contact.allow_send {
        return Err(format!(
            "联系人“{}”未开启发送",
            remote_im_contact_log_label(&contact)
        ).into());
    }
    if remote_im_contact_is_muted(state, &contact.id)? {
        return Err(format!(
            "联系人“{}”处于闭嘴状态，已拦截外发",
            remote_im_contact_log_label(&contact)
        ).into());
    }
    let outbound_text = message_text.trim().to_string();
    if outbound_text.is_empty() {
        return Ok(None);
    }
    let is_group_contact = contact
        .remote_contact_type
        .trim()
        .eq_ignore_ascii_case("group");
    if is_group_contact {
        // 外发即扣能量：不看发送结果，扣成负数也照扣，负数只影响下一轮非点名巡检。
        // 扣能失败也不阻止外发。
        if let Err(err) = remote_im_apply_group_reply_energy_cost(state, &contact, &outbound_text) {
            runtime_log_warn(format!("[远程IM] 扣能失败，外发照常进行 错误={}", err));
        }
    }
    // 频道回复直接构造纯文本，不读取表情库，也不把本机文件或图片转成媒体。
    let content = if qq && (contact.remote_contact_type == "guild" || (is_group_contact && assistant_message.is_none())) {
        vec![serde_json::json!({"type": "text", "text": outbound_text})]
    } else if let Some(segments) = assistant_message
        .map(|message| {
            resolve_text_and_meme_annotations_to_inline_segments(
                state,
                message_text,
                message.meme_annotations.as_deref(),
            )
        })
        .transpose()?
        .flatten()
    {
        inline_segments_to_remote_im_content_items(&segments).await?
    } else {
        let speaker_agent_id =
            remote_im_outbound_speaker_agent_id(state, &contact, assistant_message);
        remote_im_build_text_content_items(
            state,
            speaker_agent_id.as_deref().unwrap_or(""),
            &outbound_text,
        )
        .await?
    };
    // 表情解析可能跨过设置变更。异步外发只复核最新范围，绝不改用下一轮的消息。
    let (channel, contact) = if qq {
        let state = state.clone();
        let id = contact.id.clone();
        // 重读联系人配置需要访问本地存储。
        tokio::task::spawn_blocking(move || {
            let config = state_read_config_cached(&state)?;
            let current =
                state_service_get_remote_im_contact(&state, &id)?.ok_or("QQ 联系人已删除")?;
            let latest =
                remote_im_channel_by_id(&config, &current.channel_id).ok_or("QQ 渠道已删除")?;
            if latest.credentials != channel.credentials {
                return Err("QQ 机器人配置已变更，未发送".to_string());
            }
            Ok((latest.clone(), current))
        })
        .await
        .map_err(|e| e.to_string())??
    } else {
        (channel, contact)
    };
    let send_result = match remote_im_send_content_typed(
        state,
        &channel,
        &contact,
        content,
        false,
        "reply_async",
        Some(source),
    )
    .await
    {
        Ok(result) => result,
        Err(send_error) => {
            // 外发失败不分类：不重试、不降级、不换通道、不写状态，只记一行日志，调度继续。
            runtime_log_warn(format!(
                "[远程IM] 自动发送 外发失败，只记日志不重试 渠道={} 异常={}",
                source.channel_id, send_error.message
            ));
            return Err(send_error);
        }
    };
    if is_group_contact {
        // 成功只记时间戳，供回复冷却使用；扣能量已经在外发前完成。
        if let Err(err) = remote_im_mark_group_reply_success(state, &contact) {
            runtime_log_warn(format!("[远程IM] 成功时间戳落盘失败 错误={}", err));
        }
    }
    let tool_result = tool_value_readable_text(&send_result);
    let args_value = serde_json::json!({
        "text": outbound_text
    });
    Ok(Some((
        "reply_async".to_string(),
        remote_im_contact_tool_history_events("remote_im_auto_send", args_value, &tool_result),
    )))
}

fn remote_im_auto_send_log_labels(
    state: &AppState,
    source: &RemoteImActivationSource,
) -> (String, String) {
    let channel_label = state_read_config_cached(state)
        .ok()
        .and_then(|config| remote_im_channel_by_id(&config, &source.channel_id).cloned())
        .map(|channel| {
            let name = channel.name.trim();
            if name.is_empty() {
                "当前渠道".to_string()
            } else {
                name.to_string()
            }
        })
        .unwrap_or_else(|| "当前渠道".to_string());
    let contact_label = state_service_list_remote_im_contacts(state, None)
        .ok()
        .and_then(|contacts| {
            contacts
                .iter()
                .find(|contact| {
                    contact.channel_id == source.channel_id
                        && contact.remote_contact_type == source.remote_contact_type
                        && contact.remote_contact_id == source.remote_contact_id
                })
                .map(remote_im_contact_log_label)
        })
        .unwrap_or_else(|| remote_im_activation_source_log_label(source));
    (channel_label, contact_label)
}

/// 中间正文中途直接外发（对齐 angel_heart：中途消息实时发出、不落会话历史）。
/// 纯发送、不更新 reply decision、不做群聊派发，最终回复仍由既有完成点统一外发一次。
fn spawn_remote_im_auto_send_intermediate_text(
    state: AppState,
    activation_source: RemoteImActivationSource,
    assistant_text: String,
) {
    tauri::async_runtime::spawn(async move {
        remote_im_writeback_group_intermediate_to_secretary(
            &state,
            &activation_source,
            &assistant_text,
        )
        .await;
        let (channel_label, contact_label) =
            remote_im_auto_send_log_labels(&state, &activation_source);
        let reply_preview = remote_im_preview_text(&assistant_text, 100);
        match remote_im_auto_send_assistant_reply_to_source(
            &state,
            &activation_source,
            &assistant_text,
            None,
        )
        .await
        {
            // 发送成功由外发函数自己写「[外发] 完成」，这里不重复记一行。
            Ok(Some(_)) => {}
            Ok(None) => {
                runtime_log_info(format!(
                    "[远程IM] 中间外发 跳过 渠道={} 联系人={contact_label} 原因=空回复",
                    channel_label
                ));
            }
            Err(err) => {
                runtime_log_warn(format!(
                    "[远程IM] 中间外发 失败 渠道={} 联系人={contact_label} 内容={} 异常={}",
                    channel_label, reply_preview, err
                ));
            }
        }
    });
}

