// ==================== QQ 官方机器人：出站发送 ====================

/// 富媒体业务类型（官方 `file_type`）。
const QQ_OFFICIAL_UPLOAD_TYPE_IMAGE: i64 = 1;
const QQ_OFFICIAL_UPLOAD_TYPE_VIDEO: i64 = 2;
const QQ_OFFICIAL_UPLOAD_TYPE_VOICE: i64 = 3;
const QQ_OFFICIAL_UPLOAD_TYPE_FILE: i64 = 4;
/// `md5_10m` 取样长度（官方约定：文件前 10002432 字节）。
const QQ_OFFICIAL_MD5_10M_BYTES: usize = 10_002_432;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QqOfficialSendScope {
    C2c,
    Group,
    Channel,
}

impl QqOfficialSendScope {
    /// 消息接口路径：单聊/群聊走 `/v2/{users|groups}/{openid}/{suffix}`，
    /// 频道子频道走 `/channels/{channel_id}/{suffix}`。
    fn api_path(&self, target_id: &str, suffix: &str) -> String {
        match self {
            QqOfficialSendScope::C2c => format!("/v2/users/{target_id}/{suffix}"),
            QqOfficialSendScope::Group => format!("/v2/groups/{target_id}/{suffix}"),
            QqOfficialSendScope::Channel => format!("/channels/{target_id}/{suffix}"),
        }
    }

    fn passive_window_secs(&self) -> i64 {
        match self {
            QqOfficialSendScope::C2c => QQ_OFFICIAL_C2C_PASSIVE_WINDOW_SECS,
            QqOfficialSendScope::Group => QQ_OFFICIAL_GROUP_PASSIVE_WINDOW_SECS,
            QqOfficialSendScope::Channel => QQ_OFFICIAL_CHANNEL_PASSIVE_WINDOW_SECS,
        }
    }

    fn passive_max_replies(&self) -> u32 {
        match self {
            QqOfficialSendScope::C2c => QQ_OFFICIAL_C2C_PASSIVE_MAX_REPLIES,
            QqOfficialSendScope::Group => QQ_OFFICIAL_GROUP_PASSIVE_MAX_REPLIES,
            QqOfficialSendScope::Channel => QQ_OFFICIAL_CHANNEL_PASSIVE_MAX_REPLIES,
        }
    }
}

fn qq_official_scope_for_contact_type(contact_type: &str) -> Option<QqOfficialSendScope> {
    match contact_type.trim().to_ascii_lowercase().as_str() {
        "group" => Some(QqOfficialSendScope::Group),
        "private" => Some(QqOfficialSendScope::C2c),
        "channel" => Some(QqOfficialSendScope::Channel),
        _ => None,
    }
}

fn qq_official_contact_scope(contact: &RemoteImContact) -> Option<QqOfficialSendScope> {
    qq_official_scope_for_contact_type(&contact.remote_contact_type)
}

fn qq_official_sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest as _;
    let mut hasher = sha1::Sha1::new();
    hasher.update(bytes);
    // digest 0.11 起输出类型不再实现 LowerHex，这里自己拼小写十六进制，输出与旧版一致。
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn qq_official_md5_hex(bytes: &[u8]) -> String {
    format!("{:x}", md5::compute(bytes))
}

/// 依据内容项推断官方的富媒体业务类型。
/// 官方图片业务接受 png/jpg/gif/webp/bmp（`file_type=1` 发送后直接展示为图片），
/// 判据以 mime 为准：表情段常带 webp 与无扩展名的文件名，只看扩展名会把它误判成文件。
fn qq_official_upload_type_for_item(name: &str, mime: &str) -> i64 {
    let mime_lower = mime.trim().to_ascii_lowercase();
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if mime_lower.starts_with("image/")
        || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
    {
        return QQ_OFFICIAL_UPLOAD_TYPE_IMAGE;
    }
    if mime_lower == "video/mp4" || ext == "mp4" {
        return QQ_OFFICIAL_UPLOAD_TYPE_VIDEO;
    }
    if mime_lower == "audio/x-silk" || mime_lower == "audio/silk" || ext == "silk" {
        return QQ_OFFICIAL_UPLOAD_TYPE_VOICE;
    }
    QQ_OFFICIAL_UPLOAD_TYPE_FILE
}

