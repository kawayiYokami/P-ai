use std::{future::Future, pin::Pin};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteImSdkSendErrorKind {
    DefinitelyNotSent,
    Uncertain,
}

#[derive(Debug, Clone)]
struct RemoteImSdkSendError {
    kind: RemoteImSdkSendErrorKind,
    message: String,
}

impl RemoteImSdkSendError {
    fn definitely_not_sent(message: impl Into<String>) -> Self {
        Self {
            kind: RemoteImSdkSendErrorKind::DefinitelyNotSent,
            message: message.into(),
        }
    }

    fn uncertain(message: impl Into<String>) -> Self {
        Self {
            kind: RemoteImSdkSendErrorKind::Uncertain,
            message: message.into(),
        }
    }

    fn after_confirmed_partial_delivery(mut self, delivered_any: bool) -> Self {
        if delivered_any {
            self.kind = RemoteImSdkSendErrorKind::Uncertain;
        }
        self
    }
}

fn remote_im_http_rejection_error(
    status: reqwest::StatusCode,
    message: impl Into<String>,
) -> RemoteImSdkSendError {
    let message = message.into();
    if status == reqwest::StatusCode::REQUEST_TIMEOUT || status.is_server_error() {
        RemoteImSdkSendError::uncertain(message)
    } else {
        RemoteImSdkSendError::definitely_not_sent(message)
    }
}

trait RemoteImSdk: Send + Sync {
    #[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))] // 在测试中使用
    fn platform(&self) -> RemoteImPlatform;
    fn validate_channel(&self, channel: &RemoteImChannelConfig) -> Result<(), String>;
    fn send_outbound<'a>(
        &'a self,
        channel: &'a RemoteImChannelConfig,
        contact: &'a RemoteImContact,
        payload: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, RemoteImSdkSendError>> + Send + 'a>>;
}

fn remote_im_payload_text(payload: &Value) -> String {
    payload
        .get("content")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|item| item.get("text").and_then(Value::as_str))
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn remote_im_onebot_message_segments(payload: &Value) -> Vec<Value> {
    let mut out = Vec::<Value>::new();
    let Some(items) = payload.get("content").and_then(Value::as_array) else {
        return out;
    };
    for item in items {
        let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
        match item_type {
            "text" => {
                let text = item.get("text").and_then(Value::as_str).unwrap_or("").trim();
                if text.is_empty() {
                    continue;
                }
                out.push(serde_json::json!({
                    "type": "text",
                    "data": {"text": text}
                }));
            }
            "image" => {
                let bytes_base64 = item
                    .get("bytesBase64")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty());
                let file_value = if let Some(b64) = bytes_base64 {
                    format!("base64://{b64}")
                } else {
                    item.get("path")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(str::to_string)
                        .unwrap_or_default()
                };
                if file_value.is_empty() {
                    continue;
                }
                let mut data = serde_json::json!({ "file": file_value });
                // 表情图走表情通道而不是普通图片：sub_type=1 + summary 让客户端按表情渲染。
                // 判据只看内容项自带的 sticker 标记，普通图片绝不加这两个字段——
                // 加了会把正常图片显示成表情，比发不出去更糟。
                if item
                    .get("sticker")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    data["sub_type"] = serde_json::json!(1);
                    data["summary"] = serde_json::json!("[动画表情]");
                }
                out.push(serde_json::json!({
                    "type": "image",
                    "data": data
                }));
            }
            "file" => {
                let bytes_base64 = item
                    .get("bytesBase64")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty());
                let file_value = if let Some(b64) = bytes_base64 {
                    format!("base64://{b64}")
                } else {
                    item
                        .get("path")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(str::to_string)
                        .unwrap_or_default()
                };
                if file_value.is_empty() {
                    continue;
                }
                out.push(serde_json::json!({
                    "type": "file",
                    "data": {"file": file_value}
                }));
            }
            _ => {}
        }
    }
    out
}

fn remote_im_payload_content_items(payload: &Value) -> Vec<Value> {
    payload
        .get("content")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn remote_im_payload_has_non_text_items(payload: &Value) -> bool {
    remote_im_payload_content_items(payload)
        .iter()
        .any(|item| item.get("type").and_then(Value::as_str).unwrap_or("") != "text")
}

fn remote_im_payload_media_summary(payload: &Value) -> Value {
    let items = remote_im_payload_content_items(payload);
    let mut text_count = 0usize;
    let mut image_count = 0usize;
    let mut file_count = 0usize;
    let mut unknown_count = 0usize;
    let mut image_mimes = Vec::<String>::new();
    let mut file_names = Vec::<String>::new();
    for item in items {
        match item.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => text_count += 1,
            "image" => {
                image_count += 1;
                if let Some(mime) = item.get("mime").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()) {
                    image_mimes.push(mime.to_string());
                }
            }
            "file" => {
                file_count += 1;
                if let Some(name) = item.get("name").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()) {
                    file_names.push(name.to_string());
                }
            }
            _ => unknown_count += 1,
        }
    }
    serde_json::json!({
        "textCount": text_count,
        "imageCount": image_count,
        "fileCount": file_count,
        "unknownCount": unknown_count,
        "imageMimes": image_mimes,
        "fileNames": file_names,
    })
}

fn remote_im_content_item_name(item: &Value, default_name: &str) -> String {
    item.get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(default_name)
        .to_string()
}

fn remote_im_content_item_mime(item: &Value, default_mime: &str) -> String {
    item.get("mime")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(default_mime)
        .to_string()
}

async fn remote_im_content_item_bytes(item: &Value) -> Result<Vec<u8>, String> {
    if let Some(b64) = item
        .get("bytesBase64")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        return B64
            .decode(b64)
            .map_err(|err| format!("解析内容项 bytesBase64 失败: {err}"));
    }
    let path = item
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "内容项缺少 bytesBase64 或 path".to_string())?;
    tokio::fs::read(path)
        .await
        .map_err(|err| format!("读取内容项文件失败: path={path}, err={err}"))
}

