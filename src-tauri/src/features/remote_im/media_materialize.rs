// 远程入站媒体的惰性物化。
//
// 入站只带地址（`@remote:<地址>`），字节只在这里落地：
// - `download_chat_remote_media`：用户在前端点草稿时由前端触发。
// - `remote_media_materialize_message_parts`：远程应答委托生成快照前由系统触发。
//
// 失败一律如实报错，绝不回落到任何本地近似文件。

/// 未物化媒体引用的前缀；后面跟一个可直接取用的地址（http url / base64 / 本地绝对路径）。
const REMOTE_MEDIA_REF_PREFIX: &str = "@remote:";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadChatRemoteMediaInput {
    conversation_id: String,
    message_id: String,
    part_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadChatRemoteMediaResult {
    conversation_id: String,
    message_id: String,
    part_index: usize,
    part: MessagePart,
}

/// 下载草稿媒体的失败分类：调用方按 code 决定提示还是重试，不去解析文案。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum RemoteMediaDownloadErrorCode {
    /// 入参缺失或形状不对，重试无用。
    InvalidParams,
    /// 会话或消息已不存在。
    MessageNotFound,
    /// 消息在读取与写入之间被改过，重新取一次即可。
    PartNotFound,
    /// 这个内容项本来就不是待物化的远程媒体（可能已下载）。
    NotRemoteMedia,
    /// 远端取字节失败，可以重试。
    DownloadFailed,
    /// 本地落盘或写回失败。
    StorageFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteMediaDownloadError {
    code: RemoteMediaDownloadErrorCode,
    /// 面向用户的文案，只在展示层使用；判据永远是 code。
    message: String,
}

impl RemoteMediaDownloadError {
    fn new(code: RemoteMediaDownloadErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::InvalidParams, message)
    }

    fn message_not_found(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::MessageNotFound, message)
    }

    fn part_not_found(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::PartNotFound, message)
    }

    fn not_remote_media(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::NotRemoteMedia, message)
    }

    fn download_failed(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::DownloadFailed, message)
    }

    fn storage_failed(message: impl Into<String>) -> Self {
        Self::new(RemoteMediaDownloadErrorCode::StorageFailed, message)
    }
}

fn is_remote_media_ref(payload: &str) -> bool {
    payload.trim().starts_with(REMOTE_MEDIA_REF_PREFIX)}

fn remote_media_ref_payload(payload: &str) -> Option<&str> {
    payload
        .trim()
        .strip_prefix(REMOTE_MEDIA_REF_PREFIX)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn remote_media_ref_label(part: &MessagePart) -> &'static str {
    match part {
        MessagePart::Image { .. } => "图片",
        MessagePart::Audio { .. } => "语音",
        _ => "附件",
    }
}

/// 未物化媒体的三要素（mime、引用本身、展示名）；已物化或非媒体 part 返回 `None`。
fn remote_media_unmaterialized_fields(
    part: &MessagePart,
) -> Option<(&str, &str, Option<&str>)> {
    match part {
        MessagePart::Image {
            mime,
            bytes_base64,
            name,
            ..
        }
        | MessagePart::Audio {
            mime,
            bytes_base64,
            name,
            ..
        } => {
            if !is_remote_media_ref(bytes_base64) {
                return None;
            }
            Some((mime.as_str(), bytes_base64.as_str(), name.as_deref()))
        }
        _ => None,
    }
}

/// 远程联系人消息对应的下载子目录（`contacts/<channel>/<type>/<contact>/downloads`）；
/// 非远程 IM 来源的消息退回 `None`，由落盘函数放到 downloads 根目录。
fn remote_media_storage_subdir_for_message(message: &ChatMessage) -> Option<String> {
    let origin = message.provider_meta.as_ref()?.get("origin")?;
    if origin.get("kind").and_then(Value::as_str) != Some("remote_im") {
        return None;
    }
    let read = |key: &str| {
        origin
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    Some(remote_im_contact_downloads_subdir_parts(
        read("channel_id")?,
        read("contact_type")?,
        read("contact_id")?,
    ))
}

/// 把一个 `@remote:` 引用真正取下来并落盘，返回已物化形态。
async fn remote_media_materialize_ref(
    state: &AppState,
    storage_subdir: Option<&str>,
    mime: &str,
    name: Option<&str>,
    payload: &str,
) -> Result<MessagePart, String> {
    let media_ref = remote_media_ref_payload(payload)
        .ok_or_else(|| format!("未物化媒体引用为空：{payload}"))?;
    let (raw, downloaded_mime) = onebot_read_media_bytes(media_ref)
        .await
        .map_err(|err| format!("下载失败：{err}"))?;
    if raw.is_empty() {
        return Err("下载到的内容为空".to_string());
    }
    let mime = if mime.trim().is_empty() {
        downloaded_mime
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string())
    } else {
        mime.trim().to_ascii_lowercase()
    };
    let suggested_name = name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            format!(
                "remote-media-{}.{}",
                Uuid::new_v4(),
                media_extension_from_mime_for_download(&mime)
            )
        });
    let persist_state = state.clone();
    let persist_subdir = storage_subdir.map(ToOwned::to_owned);
    let persist_mime = mime.clone();
    let persist_name = suggested_name.clone();
    // 落盘是同步文件写入，放到阻塞线程池，避免占住 async worker。
    let path = tokio::task::spawn_blocking(move || {
        persist_raw_attachment_to_downloads_subdir(
            &persist_state,
            persist_subdir.as_deref(),
            &persist_name,
            &persist_mime,
            &raw,
        )
    })
    .await
    .map_err(|err| format!("落盘任务失败：{err}"))??;
    Ok(MessagePart::Attachment {
        path: message_attachment_display_path(&path.to_string_lossy()),
        mime,
        name: suggested_name,
    })
}