/// 被动回复配额：窗口与次数都在限制内时才可用。
#[derive(Debug, Clone)]
struct QqOfficialPassiveSlot {
    msg_id: String,
    next_seq: i64,
    #[cfg(test)]
    remaining: u32,
}

fn qq_official_passive_slot(
    scope: QqOfficialSendScope,
    context: Option<&QqOfficialPassiveContext>,
) -> Option<QqOfficialPassiveSlot> {
    let context = context?;
    let age = chrono::Utc::now() - context.received_at;
    if age >= chrono::Duration::seconds(scope.passive_window_secs()) {
        return None;
    }
    let remaining = scope
        .passive_max_replies()
        .saturating_sub(context.reply_count);
    if remaining == 0 {
        return None;
    }
    Some(QqOfficialPassiveSlot {
        msg_id: context.msg_id.clone(),
        next_seq: i64::from(context.reply_count) + 1,
        #[cfg(test)]
        remaining,
    })
}

/// 文本消息请求体：频道接口没有 `msg_type` 字段，单聊/群聊仍带 `msg_type=0`。
fn qq_official_build_text_body(scope: QqOfficialSendScope, text: &str) -> Value {
    match scope {
        QqOfficialSendScope::Channel => serde_json::json!({ "content": text }),
        _ => serde_json::json!({
            "msg_type": QQ_OFFICIAL_MSG_TYPE_TEXT,
            "content": text,
        }),
    }
}

/// 写入被动回复字段：单聊/群聊带 `msg_id` + `msg_seq`，频道只带 `msg_id`（频道场景不使用 msg_seq）。
fn qq_official_apply_passive(
    body: &mut Value,
    scope: QqOfficialSendScope,
    passive: Option<(&str, i64)>,
) {
    let Some((msg_id, msg_seq)) = passive else {
        return;
    };
    let Some(object) = body.as_object_mut() else {
        return;
    };
    object.insert("msg_id".to_string(), Value::String(msg_id.to_string()));
    if scope != QqOfficialSendScope::Channel {
        object.insert("msg_seq".to_string(), Value::Number(msg_seq.into()));
    }
}

/// 只发送一次；被动回复即使收到 4xx 也不能去掉 msg_id 改发主动消息。
async fn qq_official_post_message_body(
    credentials: &QqOfficialCredentials,
    access_token: &str,
    scope: QqOfficialSendScope,
    openid: &str,
    body: &Value,
) -> Result<String, RemoteImSdkSendError> {
    let client = qq_official_build_http_client(credentials)?;
    let url = format!(
        "{}{}",
        credentials.api_base_url(),
        scope.api_path(openid, "messages")
    );
    let response_body = qq_post_json(&client, &url, access_token, body).await?;
    Ok(response_body.get("id").and_then(Value::as_str).unwrap_or_default().trim().to_owned())
}

async fn qq_post_json(
    client: &reqwest::Client,
    url: &str,
    access_token: &str,
    body: &Value,
) -> Result<Value, RemoteImSdkSendError> {
    let response = client
        .post(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("QQBot {access_token}"),
        )
        .json(body)
        .send()
        .await
        .map_err(|err| RemoteImSdkSendError::uncertain(format!("发送消息请求失败: {err}")))?;
    let status = response.status();
    if status.is_client_error() && status.as_u16() != 408 {
        return Err(RemoteImSdkSendError::definitely_not_sent(format!("QQ 拒绝发送：HTTP {status}")));
    }
    if !status.is_success() {
        return Err(RemoteImSdkSendError::uncertain(format!("未确认发送：HTTP {status}")));
    }
    let response_body = response.json::<Value>().await
        .map_err(|err| RemoteImSdkSendError::uncertain(format!("解析发送响应失败: {err}")))?;
    Ok(response_body)
}