fn remote_im_file_ext_from_name(file_name: &str) -> String {
    std::path::Path::new(file_name)
        .extension()
        .and_then(|v| v.to_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("bin")
        .to_ascii_lowercase()
}

fn remote_im_credential_text(credentials: &Value, key: &str) -> String {
    credentials
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn remote_im_is_group_contact(contact: &RemoteImContact) -> bool {
    contact.remote_contact_type.trim().eq_ignore_ascii_case("group")
}

/// 戳一下联系人里的某个成员。
///
/// 抽象层只做平台分派：不是 OneBot v11 群聊就跳过，什么都没发生。
/// 戳一戳只是社交动作，任何一步不成就当没做成，不往上抛致命错误。
async fn remote_im_poke_contact_member(
    state: &AppState,
    contact_id: &str,
    member_id: &str,
) -> Result<(), String> {
    let member_id = member_id.trim();
    if member_id.is_empty() {
        return Ok(());
    }
    let contact = remote_im_get_contact_by_id(state, contact_id)?;
    if !matches!(contact.platform, RemoteImPlatform::OnebotV11) {
        return Ok(());
    }
    // 只有群聊才有「戳群成员」这个动作，私聊联系人的 id 不能当群号用。
    if !remote_im_is_group_contact(&contact) {
        return Ok(());
    }
    let manager = onebot_v11_ws_manager();
    if !manager.is_connected(&contact.channel_id).await {
        return Ok(());
    }
    manager
        .send_group_poke(&contact.channel_id, &contact.remote_contact_id, member_id)
        .await
}

fn remote_im_json_or_text(response_text: &str) -> Value {
    serde_json::from_str::<Value>(response_text).unwrap_or_else(|_| {
        serde_json::json!({
            "raw": response_text
        })
    })
}

fn remote_im_is_dingtalk_private_target_likely_conversation_id(remote_contact_id: &str) -> bool {
    remote_contact_id.trim().starts_with("cid")
}

fn remote_im_log(level: &str, event: &str, fields: Value) {
    // 一条日志一句话：前缀 + 事件名 + 级别 + 摊平的「中文键=值」，不打 JSON。
    let mut message = format!("[远程IM] {event} 级别={level}");
    if let Some(object) = fields.as_object() {
        for (key, value) in object {
            let value_text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let value_text = if key == "app_secret" {
                remote_im_mask_secret(&value_text)
            } else {
                value_text
            };
            message.push(' ');
            message.push_str(remote_im_log_field_label(key));
            message.push('=');
            message.push_str(&value_text);
        }
    }
    match level.trim().to_ascii_uppercase().as_str() {
        "ERROR" => runtime_log_error(message),
        "WARN" => runtime_log_warn(message),
        "DEBUG" => runtime_log_debug(message),
        _ => runtime_log_info(message),
    }
}

/// 日志字段键名统一转中文；表外键原样保留英文，避免自行发明语义。
fn remote_im_log_field_label(key: &str) -> &str {
    match key {
        "channel_id" => "渠道",
        "remote_contact_id" => "远程联系人",
        "contact_id" => "联系人",
        "status" => "状态",
        "trigger" => "触发",
        "task_name" => "任务",
        "error" => "错误",
        "duration_ms" => "耗时",
        "type" => "类型",
        "segment_type" => "分段类型",
        "text" => "文本",
        "content" => "内容",
        "text_len" => "文本长度",
        "message_id" => "消息",
        "message" => "消息内容",
        "content_count" => "内容数",
        "content_item_count" => "内容条数",
        "action" => "动作",
        "token_present" => "凭证存在",
        "token_masked" => "凭证掩码",
        "token" => "凭证",
        "raw_size" => "原始体积",
        "raw" => "原文",
        "receive_id_type" => "接收方类型",
        "receive_id" => "接收方",
        "send_mode" => "发送方式",
        "is_group" => "群聊",
        "group_id" => "群",
        "user_id" => "用户",
        "name" => "名称",
        "msgtype" | "msg_type" => "消息类型",
        "image_name" => "图片名",
        "image_mime" => "图片格式",
        "image_key" => "图片键",
        "file_name" => "文件名",
        "file_key" => "文件键",
        "file" => "文件",
        "message_length" => "消息长度",
        "payload_summary" => "载荷摘要",
        "data" => "数据",
        "app_id" => "应用编号",
        "app_secret" => "应用密钥",
        other => other,
    }
}

/// 密钥只留前 4 位，其余固定打码。
fn remote_im_mask_secret(secret: &str) -> String {
    let head = secret.trim().chars().take(4).collect::<String>();
    if head.is_empty() {
        return "***".to_string();
    }
    format!("{head}***")
}

include!("remote_im/feishu_sdk.rs");

struct DingtalkSdk;

impl DingtalkSdk {
    async fn access_token(&self, channel: &RemoteImChannelConfig) -> Result<String, String> {
        let started = std::time::Instant::now();
        remote_im_log(
            "INFO",
            "dingtalk.access_token",
            serde_json::json!({
                "task_name": "dingtalk.access_token",
                "trigger": "remote_im_outbound",
                "channel_id": channel.id,
                "status": "开始"
            }),
        );
        let client_id = remote_im_credential_text(&channel.credentials, "clientId");
        let client_secret = remote_im_credential_text(&channel.credentials, "clientSecret");
        if client_id.is_empty() || client_secret.is_empty() {
            let err = format!("dingtalk channel '{}' missing clientId/clientSecret", channel.id);
            remote_im_log(
                "ERROR",
                "dingtalk.access_token",
                serde_json::json!({
                    "task_name": "dingtalk.access_token",
                    "trigger": "remote_im_outbound",
                    "channel_id": channel.id,
                    "status": "失败",
                    "error": err,
                    "duration_ms": started.elapsed().as_millis()
                }),
            );
            return Err(err);
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .map_err(|err| {
                let msg = format!("build dingtalk client failed: {err}");
                remote_im_log(
                    "ERROR",
                    "dingtalk.access_token",
                    serde_json::json!({
                        "task_name": "dingtalk.access_token",
                        "trigger": "remote_im_outbound",
                        "channel_id": channel.id,
                        "status": "失败",
                        "error": msg,
                        "duration_ms": started.elapsed().as_millis()
                    }),
                );
                msg
            })?;
        let response = client
            .post("https://api.dingtalk.com/v1.0/oauth2/accessToken")
            .json(&serde_json::json!({
                "appKey": client_id,
                "appSecret": client_secret
            }))
            .send()
            .await
            .map_err(|err| {
                let msg = format!("dingtalk token request failed: {err}");
                remote_im_log(
                    "ERROR",
                    "dingtalk.access_token",
                    serde_json::json!({
                        "task_name": "dingtalk.access_token",
                        "trigger": "remote_im_outbound",
                        "channel_id": channel.id,
                        "status": "失败",
                        "error": msg,
                        "duration_ms": started.elapsed().as_millis()
                    }),
                );
                msg
            })?;
        let body = response
            .json::<Value>()
            .await
            .map_err(|err| {
                let msg = format!("parse dingtalk token response failed: {err}");
                remote_im_log(
                    "ERROR",
                    "dingtalk.access_token",
                    serde_json::json!({
                        "task_name": "dingtalk.access_token",
                        "trigger": "remote_im_outbound",
                        "channel_id": channel.id,
                        "status": "失败",
                        "error": msg,
                        "duration_ms": started.elapsed().as_millis()
                    }),
                );
                msg
            })?;
        let token = body
            .get("accessToken")
            .and_then(Value::as_str)
            .or_else(|| {
                body.get("data")
                    .and_then(|v| v.get("accessToken"))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .unwrap_or("");
        if token.is_empty() {
            let err = format!("dingtalk token missing: {}", body);
            remote_im_log(
                "ERROR",
                "dingtalk.access_token",
                serde_json::json!({
                    "task_name": "dingtalk.access_token",
                    "trigger": "remote_im_outbound",
                    "channel_id": channel.id,
                    "status": "失败",
                    "token_present": false,
                    "error": err,
                    "duration_ms": started.elapsed().as_millis()
                }),
            );
            return Err(err);
        }
        remote_im_log(
            "INFO",
            "dingtalk.access_token",
            serde_json::json!({
                "task_name": "dingtalk.access_token",
                "trigger": "remote_im_outbound",
                "channel_id": channel.id,
                "status": "完成",
                "token_present": true,
                "duration_ms": started.elapsed().as_millis()
            }),
        );
        Ok(token.to_string())
    }

    // ========== input validation ==========
    fn validate_and_get_text(&self, payload: &Value) -> Result<String, String> {
        let text = remote_im_payload_text(payload);
        if text.trim().is_empty() {
            return Err("dingtalk outbound text is empty".to_string());
        }
        Ok(text)
    }

    // ========== auth ==========
    async fn access_token_for_channel(
        &self,
        channel: &RemoteImChannelConfig,
    ) -> Result<String, String> {
        self.access_token(channel).await
    }

    fn get_robot_code(&self, channel: &RemoteImChannelConfig) -> Option<String> {
        let robot_code = remote_im_credential_text(&channel.credentials, "robotCode");
        if !robot_code.is_empty() {
            return Some(robot_code);
        }
        let client_id = remote_im_credential_text(&channel.credentials, "clientId");
        if client_id.is_empty() {
            return None;
        }
        Some(client_id)
    }

    fn session_webhook_from_contact(&self, contact: &RemoteImContact) -> Option<String> {
        contact
            .dingtalk_session_webhook
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
    }

    fn session_webhook_expired(&self, contact: &RemoteImContact) -> bool {
        let Some(expired_ms) = contact.dingtalk_session_webhook_expired_time else {
            return false;
        };
        let now_ms = chrono::Utc::now().timestamp_millis();
        now_ms >= expired_ms
    }

    fn validate_target_is_private(&self, contact: &RemoteImContact) -> Result<(), String> {
        let is_group = contact.remote_contact_type.trim().eq_ignore_ascii_case("group");
        if !is_group
            && remote_im_is_dingtalk_private_target_likely_conversation_id(
                &contact.remote_contact_id,
            )
        {
            return Err("dingtalk private outbound expects userId/staffId, got conversation id".to_string());
        }
        Ok(())
    }

    // ========== request build ==========
    fn build_request_body(
        &self,
        is_group: bool,
        contact: &RemoteImContact,
        robot_code: &str,
        msg_key: &str,
        msg_param: Value,
    ) -> (String, Value) {
        if is_group {
            (
                "https://api.dingtalk.com/v1.0/robot/groupMessages/send".to_string(),
                serde_json::json!({
                    "msgKey": msg_key,
                    "msgParam": msg_param.to_string(),
                    "openConversationId": contact.remote_contact_id,
                    "robotCode": robot_code
                }),
            )
        } else {
            (
                "https://api.dingtalk.com/v1.0/robot/oToMessages/batchSend".to_string(),
                serde_json::json!({
                    "robotCode": robot_code,
                    "userIds": [contact.remote_contact_id],
                    "msgKey": msg_key,
                    "msgParam": msg_param.to_string()
                }),
            )
        }
    }

    async fn upload_media_id(
        &self,
        client: &reqwest::Client,
        token: &str,
        media_type: &str,
        file_name: &str,
        mime: &str,
        raw: Vec<u8>,
    ) -> Result<String, String> {
        let part = reqwest::multipart::Part::bytes(raw)
            .file_name(file_name.to_string())
            .mime_str(mime)
            .map_err(|err| format!("build dingtalk media part mime failed: {err}"))?;
        let form = reqwest::multipart::Form::new().part("media", part);
        let response = client
            .post(format!(
                "https://oapi.dingtalk.com/media/upload?access_token={token}&type={media_type}"
            ))
            .multipart(form)
            .send()
            .await
            .map_err(|err| format!("dingtalk media upload failed: {err}"))?;
        let body = response
            .json::<Value>()
            .await
            .map_err(|err| format!("parse dingtalk media upload response failed: {err}"))?;
        if body.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0 {
            return Err(format!("dingtalk media upload rejected: {}", body));
        }
        let media_id = body
            .get("media_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if media_id.is_empty() {
            return Err(format!("dingtalk media upload missing media_id: {}", body));
        }
        Ok(media_id)
    }

    // ========== http send/parse ==========
    async fn send_and_parse(
        &self,
        client: &reqwest::Client,
        url: String,
        token: &str,
        body: &Value,
    ) -> Result<Value, RemoteImSdkSendError> {
        let response = client
            .post(url)
            .header("x-acs-dingtalk-access-token", token)
            .header(CONTENT_TYPE, "application/json")
            .json(body)
            .send()
            .await
            .map_err(|err| RemoteImSdkSendError::uncertain(format!("dingtalk send failed: {err}")))?;
        let status = response.status();
        let response_text = response
            .text()
            .await
            .map_err(|err| {
                RemoteImSdkSendError::uncertain(format!(
                    "read dingtalk send response failed: {err}"
                ))
            })?;
        let parsed = remote_im_json_or_text(&response_text);
        if !status.is_success() {
            return Err(remote_im_http_rejection_error(
                status,
                format!(
                "dingtalk send rejected http {}: {}",
                status.as_u16(),
                parsed
                ),
            ));
        }
        if parsed.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0
            || parsed.get("code").and_then(Value::as_i64).unwrap_or(0) != 0
        {
            return Err(RemoteImSdkSendError::definitely_not_sent(format!(
                "dingtalk send rejected: {}",
                parsed
            )));
        }
        Ok(parsed)
    }

    async fn send_via_session_webhook(
        &self,
        client: &reqwest::Client,
        webhook: &str,
        text: &str,
    ) -> Result<Value, RemoteImSdkSendError> {
        let response = client
            .post(webhook)
            .header(CONTENT_TYPE, "application/json")
            .json(&serde_json::json!({
                "msgtype": "text",
                "text": {
                    "content": text
                }
            }))
            .send()
            .await
            .map_err(|err| {
                RemoteImSdkSendError::uncertain(format!(
                    "dingtalk sessionWebhook send failed: {err}"
                ))
            })?;

        let status = response.status();
        let response_text = response
            .text()
            .await
            .map_err(|err| {
                RemoteImSdkSendError::uncertain(format!(
                    "read dingtalk sessionWebhook response failed: {err}"
                ))
            })?;
        let parsed = remote_im_json_or_text(&response_text);
        if !status.is_success() {
            return Err(remote_im_http_rejection_error(
                status,
                format!(
                "dingtalk sessionWebhook rejected http {}: {}",
                status.as_u16(),
                parsed
                ),
            ));
        }
        if parsed.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0
            || parsed.get("code").and_then(Value::as_i64).unwrap_or(0) != 0
        {
            return Err(RemoteImSdkSendError::definitely_not_sent(format!(
                "dingtalk sessionWebhook rejected: {}",
                parsed
            )));
        }
        Ok(parsed)
    }

    fn process_query_key_from_response(&self, body: &Value) -> String {
        body.get("processQueryKey")
            .and_then(Value::as_str)
            .or_else(|| {
                body.get("data")
                    .and_then(|v| v.get("processQueryKey"))
                    .and_then(Value::as_str)
            })
            .unwrap_or_default()
            .to_string()
    }

    fn log_outcome(
        &self,
        level: &str,
        channel: &RemoteImChannelConfig,
        contact: &RemoteImContact,
        is_group: bool,
        content_count: usize,
        text_len: usize,
        started: std::time::Instant,
        status: &str,
        process_query_key: Option<&str>,
        error: Option<&str>,
        send_mode: Option<&str>,
    ) {
        let mut fields = serde_json::json!({
            "task_name": "dingtalk.send_outbound",
            "trigger": "remote_im_outbound",
            "channel_id": channel.id,
            "contact_id": contact.id,
            "remote_contact_id": contact.remote_contact_id,
            "is_group": is_group,
            "content_item_count": content_count,
            "message_length": text_len,
            "status": status,
            "duration_ms": started.elapsed().as_millis()
        });
        if let Some(value) = process_query_key {
            if let Some(obj) = fields.as_object_mut() {
                obj.insert("process_query_key".to_string(), serde_json::json!(value));
            }
        }
        if let Some(value) = error {
            if let Some(obj) = fields.as_object_mut() {
                obj.insert("error".to_string(), serde_json::json!(value));
            }
        }
        if let Some(value) = send_mode {
            if let Some(obj) = fields.as_object_mut() {
                obj.insert("send_mode".to_string(), serde_json::json!(value));
            }
        }
        remote_im_log(level, "dingtalk.send_outbound", fields);
    }
}

impl RemoteImSdk for DingtalkSdk {
    fn platform(&self) -> RemoteImPlatform {
        RemoteImPlatform::Dingtalk
    }

    fn validate_channel(&self, channel: &RemoteImChannelConfig) -> Result<(), String> {
        if remote_im_credential_text(&channel.credentials, "clientId").is_empty()
            || remote_im_credential_text(&channel.credentials, "clientSecret").is_empty()
        {
            return Err(format!("dingtalk channel '{}' credentials invalid", channel.id));
        }
        Ok(())
    }

    fn send_outbound<'a>(
        &'a self,
        channel: &'a RemoteImChannelConfig,
        contact: &'a RemoteImContact,
        payload: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, RemoteImSdkSendError>> + Send + 'a>> {
        Box::pin(async move {
            let started = std::time::Instant::now();
            let items = remote_im_payload_content_items(payload);
            if items.is_empty() {
                return Err(RemoteImSdkSendError::definitely_not_sent(
                    "dingtalk outbound content is empty",
                ));
            }
            let content_count = items.len();
            let is_group = contact.remote_contact_type.trim().eq_ignore_ascii_case("group");
            let text_preview = remote_im_payload_text(payload);
            let has_non_text = remote_im_payload_has_non_text_items(payload);
            let has_session_webhook = self.session_webhook_from_contact(contact).is_some() && !has_non_text;
            let has_robot_code = self.get_robot_code(channel).is_some();
            let default_mode = if has_non_text {
                "openapi_media"
            } else if has_session_webhook {
                "stream_session_webhook"
            } else if has_robot_code {
                "openapi_robot"
            } else {
                "none"
            };
            self.log_outcome(
                "INFO",
                channel,
                contact,
                is_group,
                content_count,
                text_preview.len(),
                started,
                "开始",
                None,
                None,
                Some(default_mode),
            );
            remote_im_log(
                "INFO",
                "dingtalk.send_outbound_payload",
                serde_json::json!({
                    "task_name": "dingtalk.send_outbound_payload",
                    "trigger": "remote_im_outbound",
                    "channel_id": channel.id,
                    "contact_id": contact.id,
                    "remote_contact_id": contact.remote_contact_id,
                    "send_mode": default_mode,
                    "payload_summary": remote_im_payload_media_summary(payload),
                    "status": "开始"
                }),
            );

            let client = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .build()
            {
                Ok(client) => client,
                Err(err) => {
                    let message = format!("build dingtalk client failed: {err}");
                    self.log_outcome(
                        "ERROR",
                        channel,
                        contact,
                        is_group,
                        content_count,
                        text_preview.len(),
                        started,
                        "失败",
                        None,
                        Some(&message),
                        None,
                    );
                    return Err(RemoteImSdkSendError::definitely_not_sent(message));
                }
            };

            // ========== stream session webhook ==========
            if let Some(webhook) = self.session_webhook_from_contact(contact) {
                if !has_non_text {
                    if self.session_webhook_expired(contact) {
                        let err =
                            "dingtalk sessionWebhook 已过期，请等待联系人发送新消息后再回复".to_string();
                        self.log_outcome(
                            "ERROR",
                            channel,
                            contact,
                            is_group,
                            content_count,
                            text_preview.len(),
                            started,
                            "失败",
                            None,
                            Some(&err),
                            Some("stream_session_webhook"),
                        );
                        return Err(RemoteImSdkSendError::definitely_not_sent(err));
                    }
                    let text = match self.validate_and_get_text(payload) {
                        Ok(text) => text,
                        Err(err) => {
                            self.log_outcome(
                                "ERROR",
                                channel,
                                contact,
                                is_group,
                                content_count,
                                0,
                                started,
                                "失败",
                                None,
                                Some(&err),
                                Some("stream_session_webhook"),
                            );
                            return Err(RemoteImSdkSendError::definitely_not_sent(err));
                        }
                    };
                    let parsed = match self.send_via_session_webhook(&client, &webhook, &text).await {
                        Ok(parsed) => parsed,
                        Err(err) => {
                            self.log_outcome(
                                "ERROR",
                                channel,
                                contact,
                                is_group,
                                content_count,
                                text.len(),
                                started,
                                "失败",
                                None,
                                Some(&err.message),
                                Some("stream_session_webhook"),
                            );
                            return Err(err);
                        }
                    };
                    let message_id = parsed
                        .get("processQueryKey")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    self.log_outcome(
                        "INFO",
                        channel,
                        contact,
                        is_group,
                        content_count,
                        text.len(),
                        started,
                        "完成",
                        Some(&message_id),
                        None,
                        Some("stream_session_webhook"),
                    );
                    return Ok(message_id);
                }
            }

            // ========== openapi fallback ==========
            let Some(robot_code) = self.get_robot_code(channel) else {
                let err =
                    "dingtalk 非文本发送缺少可用发送身份：未找到 robotCode，且 clientId 也不可用"
                        .to_string();
                self.log_outcome(
                    "ERROR",
                    channel,
                    contact,
                    is_group,
                    content_count,
                    text_preview.len(),
                    started,
                    "失败",
                    None,
                    Some(&err),
                    Some("none"),
                );
                return Err(RemoteImSdkSendError::definitely_not_sent(err));
            };
            if let Err(err) = self.validate_target_is_private(contact) {
                self.log_outcome(
                    "ERROR",
                    channel,
                    contact,
                    is_group,
                    content_count,
                    text_preview.len(),
                    started,
                    "失败",
                    None,
                    Some(&err),
                    Some("openapi_robot"),
                );
                return Err(RemoteImSdkSendError::definitely_not_sent(err));
            }
            let token = match self.access_token_for_channel(channel).await {
                Ok(token) => token,
                Err(err) => {
                    self.log_outcome(
                        "ERROR",
                        channel,
                        contact,
                        is_group,
                        content_count,
                        text_preview.len(),
                        started,
                        "失败",
                        None,
                        Some(&err),
                        Some("openapi_robot"),
                    );
                    return Err(RemoteImSdkSendError::definitely_not_sent(err));
                }
            };
            let mut process_query_key = String::new();
            let mut delivered_any = false;
            for item in &items {
                let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                let (msg_key, msg_param) = match item_type {
                    "text" => {
                        let text = item.get("text").and_then(Value::as_str).unwrap_or("").trim();
                        if text.is_empty() {
                            continue;
                        }
                        ("sampleText".to_string(), serde_json::json!({ "content": text }))
                    }
                    "image" => {
                        let image_name = remote_im_content_item_name(item, "image.png");
                        let image_mime = remote_im_content_item_mime(item, "image/png");
                        let image_raw = remote_im_content_item_bytes(item)
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                        let media_id = self
                            .upload_media_id(&client, &token, "image", &image_name, &image_mime, image_raw)
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                        (
                            "sampleImageMsg".to_string(),
                            serde_json::json!({ "photoURL": media_id }),
                        )
                    }
                    "file" => {
                        let file_name = remote_im_content_item_name(item, "attachment.bin");
                        let file_mime = remote_im_content_item_mime(item, "application/octet-stream");
                        let file_raw = remote_im_content_item_bytes(item)
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                        let media_id = self
                            .upload_media_id(&client, &token, "file", &file_name, &file_mime, file_raw)
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                        (
                            "sampleFile".to_string(),
                            serde_json::json!({
                                "mediaId": media_id,
                                "fileName": file_name,
                                "fileType": remote_im_file_ext_from_name(&file_name),
                            }),
                        )
                    }
                    _ => continue,
                };
                let (url, body) =
                    self.build_request_body(is_group, contact, &robot_code, &msg_key, msg_param);
                let parsed = match self.send_and_parse(&client, url, &token, &body).await {
                    Ok(parsed) => parsed,
                    Err(err) => {
                        self.log_outcome(
                            "ERROR",
                            channel,
                            contact,
                            is_group,
                            content_count,
                            text_preview.len(),
                            started,
                            "失败",
                            None,
                            Some(&err.message),
                            Some("openapi_robot"),
                        );
                        return Err(err.after_confirmed_partial_delivery(delivered_any));
                    }
                };
                delivered_any = true;
                let current = self.process_query_key_from_response(&parsed);
                if !current.trim().is_empty() {
                    process_query_key = current;
                }
            }
            if process_query_key.trim().is_empty() {
                let err = "钉钉发送被跳过：未生成任何可发送消息".to_string();
                self.log_outcome(
                    "WARN",
                    channel,
                    contact,
                    is_group,
                    content_count,
                    text_preview.len(),
                    started,
                    "跳过",
                    None,
                    Some(&err),
                    Some("openapi_robot"),
                );
                return Err(RemoteImSdkSendError::uncertain(err));
            }

            // ========== final logging ==========
            self.log_outcome(
                "INFO",
                channel,
                contact,
                is_group,
                content_count,
                text_preview.len(),
                started,
                "完成",
                Some(&process_query_key),
                None,
                Some("openapi_robot"),
            );
            Ok(process_query_key)
        })
    }
}

struct OnebotV11Sdk;

impl RemoteImSdk for OnebotV11Sdk {
    fn platform(&self) -> RemoteImPlatform {
        RemoteImPlatform::OnebotV11
    }

    fn validate_channel(&self, channel: &RemoteImChannelConfig) -> Result<(), String> {
        let ws_port = channel
            .credentials
            .get("wsPort")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if ws_port == 0 {
            return Err(format!("onebot v11 channel '{}' missing wsPort", channel.id));
        }
        Ok(())
    }

    fn send_outbound<'a>(
        &'a self,
        channel: &'a RemoteImChannelConfig,
        contact: &'a RemoteImContact,
        payload: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, RemoteImSdkSendError>> + Send + 'a>> {
        Box::pin(async move {
            let mut segments = remote_im_onebot_message_segments(payload);
            if segments.is_empty() {
                return Err(RemoteImSdkSendError::definitely_not_sent(
                    "onebot v11 outbound content is empty",
                ));
            }
            // OneBot v11 官方回复段：只带 id，其他 SDK 不读这个字段。
            if let Some(target) = payload
                .get("reply_target_platform_message_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                segments.insert(
                    0,
                    serde_json::json!({"type": "reply", "data": {"id": target}}),
                );
            }

            let manager = onebot_v11_ws_manager();
            if !manager.is_connected(&channel.id).await {
                return Err(RemoteImSdkSendError::definitely_not_sent(format!(
                    "onebot v11 channel '{}' not connected",
                    channel.id
                )));
            }

            let action = if remote_im_is_group_contact(contact) {
                "send_group_msg"
            } else {
                "send_private_msg"
            };

            let params = if action == "send_group_msg" {
                serde_json::json!({
                    "group_id": contact.remote_contact_id,
                    "message": segments
                })
            } else {
                serde_json::json!({
                    "user_id": contact.remote_contact_id,
                    "message": segments
                })
            };

            let started = std::time::Instant::now();
            remote_im_log(
                "INFO",
                "onebot.send_outbound",
                serde_json::json!({
                    "channel_id": channel.id,
                    "action": action,
                    "remote_contact_id": contact.remote_contact_id,
                    "status": "开始",
                    "payload_summary": remote_im_payload_media_summary(payload)
                }),
            );
            let result = match manager
                .call_api_classified(&channel.id, action, params, 10000)
                .await
            {
                Ok(value) => value,
                Err(err) => {
                    remote_im_log(
                        "ERROR",
                        "onebot.send_outbound",
                        serde_json::json!({
                            "channel_id": channel.id,
                            "action": action,
                            "remote_contact_id": contact.remote_contact_id,
                            "status": "失败",
                            "error": err.message,
                            "duration_ms": started.elapsed().as_millis()
                        }),
                    );
                    return Err(err);
                }
            };
            
            // 提取 message_id
            let message_id = result
                .get("message_id")
                .map(|v| {
                    if let Some(id) = v.as_i64() {
                        id.to_string()
                    } else {
                        v.as_str().unwrap_or_default().to_string()
                    }
                })
                .unwrap_or_default();
            remote_im_log(
                "INFO",
                "onebot.send_outbound",
                serde_json::json!({
                    "channel_id": channel.id,
                    "action": action,
                    "remote_contact_id": contact.remote_contact_id,
                    "status": "完成",
                    "message_id": message_id,
                    "duration_ms": started.elapsed().as_millis()
                }),
            );

            Ok(message_id)
        })
    }
}

struct WeixinOcSdk;

impl RemoteImSdk for WeixinOcSdk {
    fn platform(&self) -> RemoteImPlatform {
        RemoteImPlatform::WeixinOc
    }

    fn validate_channel(&self, channel: &RemoteImChannelConfig) -> Result<(), String> {
        let credentials = WeixinOcCredentials::from_value(&channel.credentials);
        if credentials.normalized_base_url().trim().is_empty() {
            return Err(format!("weixin_oc channel '{}' missing baseUrl", channel.id));
        }
        if credentials.token.trim().is_empty() {
            return Err(format!("weixin_oc channel '{}' missing token, please login first", channel.id));
        }
        Ok(())
    }

    fn send_outbound<'a>(
        &'a self,
        channel: &'a RemoteImChannelConfig,
        contact: &'a RemoteImContact,
        payload: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, RemoteImSdkSendError>> + Send + 'a>> {
        Box::pin(async move {
            let started = std::time::Instant::now();
            let content_count = remote_im_payload_content_items(payload).len();
            remote_im_log(
                "INFO",
                "weixin_oc.send_outbound",
                serde_json::json!({
                    "task_name": "weixin_oc.send_outbound",
                    "trigger": "remote_im_outbound",
                    "channel_id": channel.id,
                    "remote_contact_id": contact.remote_contact_id,
                    "status": "开始",
                    "content_count": content_count,
                    "payload_summary": remote_im_payload_media_summary(payload),
                }),
            );
            let send_result = async {
                if let Some(remaining) = weixin_oc_manager()
                    .channel_pause_remaining_secs(&channel.id)
                    .await
                {
                    return Err(RemoteImSdkSendError::definitely_not_sent(format!(
                        "个人微信渠道登录态失效，已暂停发送，剩余 {} 秒，需重新扫码登录",
                        remaining
                    )));
                }
                let credentials = WeixinOcCredentials::from_value(&channel.credentials);
                let items = remote_im_payload_content_items(payload);
                if items.is_empty() {
                    return Err(RemoteImSdkSendError::definitely_not_sent(
                        "个人微信渠道发送内容为空",
                    ));
                }
                let context_token = weixin_oc_manager()
                    .get_context_token(&channel.id, &contact.remote_contact_id)
                    .await;
                if context_token.as_deref().map(str::trim).unwrap_or("").is_empty() {
                    remote_im_log(
                        "WARN",
                        "weixin_oc.send_outbound",
                        serde_json::json!({
                            "task_name": "weixin_oc.send_outbound",
                            "trigger": "remote_im_outbound",
                            "channel_id": channel.id,
                            "remote_contact_id": contact.remote_contact_id,
                            "status": "开始",
                            "context_token": "缺失",
                            "handling": "无会话凭据仍按原协议发送，服务端预计以 ret=-2 prepare failed 拒绝；恢复方式是对方先发一条消息",
                        }),
                    );
                }
                let client = build_weixin_oc_http_client(credentials.normalized_api_timeout_ms())
                    .map_err(RemoteImSdkSendError::definitely_not_sent)?;
                let mut pending_text = String::new();
                let mut last_message_id = String::new();
                let mut delivered_any = false;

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
                        "image" => {
                            if !pending_text.trim().is_empty() {
                                remote_im_log(
                                    "INFO",
                                    "weixin_oc.send_outbound.segment",
                                    serde_json::json!({
                                        "task_name": "weixin_oc.send_outbound.segment",
                                        "trigger": "remote_im_outbound",
                                        "channel_id": channel.id,
                                        "remote_contact_id": contact.remote_contact_id,
                                        "status": "开始",
                                        "segment_type": "text",
                                        "text_len": pending_text.chars().count(),
                                    }),
                                );
                                weixin_oc_send_text_message(
                                    credentials.clone(),
                                    &contact.remote_contact_id,
                                    pending_text.as_str(),
                                    context_token.as_deref(),
                                )
                                .await
                                .map_err(|err| {
                                    err.after_confirmed_partial_delivery(delivered_any)
                                })?;
                                delivered_any = true;
                                pending_text.clear();
                            }
                            let image_name = remote_im_content_item_name(item, "image.png");
                            let image_mime = remote_im_content_item_mime(item, "image/png");
                            let image_raw = remote_im_content_item_bytes(item)
                                .await
                                .map_err(RemoteImSdkSendError::definitely_not_sent)
                                .map_err(|err| {
                                    err.after_confirmed_partial_delivery(delivered_any)
                                })?;
                            let is_gif = image_mime.trim().eq_ignore_ascii_case("image/gif")
                                || std::path::Path::new(image_name.as_str())
                                    .extension()
                                    .and_then(|value| value.to_str())
                                    .map(|value| value.trim().eq_ignore_ascii_case("gif"))
                                    .unwrap_or(false);
                            let (upload_media_type, item_type) = if is_gif {
                                (WEIXIN_OC_FILE_UPLOAD_TYPE, WEIXIN_OC_FILE_ITEM_TYPE)
                            } else {
                                (WEIXIN_OC_IMAGE_UPLOAD_TYPE, WEIXIN_OC_IMAGE_ITEM_TYPE)
                            };
                            remote_im_log(
                                "INFO",
                                "weixin_oc.send_outbound.segment",
                                serde_json::json!({
                                    "task_name": "weixin_oc.send_outbound.segment",
                                    "trigger": "remote_im_outbound",
                                    "channel_id": channel.id,
                                    "remote_contact_id": contact.remote_contact_id,
                                    "status": "开始",
                                    "segment_type": if item_type == WEIXIN_OC_FILE_ITEM_TYPE { "gif_as_file" } else { "image" },
                                    "image_name": image_name,
                                    "image_mime": image_mime,
                                    "raw_size": image_raw.len(),
                                }),
                            );
                            let media_item = weixin_oc_prepare_outbound_media_item(
                                &client,
                                &credentials,
                                &contact.remote_contact_id,
                                upload_media_type,
                                item_type,
                                &image_name,
                                &image_raw,
                            )
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| {
                                err.after_confirmed_partial_delivery(delivered_any)
                            })?;
                            last_message_id = weixin_oc_send_message_items(
                                credentials.clone(),
                                &contact.remote_contact_id,
                                vec![media_item],
                                context_token.as_deref(),
                            )
                            .await
                            .map_err(|err| {
                                err.after_confirmed_partial_delivery(delivered_any)
                            })?;
                            delivered_any = true;
                        }
                        "file" => {
                            if !pending_text.trim().is_empty() {
                                remote_im_log(
                                    "INFO",
                                    "weixin_oc.send_outbound.segment",
                                    serde_json::json!({
                                        "task_name": "weixin_oc.send_outbound.segment",
                                        "trigger": "remote_im_outbound",
                                        "channel_id": channel.id,
                                        "remote_contact_id": contact.remote_contact_id,
                                        "status": "开始",
                                        "segment_type": "text",
                                        "text_len": pending_text.chars().count(),
                                    }),
                                );
                                weixin_oc_send_text_message(
                                    credentials.clone(),
                                    &contact.remote_contact_id,
                                    pending_text.as_str(),
                                    context_token.as_deref(),
                                )
                                .await
                                .map_err(|err| {
                                    err.after_confirmed_partial_delivery(delivered_any)
                                })?;
                                delivered_any = true;
                                pending_text.clear();
                            }
                            let file_name = remote_im_content_item_name(item, "attachment.bin");
                            let file_raw = remote_im_content_item_bytes(item)
                                .await
                                .map_err(RemoteImSdkSendError::definitely_not_sent)
                                .map_err(|err| {
                                    err.after_confirmed_partial_delivery(delivered_any)
                                })?;
                            remote_im_log(
                                "INFO",
                                "weixin_oc.send_outbound.segment",
                                serde_json::json!({
                                    "task_name": "weixin_oc.send_outbound.segment",
                                    "trigger": "remote_im_outbound",
                                    "channel_id": channel.id,
                                    "remote_contact_id": contact.remote_contact_id,
                                    "status": "开始",
                                    "segment_type": "file",
                                    "file_name": file_name,
                                    "raw_size": file_raw.len(),
                                }),
                            );
                            let media_item = weixin_oc_prepare_outbound_media_item(
                                &client,
                                &credentials,
                                &contact.remote_contact_id,
                                WEIXIN_OC_FILE_UPLOAD_TYPE,
                                WEIXIN_OC_FILE_ITEM_TYPE,
                                &file_name,
                                &file_raw,
                            )
                            .await
                            .map_err(RemoteImSdkSendError::definitely_not_sent)
                            .map_err(|err| {
                                err.after_confirmed_partial_delivery(delivered_any)
                            })?;
                            last_message_id = weixin_oc_send_message_items(
                                credentials.clone(),
                                &contact.remote_contact_id,
                                vec![media_item],
                                context_token.as_deref(),
                            )
                            .await
                            .map_err(|err| {
                                err.after_confirmed_partial_delivery(delivered_any)
                            })?;
                            delivered_any = true;
                        }
                        _ => {}
                    }
                }

                if !pending_text.trim().is_empty() {
                    remote_im_log(
                        "INFO",
                        "weixin_oc.send_outbound.segment",
                        serde_json::json!({
                            "task_name": "weixin_oc.send_outbound.segment",
                            "trigger": "remote_im_outbound",
                            "channel_id": channel.id,
                            "remote_contact_id": contact.remote_contact_id,
                            "status": "开始",
                            "segment_type": "text",
                            "text_len": pending_text.chars().count(),
                        }),
                    );
                    last_message_id = weixin_oc_send_text_message(
                        credentials.clone(),
                        &contact.remote_contact_id,
                        pending_text.as_str(),
                        context_token.as_deref(),
                    )
                    .await
                    .map_err(|err| err.after_confirmed_partial_delivery(delivered_any))?;
                    delivered_any = true;
                }

                if last_message_id.trim().is_empty() {
                    return Err(RemoteImSdkSendError::definitely_not_sent(
                        "个人微信渠道发送内容为空",
                    )
                    .after_confirmed_partial_delivery(delivered_any));
                }
                Ok(last_message_id)
            }
            .await;

            weixin_oc_manager()
                .stop_typing(&channel.id, &contact.remote_contact_id)
                .await;

            match send_result {
                Ok(message_id) => {
                    remote_im_log(
                        "INFO",
                        "weixin_oc.send_outbound",
                        serde_json::json!({
                            "task_name": "weixin_oc.send_outbound",
                            "trigger": "remote_im_outbound",
                            "channel_id": channel.id,
                            "remote_contact_id": contact.remote_contact_id,
                            "status": "完成",
                            "message_id": message_id,
                            "content_count": content_count,
                            "duration_ms": started.elapsed().as_millis(),
                        }),
                    );
                    Ok(message_id)
                }
                Err(err) => {
                    // 官方 sendMessage 口径：非零 ret 只抛错，不在这里触发暂停；
                    // 登录态失效由长轮询命中 -14 后统一暂停（对齐 openclaw protocol.md）。
                    remote_im_log(
                        "ERROR",
                        "weixin_oc.send_outbound",
                        serde_json::json!({
                            "task_name": "weixin_oc.send_outbound",
                            "trigger": "remote_im_outbound",
                            "channel_id": channel.id,
                            "remote_contact_id": contact.remote_contact_id,
                            "status": "失败",
                            "content_count": content_count,
                            "duration_ms": started.elapsed().as_millis(),
                            "error": &err.message,
                        }),
                    );
                    Err(err)
                }
            }
        })
    }
}