/// 逐条消息把未物化媒体换成落盘形态；失败在该消息正文后补一行原因，不中断本轮。
///
/// 每个内容项都取与前端下载相同的一把锁（会话 + 消息 + 序号），
/// 避免用户点击与委托轮次同时各下一份。
async fn remote_media_materialize_message_parts(
    state: &AppState,
    conversation_id: &str,
    storage_subdir: Option<&str>,
    messages: &mut [ChatMessage],
) -> Vec<String> {
    let mut failures = Vec::<String>::new();
    for message in messages.iter_mut() {
        let mut index = 0;
        while index < message.parts.len() {
            let pending = remote_media_unmaterialized_fields(&message.parts[index])
                .map(|(mime, payload, name)| {
                    (mime.to_string(), payload.to_string(), name.map(ToOwned::to_owned))
                });
            let Some((mime, payload, name)) = pending else {
                index += 1;
                continue;
            };
            let label = remote_media_ref_label(&message.parts[index]);
            let lock = remote_media_download_lock(&remote_media_download_lock_key(
                conversation_id,
                message.id.as_str(),
                index,
            ));
            let part = {
                let _guard = lock.lock().await;
                remote_media_materialize_ref(
                    state,
                    storage_subdir,
                    &mime,
                    name.as_deref(),
                    &payload,
                )
                .await
            };
            match part {
                Ok(part) => {
                    message.parts[index] = part;
                }
                Err(err) => {
                    runtime_log_warn(format!(
                        "[远程IM] 媒体物化失败 消息={} 位置={} 原因={}",
                        message.id, index, err
                    ));
                    failures.push(format!("{label}不可用（{err}）"));
                    message.parts.push(MessagePart::Text {
                        text: format!("{label}不可用（{err}）"),
                        reasoning_content: None,
                    });
                }
            }
            index += 1;
        }
    }
    failures
}

/// 下载锁的键：同一附件（会话 + 消息 + 序号）在前端点草稿与委托轮次之间共用同一把锁。
fn remote_media_download_lock_key(
    conversation_id: &str,
    message_id: &str,
    part_index: usize,
) -> String {
    format!(
        "{}::{}::{}",
        conversation_id.trim(),
        message_id.trim(),
        part_index
    )
}