// 私域论坛的评论接口只接受主帖作者；楼内点名者不能代替原作者。
async fn qq_post_forum_comment(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    reply: &QqOfficialReply<'_>,
    text: &str,
) -> Result<String, RemoteImSdkSendError> {
    let target = qq_forum_target(reply.message_id).ok_or("论坛触发消息格式无效")?;
    let board = qq_query_id(reply.openid)?;
    let url = format!("{base}/channels/{board}/threads/{}", target.thread_id);
    let author = if target.thread_author == "0" {
        let detail = client.get(&url)
            .header(reqwest::header::AUTHORIZATION, format!("QQBot {token}"))
            .send().await.and_then(reqwest::Response::error_for_status)
            .map_err(|err| format!("查询 QQ 主帖失败：{err}"))?
            .json::<Value>().await.map_err(|err| format!("解析 QQ 主帖失败：{err}"))?;
        let thread = &detail["thread"];
        let id = thread.pointer("/thread_info/thread_id").or_else(|| thread.get("thread_id"));
        if id.and_then(Value::as_str) != Some(target.thread_id) {
            return Err("QQ 返回的主帖与触发帖子不匹配".into());
        }
        let value = &thread["author_id"];
        let author = value.as_str().map(str::to_owned).or_else(|| value.as_u64().map(|n| n.to_string()))
            .filter(|id| id != "0").ok_or("QQ 未返回主帖作者")?;
        qq_query_id(&author)?;
        author
    } else {
        target.thread_author.to_owned()
    };
    let body = serde_json::json!({ "thread_author": author, "content": text });
    qq_official_manager().claim_passive_reply(reply).await?;
    let result = qq_post_json(client, &format!("{url}/comment"), token, &body).await?;
    let task = &result["task_id"];
    task.as_str().map(str::to_owned).or_else(|| task.as_u64().map(|id| id.to_string()))
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| RemoteImSdkSendError::uncertain("QQ 未返回评论任务号"))
}

#[cfg(test)]
#[tokio::test]
async fn qq_forum_comment_uses_original_author_and_only_posts_to_thread() {
    use httpmock::prelude::*;
    let server = MockServer::start_async().await;
    let detail = server.mock_async(|when, then| {
        when.method(GET).path("/channels/456/threads/B_11");
        then.json_body(serde_json::json!({"thread":{"thread_info":{"thread_id":"B_11"},"author_id":789}}));
    }).await;
    let comment = server.mock_async(|when, then| {
        when.method(POST).path("/channels/456/threads/B_11/comment")
            .json_body(serde_json::json!({"thread_author":"789","content":"答复"}));
        then.json_body(serde_json::json!({"task_id":"task1"}));
    }).await;
    let reply = QqOfficialReply { channel_id: "forum-test", openid: "456", scope: QqOfficialSendScope::Channel,
        message_id: "forum:B_11:0:post:c_22:m" };
    qq_official_manager().record_passive_context(reply.channel_id, reply.openid, reply.message_id).await;
    let client = reqwest::Client::builder().no_proxy().build().expect("本地客户端");
    let result = qq_post_forum_comment(&client, &server.base_url(), "mock", &reply, "答复").await;
    assert_eq!(result.expect("原帖评论回执"), "task1");
    detail.assert_async().await;
    comment.assert_async().await;
}