struct QqOfficialSdk;

impl RemoteImSdk for QqOfficialSdk {
    fn platform(&self) -> RemoteImPlatform {
        RemoteImPlatform::QqOfficial
    }

    fn validate_channel(&self, channel: &RemoteImChannelConfig) -> Result<(), String> {
        let credentials = QqOfficialCredentials::from_value(&channel.credentials);
        if credentials.normalized_app_id().is_empty() {
            return Err(format!("qq official channel '{}' missing appId", channel.id));
        }
        if credentials.normalized_app_secret().is_empty() {
            return Err(format!(
                "qq official channel '{}' missing appSecret",
                channel.id
            ));
        }
        Ok(())
    }

    fn send_outbound<'a>(
        &'a self,
        channel: &'a RemoteImChannelConfig,
        contact: &'a RemoteImContact,
        payload: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, RemoteImSdkSendError>> + Send + 'a>> {
        Box::pin(async move { qq_official_send_outbound(channel, contact, payload).await })
    }
}

fn remote_im_sdk_for_platform(platform: &RemoteImPlatform) -> Box<dyn RemoteImSdk> {
    match platform {
        RemoteImPlatform::Feishu => Box::new(FeishuSdk),
        RemoteImPlatform::Dingtalk => Box::new(DingtalkSdk),
        RemoteImPlatform::OnebotV11 => Box::new(OnebotV11Sdk),
        RemoteImPlatform::WeixinOc => Box::new(WeixinOcSdk),
        RemoteImPlatform::QqOfficial => Box::new(QqOfficialSdk),
    }
}

