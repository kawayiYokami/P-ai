// ==================== QQ 官方机器人：入站事件 ====================

/// 入站事件场景：单聊 / 群聊 / 频道子频道。
/// 三者的联系人标识来源不同（user_openid / group_openid / channel_id），用枚举避免 bool 猜错。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QqOfficialInboundScene {
    C2c,
    Group,
    Channel,
}

/// 入站事件解析出的身份与内容信息（不含附件）。
#[derive(Debug, Clone)]
struct QqOfficialInboundIdentity {
    message_id: String,
    message_type: i64,
    content: String,
    remote_contact_type: String,
    remote_contact_id: String,
    remote_contact_name: Option<String>,
    sender_id: String,
    sender_name: String,
    /// 频道事件携带的 guild_id（群聊与单聊为 None）。
    guild_id: Option<String>,
}

/// 只有 `GROUP_AT_MESSAGE_CREATE` 才算群 @；普通群消息与未知/历史事件一律不算 @。
fn qq_official_event_is_group_at(event_name: &str) -> bool {
    event_name == QQ_OFFICIAL_EVENT_GROUP_AT_MESSAGE_CREATE
}

fn qq_forum_id(value: &Value) -> Option<String> {
    value.as_str().and_then(|s| qq_query_id(s).ok()).map(str::to_owned)
        .or_else(|| value.as_u64().map(|n| n.to_string()))
}

// 仅识别腾讯结构化的指定用户提及。正文中的昵称、全体和角色组都不授权应答。
fn qq_forum_message(event: &str, data: &Value, bot: &str) -> Option<Value> {
    let kind = match event {
        "FORUM_THREAD_CREATE" => "thread",
        "FORUM_POST_CREATE" => "post",
        "FORUM_REPLY_CREATE" => "reply",
        _ => return None,
    };
    let author = qq_forum_id(&data["author_id"])?;
    if bot.is_empty() || author == bot || author == "0" { return None; }
    let info = data.get(format!("{kind}_info"))?;
    let thread = qq_forum_id(&info["thread_id"])?;
    let event_id = qq_forum_id(info.get(format!("{kind}_id"))?)?;
    let mut mentioned = false;
    let mut text = String::new();
    for field in [&info["title"], &info["content"]] {
        if let Some(plain) = field.as_str() { text.push_str(plain); }
        for elem in field.as_array().into_iter().flatten() {
            match elem["type"].as_u64() {
                Some(1) => text.push_str(elem["text_info"]["text"].as_str().unwrap_or_default()),
                Some(2) => {
                    let at = &elem["at_info"];
                    mentioned |= at["type"].as_u64() == Some(1)
                        && qq_forum_id(&at["user_info"]["id"]).as_deref() == Some(bot);
                }
                Some(3) => text.push_str(elem["url_info"]["url"].as_str().unwrap_or_default()),
                Some(10 | 11) => text.push_str("[附件]"),
                _ => {}
            }
        }
        if !text.is_empty() { text.push('\n'); }
    }
    if !mentioned && kind != "thread" { return None; }
    let owner = if kind == "thread" { author.as_str() } else { "0" };
    let flag = if mentioned { "m" } else { "a" };
    let content = if text.trim().is_empty() { "[论坛消息，无文字]" } else { text.trim() };
    Some(serde_json::json!({
        "id":format!("forum:{thread}:{owner}:{kind}:{event_id}:{flag}"),
        "author":{"id":author}, "content":content,
        "channel_id":qq_forum_id(&data["channel_id"])?, "guild_id":qq_forum_id(&data["guild_id"])?
    }))
}