#[cfg(test)]
#[tokio::test]
async fn qq_forum_comment_does_not_retry_unknown_delivery_or_fall_back_to_chat() {
    use httpmock::prelude::*;
    let server = MockServer::start_async().await;
    let client = reqwest::Client::builder().no_proxy().build().expect("本地客户端");
    let chat = server.mock_async(|when, then| {
        when.method(POST).path("/channels/456/messages");
        then.status(200);
    }).await;
    for (status, expected) in [(403, RemoteImSdkSendErrorKind::DefinitelyNotSent),
                               (200, RemoteImSdkSendErrorKind::Uncertain)] {
        let id = format!("forum:B_{status}:789:thread:B_{status}:a");
        let reply = QqOfficialReply { channel_id: "forum-failure", openid: "456",
            scope: QqOfficialSendScope::Channel, message_id: &id };
        qq_official_manager().record_passive_context(reply.channel_id, reply.openid, &id).await;
        let comment = server.mock_async(|when, then| {
            when.method(POST).path(format!("/channels/456/threads/B_{status}/comment"))
                .json_body(serde_json::json!({"thread_author":"789","content":"首答"}));
            then.status(status).json_body(serde_json::json!({}));
        }).await;
        let err = qq_post_forum_comment(&client, &server.base_url(), "mock", &reply, "首答")
            .await.expect_err("缺少有效回执");
        assert_eq!(err.kind, expected);
        comment.assert_async().await;
    }
    chat.assert_calls_async(0).await;
}

struct QqOfficialReply<'a> {
    channel_id: &'a str,
    openid: &'a str,
    scope: QqOfficialSendScope,
    message_id: &'a str,
}

impl QqOfficialReply<'_> {
    fn slot(
        &self,
        context: Option<&QqOfficialPassiveContext>,
    ) -> Result<QqOfficialPassiveSlot, String> {
        let slot = qq_official_passive_slot(self.scope, context)
            .ok_or("QQ 被动回复窗口已失效或次数已用尽")?;
        if self.message_id.is_empty() || self.message_id != slot.msg_id {
            return Err("QQ 当前回复窗口与本轮触发消息不匹配".into());
        }
        Ok(slot)
    }

    async fn check_window(&self) -> Result<(), String> {
        let context = qq_official_manager()
            .passive_context(self.channel_id, self.openid, self.message_id)
            .await;
        self.slot(context.as_ref()).map(|_| ())
    }

    async fn send(
        &self,
        credentials: &QqOfficialCredentials,
        token: &str,
        mut body: Value,
    ) -> Result<String, RemoteImSdkSendError> {
        // 多段消息、媒体上传和并发工具都可能跨过窗口；每次 POST 前单独认领序号。
        let slot = qq_official_manager().claim_passive_reply(self).await?;
        qq_official_apply_passive(&mut body, self.scope, Some((&slot.msg_id, slot.next_seq)));
        qq_official_post_message_body(credentials, token, self.scope, self.openid, &body).await
            .and_then(|id| if id.is_empty() {
                Err(RemoteImSdkSendError::uncertain("QQ 未返回消息号"))
            } else { Ok(id) })
    }
}

