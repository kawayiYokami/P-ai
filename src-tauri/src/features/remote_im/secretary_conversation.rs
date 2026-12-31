/// 秘书会话写入被拒时的统一文案：前端直接展示这句话。
const REMOTE_IM_SECRETARY_READ_ONLY_MESSAGE: &str = "秘书会话只读，不能对话";

/// 会话是不是秘书会话（只读）：父会话为远程联系人会话、自身是追问会话且没有队伍身份。
///
/// 与快照下发给前端的 `read_only` 同一判据；只在写入口调用，读路径不再判一遍。
/// 元数据读不出（含委托运行时会话等不在会话库里的 id）一律按非秘书处理，
/// 让原有流程自己报它该报的错误。
fn remote_im_conversation_is_read_only_secretary(
    state: &AppState,
    conversation_id: &str,
) -> bool {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return false;
    }
    let Ok(conversation) = conversation_service_v2().get_conversation_meta(state, conversation_id)
    else {
        return false;
    };
    if conversation.conversation_kind.trim() != CONVERSATION_KIND_SIDE_CHAT
        || conversation.team.membership.is_some()
    {
        return false;
    }
    let Some(parent_conversation_id) = conversation
        .parent_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    conversation_service_v2()
        .get_conversation_meta(state, parent_conversation_id)
        .map(|parent| parent.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT)
        .unwrap_or(false)
}

/// 秘书会话的直接写入一律拒掉（发送、提交、@ 派发、调度目标）。
fn remote_im_reject_secretary_write_target(
    state: &AppState,
    conversation_id: &str,
) -> Result<(), String> {
    if remote_im_conversation_is_read_only_secretary(state, conversation_id) {
        return Err(REMOTE_IM_SECRETARY_READ_ONLY_MESSAGE.to_string());
    }
    Ok(())
}

/// 发送请求的会话目标若是秘书会话就拒掉；会话 id 缺失交给原流程自己报错。
fn remote_im_reject_secretary_send_request(
    state: &AppState,
    session: Option<&SessionSelector>,
) -> Result<(), String> {
    let Some(conversation_id) = session
        .and_then(|session| session.conversation_id.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(());
    };
    remote_im_reject_secretary_write_target(state, conversation_id)
}

/// 秘书会话：挂在远程联系人（专家）会话下的只读流水仓。
///
/// 沿用追问会话的实体形态（SIDE_CHAT + `parent_conversation_id`），不新造会话类型；
/// 身份判据是「父会话为 REMOTE_IM_CONTACT 且子会话没有队伍身份」——用户追问的父会话
/// 必须是普通 CHAT，队员一定带 `team.membership`，两者都不会落进这条判据。
fn remote_im_find_secretary_conversation(
    state: &AppState,
    expert_conversation_id: &str,
) -> Result<Option<String>, String> {
    let expert_conversation_id = expert_conversation_id.trim();
    if expert_conversation_id.is_empty() {
        return Ok(None);
    }
    let expert = conversation_service_v2()
        .get_conversation_meta(state, expert_conversation_id)?;
    if expert.conversation_kind.trim() != CONVERSATION_KIND_REMOTE_IM_CONTACT {
        return Ok(None);
    }
    for child_id in &expert.child_conversation_ids {
        let Ok(child) = conversation_service_v2().get_conversation_meta(state, child_id) else {
            continue;
        };
        if child.conversation_kind.trim() == CONVERSATION_KIND_SIDE_CHAT
            && child.team.membership.is_none()
            && conversation_service_v2().conversation_meta_is_unarchived_meta_view(&child)
            && child.parent_conversation_id.as_deref().map(str::trim)
                == Some(expert_conversation_id)
        {
            return Ok(Some(child.id.clone()));
        }
    }
    Ok(None)
}