fn remote_im_payload_with_channel_markdown_filtered(
    channel: &RemoteImChannelConfig,
    payload: &Value,
) -> Value {
    if !channel.filter_markdown {
        return payload.clone();
    }
    let Some(content) = payload.get("content").and_then(Value::as_array) else {
        return payload.clone();
    };
    let filtered_content = remote_im_filter_markdown_content_items(channel, content.clone());
    let mut object = payload.as_object().cloned().unwrap_or_default();
    object.insert("content".to_string(), Value::Array(filtered_content));
    Value::Object(object)
}

#[cfg(test)]
fn remote_im_mock_send_via_sdk(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    payload: &Value,
) -> Option<Result<String, RemoteImSdkSendError>> {
    let mock_error = channel
        .credentials
        .get("mockSendError")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(err) = mock_error {
        let kind = if channel
            .credentials
            .get("mockSendErrorKind")
            .and_then(Value::as_str)
            == Some("uncertain")
        {
            RemoteImSdkSendErrorKind::Uncertain
        } else {
            RemoteImSdkSendErrorKind::DefinitelyNotSent
        };
        return Some(Err(RemoteImSdkSendError {
            kind,
            message: err.to_string(),
        }));
    }

    let mock_send_enabled = channel
        .credentials
        .get("mockSend")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !mock_send_enabled {
        return None;
    }

    let text_len = remote_im_payload_text(payload).chars().count();
    Some(Ok(format!(
        "mock:{}:{}:{}",
        channel.id, contact.remote_contact_id, text_len
    )))
}