/// 分片上传本地字节并返回 `file_info`（图片 / 视频 / 语音 / 文件共用一条链路）。
async fn qq_official_upload_media(
    credentials: &QqOfficialCredentials,
    access_token: &str,
    scope: QqOfficialSendScope,
    openid: &str,
    file_type: i64,
    file_name: &str,
    bytes: &[u8],
) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("上传内容为空".to_string());
    }
    if scope == QqOfficialSendScope::Channel {
        return Err("QQ 官方频道机器人不支持富媒体上传".to_string());
    }
    let client = qq_official_build_http_client(credentials)?;
    let authorization = format!("QQBot {access_token}");
    let md5_10m_len = bytes.len().min(QQ_OFFICIAL_MD5_10M_BYTES);
    let prepare_body = serde_json::json!({
        "file_type": file_type,
        "file_size": bytes.len().to_string(),
        "file_name": file_name,
        "md5": qq_official_md5_hex(bytes),
        "sha1": qq_official_sha1_hex(bytes),
        "md5_10m": qq_official_md5_hex(&bytes[..md5_10m_len]),
    });
    let prepare_url = format!(
        "{}{}",
        credentials.api_base_url(),
        scope.api_path(openid, "upload_prepare")
    );
    let prepared = client
        .post(prepare_url)
        .header(reqwest::header::AUTHORIZATION, authorization.clone())
        .json(&prepare_body)
        .send()
        .await
        .map_err(|err| format!("富媒体预上传请求失败: {err}"))?;
    let status = prepared.status();
    let prepared = prepared
        .json::<Value>()
        .await
        .map_err(|err| format!("解析富媒体预上传响应失败: {err}"))?;
    if !status.is_success() {
        return Err(format!("富媒体预上传失败: HTTP {status}, body={prepared}"));
    }
    let upload_id = prepared
        .get("upload_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("富媒体预上传响应缺少 upload_id: {prepared}"))?
        .to_string();
    let default_block_size = prepared
        .get("block_size")
        .and_then(qq_official_json_i64)
        .filter(|value| *value > 0)
        .unwrap_or(5 * 1024 * 1024) as usize;
    let parts = prepared
        .get("parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut offset = 0usize;
    for part in &parts {
        if offset >= bytes.len() {
            break;
        }
        let index = part.get("index").and_then(qq_official_json_i64).unwrap_or(0);
        let presigned_url = part
            .get("presigned_url")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if presigned_url.is_empty() {
            return Err(format!("分片 {index} 缺少预签名上传地址"));
        }
        let part_size = part
            .get("block_size")
            .and_then(qq_official_json_i64)
            .filter(|value| *value > 0)
            .map(|value| value as usize)
            .unwrap_or(default_block_size)
            .max(1);
        let end = offset.saturating_add(part_size).min(bytes.len());
        let chunk = &bytes[offset..end];
        let upload = client
            .put(presigned_url)
            .body(chunk.to_vec())
            .send()
            .await
            .map_err(|err| format!("上传分片 {index} 失败: {err}"))?;
        if !upload.status().is_success() {
            return Err(format!("上传分片 {index} 失败: HTTP {}", upload.status()));
        }
        let finish_body = serde_json::json!({
            "upload_id": upload_id,
            "part_index": index,
            "block_size": chunk.len().to_string(),
            "md5": qq_official_md5_hex(chunk),
        });
        let finish_url = format!(
            "{}{}",
            credentials.api_base_url(),
            scope.api_path(openid, "upload_part_finish")
        );
        let finish = client
            .post(finish_url)
            .header(reqwest::header::AUTHORIZATION, authorization.clone())
            .json(&finish_body)
            .send()
            .await
            .map_err(|err| format!("通知分片 {index} 完成失败: {err}"))?;
        if !finish.status().is_success() {
            let status = finish.status();
            let body = finish.text().await.unwrap_or_default();
            return Err(format!("通知分片 {index} 完成失败: HTTP {status}, body={body}"));
        }
        offset = end;
    }

    let merge_body = serde_json::json!({
        "file_type": file_type,
        "srv_send_msg": false,
        "file_name": file_name,
        "upload_id": upload_id,
    });
    let merge_url = format!(
        "{}{}",
        credentials.api_base_url(),
        scope.api_path(openid, "files")
    );
    let merged = client
        .post(merge_url)
        .header(reqwest::header::AUTHORIZATION, authorization)
        .json(&merge_body)
        .send()
        .await
        .map_err(|err| format!("合并富媒体上传请求失败: {err}"))?;
    let status = merged.status();
    let merged = merged
        .json::<Value>()
        .await
        .map_err(|err| format!("解析富媒体上传响应失败: {err}"))?;
    if !status.is_success() {
        return Err(format!("富媒体上传失败: HTTP {status}, body={merged}"));
    }
    merged
        .get("file_info")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("富媒体上传响应缺少 file_info: {merged}"))
}