/// 取远程联系人的只读流水仓；没有就建一个。群聊用于秘书巡检，频道只存历史。
///
/// 挂接与创建都走既有的追问会话实现（`side_chat_*`），固定标题避免触发自动标题。
pub(crate) fn remote_im_resolve_or_create_secretary_conversation(
    state: &AppState,
    expert_conversation_id: &str,
    contact: &RemoteImContact,
) -> Result<String, String> {
    let expert_conversation_id = expert_conversation_id.trim();
    if expert_conversation_id.is_empty() {
        return Err("专家会话 id 为空".to_string());
    }
    let sync_lock = remote_im_contact_conversation_sync_lock(state, &contact.id);
    let _sync_guard = match sync_lock.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            runtime_log_warn("[远程IM] 联系人会话同步锁中毒，已恢复".to_string());
            poisoned.into_inner()
        }
    };
    if let Some(existing) = remote_im_find_secretary_conversation(state, expert_conversation_id)? {
        return Ok(existing);
    }
    let expert = conversation_service_v2()
        .get_conversation_meta(state, expert_conversation_id)?;
    if expert.conversation_kind.trim() != CONVERSATION_KIND_REMOTE_IM_CONTACT {
        return Err(format!(
            "专家会话不是远程联系人会话: {expert_conversation_id}"
        ));
    }
    let mut secretary = side_chat_build_record(state, expert_conversation_id, &expert, false)?;
    let label = if contact.platform == RemoteImPlatform::QqOfficial
        && contact.remote_contact_type == "guild"
    {
        "历史消息"
    } else {
        "秘书"
    };
    secretary.title = format!("{label} · {}", remote_im_contact_display_name(contact));
    secretary.updated_at = now_iso();
    let secretary_id = secretary.id.clone();
    side_chat_persist_record(state, expert_conversation_id, &secretary)?;
    runtime_log_info(format!(
        "[远程IM] 完成 任务=创建秘书会话 专家会话={} 秘书会话={} 联系人={}",
        expert_conversation_id,
        secretary_id,
        remote_im_contact_log_label(contact)
    ));
    Ok(secretary_id)
}

/// 父会话是群联系人会话时返回该联系人；其它会话（非群联系人、普通会话）一律 `None`。
///
/// 概览装配用它决定要不要保证秘书子会话存在：群聊会话存在，秘书子会话就必须存在；
/// 非群会话这条路径一个分支都不碰。反查两条线索都认：会话的 `root_conversation_id`
/// 就是联系人会话 key，联系人的 `bound_conversation_id` 也指向这条专家会话。
pub(crate) fn remote_im_group_contact_by_conversation(
    state: &AppState,
    conversation: &ConversationMetaView,
) -> Result<Option<RemoteImContact>, String> {
    if conversation.conversation_kind.trim() != CONVERSATION_KIND_REMOTE_IM_CONTACT {
        return Ok(None);
    }
    let conversation_id = conversation.id.trim();
    let conversation_key = conversation
        .root_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let contacts = state_service_list_remote_im_contacts(state, None)?;
    let matched = conversation_key
        .and_then(|key| {
            contacts
                .iter()
                .find(|contact| remote_im_contact_conversation_key(contact) == key)
        })
        .or_else(|| {
            contacts.iter().find(|contact| {
                contact
                    .bound_conversation_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    == Some(conversation_id)
            })
        });
    Ok(matched
        .filter(|contact| {
            contact
                .remote_contact_type
                .trim()
                .eq_ignore_ascii_case("group")
        })
        .cloned())
}