async fn remote_im_send_via_sdk(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    payload: &Value,
) -> Result<String, RemoteImSdkSendError> {
    let filtered_payload = remote_im_payload_with_channel_markdown_filtered(channel, payload);

    #[cfg(test)]
    if let Some(mock_result) = remote_im_mock_send_via_sdk(channel, contact, &filtered_payload) {
        return mock_result;
    }

    let sdk = remote_im_sdk_for_platform(&channel.platform);
    sdk.validate_channel(channel)
        .map_err(RemoteImSdkSendError::definitely_not_sent)?;
    sdk.send_outbound(channel, contact, &filtered_payload).await
}

#[cfg(test)]
mod remote_im_adapter_tests {
    use super::*;

    fn mock_channel(platform: RemoteImPlatform, credentials: Value) -> RemoteImChannelConfig {
        RemoteImChannelConfig {
            short_id: None,
            id: "ch".to_string(),
            name: "test".to_string(),
            platform,
            enabled: true,
            credentials,
            receive_files: true,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        }
    }

    fn mock_contact(platform: RemoteImPlatform) -> RemoteImContact {
        RemoteImContact {
            id: "contact-test".to_string(),
            channel_id: "ch".to_string(),
            platform,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "remote-test".to_string(),
            remote_contact_name: "测试联系人".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: false,
            allow_send_files: false,
            allow_receive: false,
            activation_mode: "never".to_string(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: "dedicated_contact_conversation".to_string(),
            bound_agent_id: None,
            bound_conversation_id: None,
            processing_mode: "continuous".to_string(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        }
    }

    #[test]
    fn payload_text_should_merge_all_text_blocks() {
        let payload = serde_json::json!({
            "content": [
                {"type":"text","text":"a"},
                {"type":"image","data":"x"},
                {"type":"text","text":"b"}
            ]
        });
        assert_eq!(remote_im_payload_text(&payload), "a\nb".to_string());
    }

    #[test]
    fn payload_with_channel_markdown_filtered_should_only_clean_text_content() {
        let mut channel = mock_channel(RemoteImPlatform::OnebotV11, serde_json::json!({}));
        channel.filter_markdown = true;
        let payload = serde_json::json!({
            "channel_id": "ch",
            "content": [
                {"type":"text","text":"**加粗**\n- 列表项"},
                {"type":"image","name":"a.png","bytesBase64":"xxx"}
            ]
        });

        let filtered = remote_im_payload_with_channel_markdown_filtered(&channel, &payload);

        assert_eq!(filtered["content"][0]["text"], "加粗\n列表项");
        assert_eq!(filtered["content"][1]["type"], "image");
    }

    #[test]
    fn onebot_segments_should_keep_text_image_file() {
        let payload = serde_json::json!({
            "content": [
                {"type":"text","text":"hello"},
                {"type":"image","bytesBase64":"YWJj"},
                {"type":"file","bytesBase64":"ZmlsZQ=="}
            ]
        });
        let segments = remote_im_onebot_message_segments(&payload);
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].get("type").and_then(Value::as_str), Some("text"));
        assert_eq!(segments[1].get("type").and_then(Value::as_str), Some("image"));
        assert_eq!(segments[2].get("type").and_then(Value::as_str), Some("file"));
        assert_eq!(
            segments[2]
                .get("data")
                .and_then(|data| data.get("file"))
                .and_then(Value::as_str),
            Some("base64://ZmlsZQ==")
        );
    }