/// 渠道出站入口：按本轮消息 ID 被动回复，禁止主动发送。
async fn qq_official_send_outbound(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    payload: &Value,
) -> Result<String, RemoteImSdkSendError> {
    let started = std::time::Instant::now();
    let channel_id = channel.id.trim().to_string();
    let content_count = remote_im_payload_content_items(payload).len();
    remote_im_log(
        "INFO",
        "qq_official.send_outbound",
        serde_json::json!({
            "task_name": "qq_official.send_outbound",
            "trigger": "remote_im_outbound",
            "channel_id": channel_id,
            "remote_contact_id": contact.remote_contact_id,
            "status": "开始",
            "content_count": content_count,
            "payload_summary": remote_im_payload_media_summary(payload),
        }),
    );
    let result = qq_official_send_outbound_inner(channel, contact, payload).await;
    match &result {
        Ok(message_id) => remote_im_log(
            "INFO",
            "qq_official.send_outbound",
            serde_json::json!({
                "task_name": "qq_official.send_outbound",
                "trigger": "remote_im_outbound",
                "channel_id": channel_id,
                "remote_contact_id": contact.remote_contact_id,
                "status": "完成",
                "message_id": message_id,
                "duration_ms": started.elapsed().as_millis(),
            }),
        ),
        Err(err) => remote_im_log(
            "ERROR",
            "qq_official.send_outbound",
            serde_json::json!({
                "task_name": "qq_official.send_outbound",
                "trigger": "remote_im_outbound",
                "channel_id": channel_id,
                "remote_contact_id": contact.remote_contact_id,
                "status": "失败",
                "duration_ms": started.elapsed().as_millis(),
                "error": &err.message,
            }),
        ),
    }
    result
}

async fn qq_official_send_outbound_inner(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    payload: &Value,
) -> Result<String, RemoteImSdkSendError> {
    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    let scope = qq_official_contact_scope(contact).ok_or_else(|| {
        RemoteImSdkSendError::definitely_not_sent("QQ 官方机器人渠道不支持的联系人类型")
    })?;
    let openid = contact.remote_contact_id.trim().to_string();
    if openid.is_empty() {
        return Err(RemoteImSdkSendError::definitely_not_sent(
            "QQ 官方机器人渠道联系人标识为空",
        ));
    }
    let items = remote_im_payload_content_items(payload);
    if items.is_empty() {
        return Err(RemoteImSdkSendError::definitely_not_sent(
            "QQ 官方机器人渠道发送内容为空",
        ));
    }

    let message_id = payload
        .get("reply_target_platform_message_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| RemoteImSdkSendError::definitely_not_sent("QQ 缺少本轮被动回复消息 ID"))?;
    let reply = QqOfficialReply {
        channel_id: &channel.id,
        openid: &openid,
        scope,
        message_id,
    };
    reply
        .check_window()
        .await
        .map_err(RemoteImSdkSendError::definitely_not_sent)?;
    let access_token = qq_official_manager()
        .access_token(channel)
        .await
        .map_err(RemoteImSdkSendError::definitely_not_sent)?;
    if scope == QqOfficialSendScope::Channel {
        let text = qq_official_channel_text_from_items(&items)
            .map_err(RemoteImSdkSendError::definitely_not_sent)?;
        if message_id.starts_with("forum:") {
            let client = qq_official_build_http_client(&credentials)?;
            return qq_post_forum_comment(&client, credentials.api_base_url(), &access_token, &reply, &text).await;
        }
        return reply
            .send(
                &credentials,
                &access_token,
                qq_official_build_text_body(scope, &text),
            )
            .await;
    }

    let mut last_message_id = String::new();
    let mut delivered_any = false;
    let mut pending_text = String::new();

    for item in &items {
        match item.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => {
                let Some(text) = item.get("text").and_then(Value::as_str) else {
                    continue;
                };
                if text.trim().is_empty() {
                    continue;
                }
                pending_text.push_str(text);
            }
            "image" | "file" => {
                if !pending_text.trim().is_empty() {
                    let text = std::mem::take(&mut pending_text);
                    reply
                        .send(
                            &credentials,
                            &access_token,
                            qq_official_build_text_body(scope, &text),
                        )
                        .await
                        .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                    delivered_any = true;
                }
                let is_image = item.get("type").and_then(Value::as_str).unwrap_or("") == "image";
                let name =
                    remote_im_content_item_name(item, if is_image { "image.png" } else { "file" });
                let mime = remote_im_content_item_mime(
                    item,
                    if is_image {
                        "image/png"
                    } else {
                        "application/octet-stream"
                    },
                );
                let bytes = remote_im_content_item_bytes(item)
                    .await
                    .map_err(RemoteImSdkSendError::definitely_not_sent)
                    .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                let file_type = qq_official_upload_type_for_item(&name, &mime);
                // 先查窗口再上传文件，上传完还要按同一消息 ID 核对。
                reply
                    .check_window()
                    .await
                    .map_err(RemoteImSdkSendError::definitely_not_sent)
                    .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                let file_info = qq_official_upload_media(
                    &credentials,
                    &access_token,
                    scope,
                    &openid,
                    file_type,
                    &name,
                    &bytes,
                )
                .await
                .map_err(RemoteImSdkSendError::definitely_not_sent)
                .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                let body = serde_json::json!({
                    "msg_type": QQ_OFFICIAL_MSG_TYPE_MEDIA,
                    "media": { "file_info": file_info },
                });
                last_message_id = reply
                    .send(&credentials, &access_token, body)
                    .await
                    .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                delivered_any = true;
            }
            _ => {}
        }
    }

    if !pending_text.trim().is_empty() {
        let text = std::mem::take(&mut pending_text);
        last_message_id = reply
            .send(
                &credentials,
                &access_token,
                qq_official_build_text_body(scope, &text),
            )
            .await
            .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
        delivered_any = true;
    }

    if !delivered_any {
        return Err(RemoteImSdkSendError::definitely_not_sent(
            "QQ 官方机器人渠道发送内容为空",
        ));
    }
    Ok(last_message_id)
}