fn remote_im_build_secretary_mirrored_assistant_message(
    speaker_agent_id: Option<String>,
    parts: Vec<MessagePart>,
    meme_annotations: Option<Vec<MemeAnnotation>>,
) -> Option<ChatMessage> {
    let mut cleaned_parts = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            MessagePart::Text { text, .. } => {
                if !text.trim().is_empty() {
                    cleaned_parts.push(MessagePart::Text {
                        text,
                        reasoning_content: None,
                    });
                }
            }
            MessagePart::Image {
                mime,
                bytes_base64,
                name,
                compressed,
            } => {
                cleaned_parts.push(MessagePart::Image {
                    mime,
                    bytes_base64,
                    name,
                    compressed,
                });
            }
            MessagePart::Attachment { path, mime, name } => {
                cleaned_parts.push(MessagePart::Attachment { path, mime, name });
            }
            MessagePart::Audio { .. } => {}
        }
    }
    if cleaned_parts.is_empty() {
        return None;
    }
    Some(ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now_iso(),
        speaker_agent_id,
        parts: cleaned_parts,
        extra_text_blocks: Vec::new(),
        provider_meta: None,
        tool_call: None,
        mcp_call: None,
        meme_annotations,
    })
}

async fn remote_im_append_assistant_to_group_secretary(
    state: &AppState,
    contact: &RemoteImContact,
    expert_conversation_id: &str,
    message: ChatMessage,
) {
    if !contact
        .remote_contact_type
        .trim()
        .eq_ignore_ascii_case("group")
    {
        return;
    }
    let secretary_id = match remote_im_resolve_or_create_secretary_conversation(
        state,
        expert_conversation_id,
        contact,
    ) {
        Ok(secretary_id) => secretary_id,
        Err(err) => {
            runtime_log_warn(format!(
                "[远程IM] 失败 任务=回写秘书 联系人={} 阶段=定位秘书会话 错误={}",
                remote_im_contact_log_label(contact),
                err
            ));
            return;
        }
    };
    if let Err(err) = conversation_service_v2()
        .append_message(state, &secretary_id, &message)
        .await
    {
        runtime_log_warn(format!(
            "[远程IM] 失败 任务=回写秘书 联系人={} 秘书会话={} 错误={}",
            remote_im_contact_log_label(contact),
            secretary_id,
            err
        ));
    }
}

/// 工具循环与最终回复正文同步：按正文本体与表情标注写入秘书会话（不含思维链与工具）。
async fn remote_im_writeback_group_intermediate_to_secretary(
    state: &AppState,
    source: &RemoteImActivationSource,
    assistant_text: &str,
) {
    // QQ 群只在发送确认后由 qq_append_sent_history 写入，不提前镜像正文。
    if source.platform == RemoteImPlatform::QqOfficial
        || !source.remote_contact_type.trim().eq_ignore_ascii_case("group")
    {
        return;
    }
    let text = assistant_text.trim();
    if text.is_empty() {
        return;
    }
    let Ok(Some(contact)) = state_service_find_remote_im_contact_by_identity(
        state,
        &source.channel_id,
        &source.remote_contact_type,
        &source.remote_contact_id,
    ) else {
        return;
    };
    let Some(expert_conversation_id) = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    let speaker_agent_id = conversation_service_v2()
        .get_conversation_meta(state, expert_conversation_id)
        .ok()
        .map(|meta| meta.agent_id.trim().to_string())
        .filter(|value| !value.is_empty());
    let meme_annotations = speaker_agent_id
        .as_deref()
        .and_then(|agent_id| populate_assistant_meme_annotations(state, agent_id, text).ok())
        .flatten();
    let Some(mirrored) = remote_im_build_secretary_mirrored_assistant_message(
        speaker_agent_id,
        vec![MessagePart::Text {
            text: text.to_string(),
            reasoning_content: None,
        }],
        meme_annotations,
    ) else {
        return;
    };
    remote_im_append_assistant_to_group_secretary(
        state,
        &contact,
        expert_conversation_id,
        mirrored,
    )
    .await;
}