    #[test]
    fn onebot_segments_should_mark_sticker_image_with_sub_type() {
        let payload = serde_json::json!({
            "content": [
                {"type":"image","sticker":true,"bytesBase64":"YWJj"},
                {"type":"image","bytesBase64":"ZGVm"}
            ]
        });
        let segments = remote_im_onebot_message_segments(&payload);

        let sticker = segments[0].get("data").expect("sticker data");
        assert_eq!(
            sticker.get("sub_type").and_then(Value::as_u64),
            Some(1),
            "表情图必须走表情样式（sub_type=1）"
        );
        assert_eq!(
            sticker.get("summary").and_then(Value::as_str),
            Some("[动画表情]")
        );

        // 只有表情这么渲染：普通图片带上 sub_type 会被客户端显示成表情。
        let plain = segments[1].get("data").expect("plain data");
        assert!(plain.get("sub_type").is_none(), "普通图片不得带 sub_type");
        assert!(plain.get("summary").is_none(), "普通图片不得带 summary");
    }

    #[test]
    fn sdk_router_should_return_expected_platform() {
        assert_eq!(
            remote_im_sdk_for_platform(&RemoteImPlatform::Feishu).platform(),
            RemoteImPlatform::Feishu
        );
        assert_eq!(
            remote_im_sdk_for_platform(&RemoteImPlatform::Dingtalk).platform(),
            RemoteImPlatform::Dingtalk
        );
        assert_eq!(
            remote_im_sdk_for_platform(&RemoteImPlatform::OnebotV11).platform(),
            RemoteImPlatform::OnebotV11
        );
    }