/// 网关 Dispatch 事件分发入口。
async fn qq_official_dispatch_event(
    channel: &RemoteImChannelConfig,
    state: &AppState,
    event_name: &str,
    data: &Value,
) {
    let result = match event_name {
        QQ_OFFICIAL_EVENT_C2C_MESSAGE_CREATE => {
            qq_official_parse_and_enqueue_message(
                channel,
                state,
                data,
                QqOfficialInboundScene::C2c,
                false,
            )
            .await
        }
        QQ_OFFICIAL_EVENT_GROUP_AT_MESSAGE_CREATE | QQ_OFFICIAL_EVENT_GROUP_MESSAGE_CREATE => {
            qq_official_parse_and_enqueue_message(
                channel,
                state,
                data,
                QqOfficialInboundScene::Group,
                qq_official_event_is_group_at(event_name),
            )
            .await
        }
        "FORUM_THREAD_CREATE" | "FORUM_POST_CREATE" | "FORUM_REPLY_CREATE" => {
            let bot = qq_official_manager().states.read().await.get(&channel.id)
                .and_then(|entry| entry.bot_id.clone());
            let Some(message) = bot.and_then(|id| qq_forum_message(event_name, data, &id)) else { return; };
            qq_official_parse_and_enqueue_message(channel, state, &message, QqOfficialInboundScene::Channel, false).await
        }
        QQ_OFFICIAL_EVENT_AT_MESSAGE_CREATE => {
            qq_official_parse_and_enqueue_message(
                channel,
                state,
                data,
                QqOfficialInboundScene::Channel,
                false,
            )
            .await
        }
        _ => return,
    };
    match result {
        Ok(result) => {
            qq_official_manager()
                .add_log(
                    &channel.id,
                    "info",
                    &format!(
                        "[QQ官方机器人] 消息已入队: event={}, contact={}",
                        event_name, result.contact_id
                    ),
                )
                .await;
        }
        Err(err) => {
            qq_official_manager()
                .add_log(
                    &channel.id,
                    "warn",
                    &format!(
                        "[QQ官方机器人] 消息未入队: event={}, reason={}",
                        event_name, err
                    ),
                )
                .await;
        }
    }
}

/// 去掉频道入站文本里的 @ 标记（`<@!id>` / `<@id>`），原文仍完整保留在 provider_meta.qqOfficialRaw。
fn qq_official_strip_channel_mentions(content: &str) -> String {
    let mut result = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("<@") {
        result.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let Some(end) = tail.find('>') else {
            result.push_str(&rest[start..]);
            rest = "";
            break;
        };
        rest = &tail[end + 1..];
    }
    result.push_str(rest);
    result.trim().to_string()
}

/// 解析事件的身份、文本与消息类型（纯函数，便于单测）。
fn qq_official_parse_inbound_identity(
    data: &Value,
    scene: QqOfficialInboundScene,
) -> Result<QqOfficialInboundIdentity, String> {
    if !data.is_object() {
        return Err("事件数据不是对象".to_string());
    }
    let message_id = data
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let author = data.get("author").cloned().unwrap_or(Value::Null);
    let username = author
        .get("username")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let (remote_contact_type, remote_contact_id, remote_contact_name, sender_id, guild_id) =
        match scene {
            QqOfficialInboundScene::Group => {
                let group_openid = data
                    .get("group_openid")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if group_openid.is_empty() {
                    return Err("群聊事件缺少 group_openid".to_string());
                }
                let member_openid = author
                    .get("member_openid")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                // 群名称需要「获取群基本信息」接口，该接口对机器人有白名单限制，一期不做查询。
                (
                    "group".to_string(),
                    group_openid,
                    None,
                    member_openid,
                    None,
                )
            }
            QqOfficialInboundScene::C2c => {
                let user_openid = author
                    .get("user_openid")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if user_openid.is_empty() {
                    return Err("单聊事件缺少 user_openid".to_string());
                }
                let contact_name = if username.is_empty() {
                    None
                } else {
                    Some(username.clone())
                };
                (
                    "private".to_string(),
                    user_openid.clone(),
                    contact_name,
                    user_openid,
                    None,
                )
            }
            QqOfficialInboundScene::Channel => {
                if author
                    .get("bot")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    return Err("忽略机器人发出的频道消息".to_string());
                }
                let channel_id = data
                    .get("channel_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if channel_id.is_empty() {
                    return Err("频道事件缺少 channel_id".to_string());
                }
                let author_id = author
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                let guild_id = data
                    .get("guild_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string);
                let guild = guild_id.as_deref().ok_or("频道事件缺少 guild_id")?;
                qq_query_id(guild)?;
                qq_query_id(&channel_id)?;
                ("guild".to_string(), guild.to_string(), None, author_id, guild_id)
            }
        };
    if sender_id.is_empty() {
        return Err("事件缺少发送者标识".to_string());
    }

    let raw_content = data
        .get("content")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    // 频道 AT 消息正文里带 `<@!bot_id>` 形式的提及标记，去掉后再交给模型；原文保留在 provider_meta。
    let content = match scene {
        QqOfficialInboundScene::Channel => qq_official_strip_channel_mentions(&raw_content),
        _ => raw_content,
    };
    let message_type = data
        .get("message_type")
        .and_then(qq_official_json_i64)
        .unwrap_or(QQ_OFFICIAL_MESSAGE_TYPE_PLAIN);
    let sender_name = if username.is_empty() {
        sender_id.clone()
    } else {
        username
    };

    Ok(QqOfficialInboundIdentity {
        message_id,
        message_type,
        content,
        remote_contact_type,
        remote_contact_id,
        remote_contact_name,
        sender_id,
        sender_name,
        guild_id,
    })
}