/// 同一附件（会话 + 消息 + 序号）串行物化，避免前端点击与委托轮次各下一份。
fn remote_media_download_lock(key: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = OnceLock::new();
    let locks =
        LOCKS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = match locks.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard
        .entry(key.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

/// 前端用户点草稿：物化指定 part 并改写持久化，返回改写后的 part。
/// 入参形状与前端 `invokeTauri(..., { input: { conversationId, messageId, partIndex } })` 一致。
#[tauri::command]
async fn download_chat_remote_media(
    state: State<'_, AppState>,
    input: DownloadChatRemoteMediaInput,
) -> Result<DownloadChatRemoteMediaResult, RemoteMediaDownloadError> {
    download_chat_remote_media_inner(
        state.inner(),
        input.conversation_id,
        input.message_id,
        input.part_index,
    )
    .await
}

async fn download_chat_remote_media_inner(
    state: &AppState,
    conversation_id: String,
    message_id: String,
    part_index: usize,
) -> Result<DownloadChatRemoteMediaResult, RemoteMediaDownloadError> {
    let conversation_id = conversation_id.trim().to_string();
    let message_id = message_id.trim().to_string();
    if conversation_id.is_empty() {
        return Err(RemoteMediaDownloadError::invalid_params(
            "conversationId is required.",
        ));
    }
    if message_id.is_empty() {
        return Err(RemoteMediaDownloadError::invalid_params(
            "messageId is required.",
        ));
    }
    let lock = remote_media_download_lock(&remote_media_download_lock_key(
        &conversation_id,
        &message_id,
        part_index,
    ));
    let _guard = lock.lock().await;

    let message = conversation_service_v2()
        .get_raw_message_by_id(state, &conversation_id, &message_id)
        .map_err(RemoteMediaDownloadError::message_not_found)?;
    let target = message.parts.get(part_index).ok_or_else(|| {
        RemoteMediaDownloadError::part_not_found(format!(
            "消息里没有第 {part_index} 个内容项，messageId={message_id}"
        ))
    })?;
    let (mime, payload, name) = remote_media_unmaterialized_fields(target).ok_or_else(|| {
        RemoteMediaDownloadError::not_remote_media(
            "该内容项不是未物化的远程媒体（可能已经下载过）",
        )
    })?;
    let storage_subdir = remote_media_storage_subdir_for_message(&message);
    let part = remote_media_materialize_ref(state, storage_subdir.as_deref(), mime, name, payload)
        .await
        .map_err(RemoteMediaDownloadError::download_failed)?;

    let state_for_mutation = state.clone();
    let conversation_id_for_mutation = conversation_id.clone();
    let message_id_for_mutation = message_id.clone();
    let part_for_mutation = part.clone();
    with_conversation_mutation(
        state,
        &conversation_id,
        "download_chat_remote_media",
        move || {
            let mut message = conversation_service_v2().get_raw_message_by_id(
                &state_for_mutation,
                &conversation_id_for_mutation,
                &message_id_for_mutation,
            )?;
            let slot = message
                .parts
                .get_mut(part_index)
                .ok_or_else(|| format!("消息内容项在写入时已变化，位置={part_index}"))?;
            *slot = part_for_mutation;
            // 只换内容项：走 assistant-ready 语义会顺手改掉会话的最近时间，
            // 一条历史图片下载完会把会话列表顶回过去。
            conversation_service_v2().patch_message_parts_locked(
                &state_for_mutation,
                &conversation_id_for_mutation,
                &message_id_for_mutation,
                message.parts,
            )
        },
    )
    .map_err(RemoteMediaDownloadError::storage_failed)?;

    Ok(DownloadChatRemoteMediaResult {
        conversation_id,
        message_id,
        part_index,
        part,
    })
}

#[cfg(test)]
mod remote_media_materialize_tests {
    use super::*;
    use httpmock::prelude::*;
    use std::path::PathBuf;

    fn test_message(id: &str, parts: Vec<MessagePart>) -> ChatMessage {
        ChatMessage {
            id: id.to_string(),
            role: "user".to_string(),
            created_at: "2026-11-29T00:00:00Z".to_string(),
            speaker_agent_id: None,
            parts,
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        }
    }

    fn remote_image_part(url: &str) -> MessagePart {
        MessagePart::Image {
            mime: "image/png".to_string(),
            bytes_base64: format!("@remote:{url}"),
            name: Some("照片.png".to_string()),
            compressed: false,
        }
    }

    fn downloads_files(state: &AppState) -> Vec<PathBuf> {
        let root = workspace_downloads_dir(state);
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    found.push(path);
                } else if let Ok(nested) = std::fs::read_dir(&path) {
                    for item in nested.flatten() {
                        if item.path().is_file() {
                            found.push(item.path());
                        }
                    }
                }
            }
        }
        found
    }

    /// `@remote:` 的 part 在附件投影里不落盘，原样留在消息里。
    #[test]
    fn projection_should_keep_remote_media_ref_without_persisting() {
        let state = crate::tests::test_chat_runtime_state();
        let url = "https://example.com/a.png";
        let outcome = normalize_attachment_ingress(
            &state,
            AttachmentIngressInput {
                path: None,
                bytes_base64: Some(format!("@remote:{url}")),
                mime: "image/png".to_string(),
                name: "照片.png".to_string(),
                storage_subdir: Some("contacts/c/group/g/downloads".to_string()),
            },
        );
        assert!(outcome.warnings.is_empty(), "不该有告警，实际={:?}", outcome.warnings);
        match outcome.part.expect("必须产出一个 part") {
            MessagePart::Image {
                mime,
                bytes_base64,
                name,
                ..
            } => {
                assert_eq!(mime, "image/png");
                assert_eq!(bytes_base64, format!("@remote:{url}"));
                assert_eq!(name.as_deref(), Some("照片.png"));
            }
            other => panic!("未物化图片必须投影成 Image，实际={other:?}"),
        }
        assert!(
            downloads_files(&state).is_empty(),
            "未物化引用绝不允许落盘"
        );
    }

    /// 物化成功：真的下载、真的落盘，返回的 part 指向存在的文件。
    #[tokio::test]
    async fn materialize_ref_should_download_and_persist() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/image.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("IMAGE-REAL-BYTES");
        });
        let url = format!("{}/image.png", server.base_url());
        let state = crate::tests::test_chat_runtime_state();

        let part = remote_media_materialize_ref(
            &state,
            Some("contacts/c/group/g/downloads"),
            "image/png",
            Some("照片.png"),
            &format!("@remote:{url}"),
        )
        .await
        .expect("物化必须成功");

        assert_eq!(file_mock.calls(), 1, "必须真的下载一次");
        match part {
            MessagePart::Attachment { path, mime, .. } => {
                assert_eq!(mime, "image/png");
                let written = PathBuf::from(&path);
                assert!(written.is_file(), "落盘文件必须存在，实际={path}");
                assert_eq!(
                    std::fs::read(&written).expect("read persisted media"),
                    b"IMAGE-REAL-BYTES".to_vec()
                );
            }
            other => panic!("物化后必须是 Attachment，实际={other:?}"),
        }
    }

    /// 物化失败：报明确错误，不产出任何本地近似文件。
    #[tokio::test]
    async fn materialize_ref_should_fail_loudly_without_fallback() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/gone.png");
            then.status(404).body("gone");
        });
        let url = format!("{}/gone.png", server.base_url());
        let state = crate::tests::test_chat_runtime_state();

        let err = remote_media_materialize_ref(
            &state,
            Some("contacts/c/group/g/downloads"),
            "image/png",
            Some("照片.png"),
            &format!("@remote:{url}"),
        )
        .await
        .expect_err("下载失败必须报错");

        assert!(err.contains("下载失败"), "错误必须说明是下载失败，实际={err}");
        assert!(
            downloads_files(&state).is_empty(),
            "失败时不许回落成任何本地文件"
        );
    }

    /// 委托轮次里物化失败：该消息正文后补一行原因，本轮消息照常在。
    #[tokio::test]
    async fn message_parts_materialize_should_append_reason_on_failure() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/gone.png");
            then.status(404).body("gone");
        });
        let url = format!("{}/gone.png", server.base_url());
        let state = crate::tests::test_chat_runtime_state();
        let mut messages = vec![test_message("message-a", vec![remote_image_part(&url)])];

        let failures = remote_media_materialize_message_parts(
            &state,
            "conversation-media-failure",
            None,
            &mut messages,
        )
        .await;

        assert_eq!(failures.len(), 1, "必须报出一条失败，实际={failures:?}");
        let parts = &messages[0].parts;
        assert!(
            matches!(parts.first(), Some(MessagePart::Image { .. })),
            "失败不该替换掉原 part"
        );
        match parts.last().expect("必须有追加的文本") {
            MessagePart::Text { text, .. } => {
                assert!(text.contains("图片不可用"), "必须标注图片不可用，实际={text}");
            }
            other => panic!("失败原因必须写成文本，实际={other:?}"),
        }
    }

    /// 同一附件并发物化只下一次：锁按会话+消息+序号串行。
    #[test]
    fn download_lock_should_be_shared_per_key() {
        let first = remote_media_download_lock("conversation-a::message-a::0");
        let second = remote_media_download_lock("conversation-a::message-a::0");
        let other = remote_media_download_lock("conversation-a::message-a::1");
        assert!(std::sync::Arc::ptr_eq(&first, &second), "同一附件必须同一把锁");
        assert!(!std::sync::Arc::ptr_eq(&first, &other), "不同内容项不能共用锁");
    }

    /// 命令端到端：读 part → 下载落盘 → 改写 part → 持久化；再点一次识别为已物化。
    #[tokio::test]
    async fn download_command_should_materialize_and_persist_part() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/image.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("IMAGE-REAL-BYTES");
        });
        let url = format!("{}/image.png", server.base_url());
        let state = crate::tests::test_chat_runtime_state();
        let now = now_iso();
        let mut conversation = crate::tests::test_chat_conversation(
            "conversation-remote-media",
            "active",
            &now,
        );
        let message_id = "message-remote-media".to_string();
        let mut message = test_message(&message_id, vec![remote_image_part(&url)]);
        message.provider_meta = Some(serde_json::json!({
            "origin": {
                "kind": "remote_im",
                "channel_id": "channel-a",
                "contact_type": "group",
                "contact_id": "group-a"
            }
        }));
        conversation.messages.push(message);
        conversation.updated_at = now.clone();
        conversation.last_user_at = Some(now.clone());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let result = download_chat_remote_media_inner(
            &state,
            conversation.id.clone(),
            message_id.clone(),
            0,
        )
        .await
        .expect("物化命令必须成功");

        assert_eq!(file_mock.calls(), 1, "必须真的下载一次");
        let persisted_path = match &result.part {
            MessagePart::Attachment { path, mime, .. } => {
                assert_eq!(mime, "image/png");
                assert!(PathBuf::from(path).is_file(), "落盘文件必须存在，实际={path}");
                path.clone()
            }
            other => panic!("返回的 part 必须是已物化形态，实际={other:?}"),
        };
        assert!(
            persisted_path.contains("contacts/channel-a/group/group-a/downloads"),
            "远程消息的媒体必须落到该联系人的下载目录，实际={persisted_path}"
        );

        let stored = conversation_service_v2()
            .get_raw_message_by_id(&state, &conversation.id, &message_id)
            .expect("re-read message");
        match &stored.parts[0] {
            MessagePart::Attachment { path, .. } => assert_eq!(path, &persisted_path),
            other => panic!("持久化后必须是 Attachment，实际={other:?}"),
        }

        let second = download_chat_remote_media_inner(
            &state,
            conversation.id.clone(),
            message_id,
            0,
        )
        .await
        .expect_err("已物化过的内容项再点必须明确报错");
        assert!(
            matches!(second.code, RemoteMediaDownloadErrorCode::NotRemoteMedia),
            "判据是 code：已物化过的内容项必须报 NOT_REMOTE_MEDIA，实际={:?}（{second_msg}）",
            second.code,
            second_msg = second.message
        );
        assert!(!second.message.trim().is_empty(), "错误必须带面向用户的文案");
        assert_eq!(file_mock.calls(), 1, "第二次不许再下载");
    }
    /// 点草稿下载只改内容项：会话的最近时间与 `lastAssistantAt` 一动不动。
    ///
    /// 事故形态：写回走 assistant-ready 语义的落盘函数，会把 `updated_at` /
    /// `last_assistant_at` 改成这条历史消息的时间——用户点开一张旧图，会话列表就退回过去。
    #[tokio::test]
    async fn download_command_should_not_touch_conversation_timestamps() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/image.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("IMAGE-REAL-BYTES");
        });
        let url = format!("{}/image.png", server.base_url());
        let state = crate::tests::test_chat_runtime_state();
        let mut conversation = crate::tests::test_chat_conversation(
            "conversation-remote-media-time",
            "active",
            "2026-11-29T09:00:00Z",
        );
        let message_id = "message-remote-media-time".to_string();
        // 消息自己的时间比会话时间早很多：被当成「新的一轮」写回就会立刻看得出来。
        let mut message = test_message(&message_id, vec![remote_image_part(&url)]);
        message.provider_meta = Some(serde_json::json!({
            "origin": {
                "kind": "remote_im",
                "channel_id": "channel-a",
                "contact_type": "group",
                "contact_id": "group-a"
            }
        }));
        conversation.messages.push(message);
        conversation.updated_at = "2026-11-29T09:00:00Z".to_string();
        conversation.last_assistant_at = Some("2026-11-29T08:00:00Z".to_string());
        state_schedule_conversation_persist(&state, &conversation).expect("persist conversation");
        let store_paths =
            message_store::message_store_paths(&state.data_path, &conversation.id)
                .expect("message store paths");
        message_store::chat_store_write_snapshot(&store_paths, &conversation)
            .expect("write message store");
        state_mark_conversation_direct_persisted(&state, &conversation)
            .expect("mark direct persisted");

        let before = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("read meta before download");

        download_chat_remote_media_inner(
            &state,
            conversation.id.clone(),
            message_id.clone(),
            0,
        )
        .await
        .expect("物化命令必须成功");

        let after = conversation_service_v2()
            .get_conversation_meta(&state, &conversation.id)
            .expect("read meta after download");
        assert_eq!(
            after.updated_at, before.updated_at,
            "下载媒体不许改会话的 updated_at"
        );
        assert_eq!(
            after.last_assistant_at, before.last_assistant_at,
            "下载媒体不许把 last_assistant_at 指向这条历史消息"
        );
        assert_eq!(
            after.last_user_at, before.last_user_at,
            "下载媒体不许改 last_user_at"
        );
    }
}