    #[tokio::test]
    async fn every_sdk_should_classify_empty_payload_as_definitely_not_sent() {
        let payload = serde_json::json!({"content": []});
        for platform in [
            RemoteImPlatform::Feishu,
            RemoteImPlatform::Dingtalk,
            RemoteImPlatform::OnebotV11,
            RemoteImPlatform::WeixinOc,
        ] {
            let channel = mock_channel(platform.clone(), serde_json::json!({}));
            let contact = mock_contact(platform.clone());
            let err = remote_im_sdk_for_platform(&platform)
                .send_outbound(&channel, &contact, &payload)
                .await
                .expect_err("empty payload must fail before transport");
            assert_eq!(
                err.kind,
                RemoteImSdkSendErrorKind::DefinitelyNotSent,
                "platform={platform:?}, error={}",
                err.message
            );
        }
    }

    #[test]
    fn http_rejection_should_only_retry_when_no_delivery_is_confirmed() {
        assert_eq!(
            remote_im_http_rejection_error(reqwest::StatusCode::BAD_REQUEST, "bad request").kind,
            RemoteImSdkSendErrorKind::DefinitelyNotSent
        );
        assert_eq!(
            remote_im_http_rejection_error(reqwest::StatusCode::REQUEST_TIMEOUT, "timeout").kind,
            RemoteImSdkSendErrorKind::Uncertain
        );
        assert_eq!(
            remote_im_http_rejection_error(reqwest::StatusCode::BAD_GATEWAY, "gateway").kind,
            RemoteImSdkSendErrorKind::Uncertain
        );
    }