/// 工具发送图片/文件同步：往秘书会话记录本地图片/文件引用路径。
async fn remote_im_writeback_group_files_to_secretary(
    state: &AppState,
    contact: &RemoteImContact,
    file_paths: &[String],
) {
    // QQ 文件也由统一发送确认路径记录，避免重复写入本地文件引用。
    if contact.platform == RemoteImPlatform::QqOfficial
        || !contact.remote_contact_type.trim().eq_ignore_ascii_case("group")
        || file_paths.is_empty()
    {
        return;
    }
    let Some(expert_conversation_id) = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    let speaker_agent_id = conversation_service_v2()
        .get_conversation_meta(state, expert_conversation_id)
        .ok()
        .map(|meta| meta.agent_id.trim().to_string())
        .filter(|value| !value.is_empty());
    let mut parts = Vec::new();
    let mut image_lines = Vec::new();
    for raw_path in file_paths {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let file_name = std::path::Path::new(trimmed)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image");
        let ext = std::path::Path::new(trimmed)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
        ) {
            let normalized = trimmed.replace('\\', "/");
            image_lines.push(format!("![{file_name}]({normalized})"));
        } else {
            parts.push(MessagePart::Attachment {
                path: trimmed.to_string(),
                mime: "application/octet-stream".to_string(),
                name: file_name.to_string(),
            });
        }
    }
    if !image_lines.is_empty() {
        parts.insert(
            0,
            MessagePart::Text {
                text: image_lines.join("\n"),
                reasoning_content: None,
            },
        );
    }
    let Some(mirrored) =
        remote_im_build_secretary_mirrored_assistant_message(speaker_agent_id, parts, None)
    else {
        return;
    };
    remote_im_append_assistant_to_group_secretary(
        state,
        contact,
        expert_conversation_id,
        mirrored,
    )
    .await;
}

/// 巡检读取流水时的存储会话：秘书子会话。读不到直接返回错误，由调用方明确失败。
fn remote_im_secretary_storage_conversation_id(
    state: &AppState,
    expert_conversation_id: &str,
    contact: &RemoteImContact,
) -> Result<String, String> {
    match remote_im_find_secretary_conversation(state, expert_conversation_id)? {
        Some(secretary_id) => Ok(secretary_id),
        None => Err(format!(
            "未找到秘书会话 联系人={} 专家会话={}",
            remote_im_contact_log_label(contact),
            expert_conversation_id
        )),
    }
}

#[cfg(test)]
mod secretary_conversation_mirror_tests {
    use super::*;

    #[test]
    fn remote_im_build_secretary_mirrored_assistant_message_strips_reasoning_and_keeps_meme_and_image() {
        let mirrored = remote_im_build_secretary_mirrored_assistant_message(
            Some("agent-1".to_string()),
            vec![
                MessagePart::Text {
                    text: ":开心:".to_string(),
                    reasoning_content: Some("内部思维链".to_string()),
                },
                MessagePart::Image {
                    mime: "image/png".to_string(),
                    bytes_base64: "abc".to_string(),
                    name: Some("pic.png".to_string()),
                    compressed: false,
                },
                MessagePart::Audio {
                    mime: "audio/mp3".to_string(),
                    bytes_base64: "xyz".to_string(),
                    name: None,
                    compressed: false,
                },
            ],
            Some(vec![MemeAnnotation {
                meme: ":开心:".to_string(),
                path: ".meme/agent-1/happy.webp".to_string(),
            }]),
        )
        .expect("mirrored message should exist");

        assert_eq!(mirrored.role, "assistant");
        assert_eq!(mirrored.speaker_agent_id.as_deref(), Some("agent-1"));
        assert!(mirrored.tool_call.is_none());
        assert!(mirrored.mcp_call.is_none());
        assert!(mirrored.provider_meta.is_none());
        assert_eq!(mirrored.parts.len(), 2);
        match &mirrored.parts[0] {
            MessagePart::Text {
                text,
                reasoning_content,
            } => {
                assert_eq!(text, ":开心:");
                assert!(reasoning_content.is_none());
            }
            other => panic!("unexpected part[0]: {other:?}"),
        }
        assert!(matches!(mirrored.parts[1], MessagePart::Image { .. }));
        assert_eq!(
            mirrored
                .meme_annotations
                .as_ref()
                .map(|items| items[0].path.as_str()),
            Some(".meme/agent-1/happy.webp")
        );
    }
}