/// 依据身份信息与入站部件构造入队输入（纯函数，便于单测）。
fn qq_official_build_enqueue_input(
    channel: &RemoteImChannelConfig,
    identity: &QqOfficialInboundIdentity,
    data: &Value,
    parts: Vec<ChatIngressPart>,
    scene: QqOfficialInboundScene,
    group_at: bool,
) -> RemoteImEnqueueInput {
    let text = parts
        .iter()
        .filter_map(|part| match part {
            ChatIngressPart::Text { text } => Some(text.trim()),
            ChatIngressPart::Attachment { .. } => None,
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");

    let provider_meta = serde_json::json!({
        "qqOfficialRaw": data,
        "messageId": identity.message_id,
        "messageType": identity.message_type,
        "messageScene": data.get("message_scene").cloned().unwrap_or(Value::Null),
        "groupId": if scene == QqOfficialInboundScene::Group { Value::String(identity.remote_contact_id.clone()) } else { Value::Null },
        "userOpenId": if scene == QqOfficialInboundScene::C2c { Value::String(identity.remote_contact_id.clone()) } else { Value::Null },
        "memberOpenId": if scene == QqOfficialInboundScene::Group { Value::String(identity.sender_id.clone()) } else { Value::Null },
        "channelId": if scene == QqOfficialInboundScene::Channel { data["channel_id"].clone() } else { Value::Null },
        "guildId": identity.guild_id.clone().map(Value::String).unwrap_or(Value::Null),
        // 依据原始事件名区分群 @ 与普通群消息；旧事件/非群事件为 false，不能从正文或场景猜成 @。
        "qqGroupAt": scene == QqOfficialInboundScene::Group && group_at,
    });

    RemoteImEnqueueInput {
        channel_id: channel.id.clone(),
        platform: RemoteImPlatform::QqOfficial,
        im_name: channel.name.clone(),
        remote_contact_type: identity.remote_contact_type.clone(),
        remote_contact_id: identity.remote_contact_id.clone(),
        remote_contact_name: identity.remote_contact_name.clone(),
        sender_id: identity.sender_id.clone(),
        sender_name: identity.sender_name.clone(),
        sender_avatar_url: None,
        platform_message_id: if identity.message_id.is_empty() {
            None
        } else {
            Some(identity.message_id.clone())
        },
        dingtalk_session_webhook: None,
        dingtalk_session_webhook_expired_time: None,
        session: SessionSelector {
            api_config_id: None,
            agent_id: String::new(),
            conversation_id: None,
        },
        payload: ChatInputPayload {
            text: if text.is_empty() { None } else { Some(text) },
            display_text: None,
            parts: Some(parts),
            images: None,
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: Some(provider_meta),
        },
    }
}

/// 解析消息事件并入队；返回入队结果（含联系人记录 ID）。
async fn qq_official_parse_and_enqueue_message(
    channel: &RemoteImChannelConfig,
    state: &AppState,
    data: &Value,
    scene: QqOfficialInboundScene,
    group_at: bool,
) -> Result<RemoteImEnqueueResult, String> {
    let identity = qq_official_parse_inbound_identity(data, scene)?;

    // 按网关收件时刻计时；附件处理、排队都占用窗口，不能等调度消费后才登记。
    let target = if scene == QqOfficialInboundScene::Channel {
        data.get("channel_id")
            .and_then(Value::as_str)
            .ok_or("频道消息缺少来源板块")?
    } else {
        &identity.remote_contact_id
    };
    qq_official_manager()
        .record_passive_context(&channel.id, target, &identity.message_id)
        .await;

    let mut parts = Vec::<ChatIngressPart>::new();
    if !identity.content.is_empty() {
        parts.push(ChatIngressPart::Text {
            text: identity.content.clone(),
        });
    } else if identity.message_type == QQ_OFFICIAL_MESSAGE_TYPE_QUOTE {
        parts.push(ChatIngressPart::Text {
            text: "[引用消息]".to_string(),
        });
    }

    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    let attachments = data
        .get("attachments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for attachment in &attachments {
        match qq_official_download_attachment(&credentials, attachment).await {
            Ok(part) => parts.push(part),
            Err(err) => {
                runtime_log_warn(format!(
                    "[远程IM] 附件下载失败，已跳过并继续 原因={err}"
                ));
                parts.push(ChatIngressPart::Text {
                    text: format!("[附件不可用：{err}，已跳过并继续]"),
                });
            }
        }
    }
    if parts.is_empty() {
        return Err("事件无可入队内容".to_string());
    }

    let input = qq_official_build_enqueue_input(channel, &identity, data, parts, scene, group_at);
    remote_im_enqueue_message_internal(input, state).await
}