    #[tokio::test]
    async fn weixin_unparseable_success_response_should_be_uncertain() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve port");
        let address = listener.local_addr().expect("local address");
        listener
            .set_nonblocking(true)
            .expect("set listener nonblocking");
        let server = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        use std::io::Write;
                        stream
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 8\r\nConnection: close\r\n\r\nnot-json",
                            )
                            .expect("write malformed response");
                        return true;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => return false,
                }
            }
            false
        });
        let channel = mock_channel(
            RemoteImPlatform::WeixinOc,
            serde_json::json!({
                "baseUrl": format!("http://127.0.0.1:{}", address.port()),
                "token": "token-test",
                "apiTimeoutMs": 1000
            }),
        );
        let contact = mock_contact(RemoteImPlatform::WeixinOc);
        let payload = serde_json::json!({
            "content": [{"type": "text", "text": "hello"}]
        });

        let err = WeixinOcSdk
            .send_outbound(&channel, &contact, &payload)
            .await
            .expect_err("malformed success response should be classified");

        assert!(server.join().expect("join mock server"));
        assert_eq!(err.kind, RemoteImSdkSendErrorKind::Uncertain);
    }

    #[test]
    fn weixin_getupdates_failures_should_pause_only_when_token_is_stale() {
        // 官方 protocol.md：getUpdates 的 ret 或 errcode 任一为 -14 才暂停账号，
        // 其余一律走退避重试，不能把 -2 之类的业务错误也当成登录态失效。
        for (ret, errcode, expect_stale) in [
            (-14, 0, true),
            (0, -14, true),
            (-2, 0, false),
            (0, -1, false),
            (0, 0, false),
        ] {
            let err = weixin_oc_poll_failure_error(ret, errcode, "x");
            assert_eq!(
                matches!(err, WeixinOcPollError::StaleToken(_)),
                expect_stale,
                "ret={ret} errcode={errcode} message={}",
                err.message()
            );
        }
    }

    #[tokio::test]
    async fn paused_channel_should_stop_sending_without_touching_the_network() {
        let channel_id = "ch-paused-short-circuit";
        weixin_oc_manager()
            .pause_channel(channel_id, "测试登录态失效")
            .await;
        assert!(
            weixin_oc_manager()
                .channel_pause_remaining_secs(channel_id)
                .await
                .is_some_and(|seconds| seconds > 0),
            "暂停后必须读到剩余时长"
        );

        // 端口上没有任何服务端：若不短路就会拿到连接失败（Uncertain），
        // 拿到 DefinitelyNotSent 才说明请求根本没发出去。
        let mut channel = mock_channel(RemoteImPlatform::WeixinOc, serde_json::json!({}));
        channel.id = channel_id.to_string();
        let contact = mock_contact(RemoteImPlatform::WeixinOc);
        let payload = serde_json::json!({"content": [{"type": "text", "text": "hello"}]});
        let err = WeixinOcSdk
            .send_outbound(&channel, &contact, &payload)
            .await
            .expect_err("暂停中的渠道必须拒绝发送");
        assert_eq!(err.kind, RemoteImSdkSendErrorKind::DefinitelyNotSent);
        assert!(
            err.message.contains("暂停发送"),
            "错误文案要说明已暂停，实际={}",
            err.message
        );
    }

    #[test]
    fn feishu_validate_should_require_app_credentials() {
        let sdk = FeishuSdk;
        let ok = mock_channel(
            RemoteImPlatform::Feishu,
            serde_json::json!({"appId":"x","appSecret":"y"}),
        );
        assert!(sdk.validate_channel(&ok).is_ok());
        let bad = mock_channel(RemoteImPlatform::Feishu, serde_json::json!({"appId":"x"}));
        assert!(sdk.validate_channel(&bad).is_err());
    }

    #[test]
    fn dingtalk_validate_should_require_client_credentials() {
        let sdk = DingtalkSdk;
        let ok = mock_channel(
            RemoteImPlatform::Dingtalk,
            serde_json::json!({"clientId":"x","clientSecret":"y"}),
        );
        assert!(sdk.validate_channel(&ok).is_ok());
        let bad = mock_channel(RemoteImPlatform::Dingtalk, serde_json::json!({"clientId":"x"}));
        assert!(sdk.validate_channel(&bad).is_err());
    }

    #[test]
    fn dingtalk_robot_code_should_fallback_to_client_id() {
        let sdk = DingtalkSdk;
        let channel = mock_channel(
            RemoteImPlatform::Dingtalk,
            serde_json::json!({"clientId":"client-x","clientSecret":"secret-y"}),
        );
        assert_eq!(sdk.get_robot_code(&channel).as_deref(), Some("client-x"));

        let explicit = mock_channel(
            RemoteImPlatform::Dingtalk,
            serde_json::json!({"clientId":"client-x","clientSecret":"secret-y","robotCode":"robot-z"}),
        );
        assert_eq!(sdk.get_robot_code(&explicit).as_deref(), Some("robot-z"));
    }

    #[test]
    fn napcat_validate_should_require_ws_port() {
        let sdk = OnebotV11Sdk;
        let ok = mock_channel(
            RemoteImPlatform::OnebotV11,
            serde_json::json!({"wsPort":6199}),
        );
        assert!(sdk.validate_channel(&ok).is_ok());
        let bad = mock_channel(RemoteImPlatform::OnebotV11, serde_json::json!({}));
        assert!(sdk.validate_channel(&bad).is_err());
    }

    #[test]
    fn is_group_contact_should_match_remote_contact_type() {
        let group = mock_contact(RemoteImPlatform::Feishu);
        let private = RemoteImContact {
            remote_contact_type: "private".to_string(),
            ..group.clone()
        };
        assert!(remote_im_is_group_contact(&group));
        assert!(!remote_im_is_group_contact(&private));
    }

    #[test]
    fn json_or_text_should_fallback_to_raw_text() {
        let value = remote_im_json_or_text("not-json");
        assert_eq!(
            value.get("raw").and_then(Value::as_str),
            Some("not-json")
        );
    }

    #[test]
    fn dingtalk_private_target_guard_should_detect_conversation_id_prefix() {
        assert!(remote_im_is_dingtalk_private_target_likely_conversation_id(
            "cid6KeBBLoveMJOGX"
        ));
        assert!(!remote_im_is_dingtalk_private_target_likely_conversation_id(
            "manager1234"
        ));
    }
}