/// 把频道出站内容项收成一段文本；频道只支持文本，出现媒体项时直接拒绝整条发送。
fn qq_official_channel_text_from_items(items: &[Value]) -> Result<String, String> {
    if items
        .iter()
        .any(|item| item.get("type").and_then(Value::as_str).unwrap_or("") != "text")
    {
        return Err("QQ 官方频道机器人暂不支持发送图片或文件".to_string());
    }
    let text = items
        .iter()
        .filter_map(|item| item.get("text").and_then(Value::as_str))
        .collect::<String>();
    if text.trim().is_empty() {
        return Err("QQ 官方机器人渠道发送内容为空".to_string());
    }
    Ok(text)
}

/// 发送「输入中」状态；走主动消息路径，避免占用被动回复配额。
async fn qq_official_send_input_notify(
    channel: &RemoteImChannelConfig,
    contact_type: &str,
    contact_id: &str,
) -> Result<(), String> {
    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    let scope = qq_official_scope_for_contact_type(contact_type)
        .ok_or_else(|| "不支持的 QQ 官方机器人联系人类型".to_string())?;
    // 频道子频道接口不支持「输入中」状态，静默跳过。
    if scope == QqOfficialSendScope::Channel {
        return Ok(());
    }
    let openid = contact_id.trim();
    if openid.is_empty() {
        return Err("联系人标识为空".to_string());
    }
    let access_token = qq_official_manager().access_token(channel).await?;
    let body = serde_json::json!({
        "msg_type": QQ_OFFICIAL_MSG_TYPE_INPUT_NOTIFY,
        "input_notify": {
            "input_type": 1,
            "input_second": QQ_OFFICIAL_INPUT_NOTIFY_SECONDS,
        },
    });
    qq_official_post_message_body(&credentials, &access_token, scope, openid, &body).await.map_err(|err| err.message)?;
    Ok(())
}
