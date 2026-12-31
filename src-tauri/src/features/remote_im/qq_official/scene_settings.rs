/// QQ 只认实际绑定的机器人和场景。发送阶段的 channel 是临时副本，不是联系人。
fn qq_scene_override<'a>(
    channel: &'a RemoteImChannelConfig,
    contact: &RemoteImContact,
) -> Option<&'a QqContactOverride> {
    let scenes = &channel.qq_scenes;
    let contacts = match contact.remote_contact_type.as_str() {
        "private" => &scenes.private.contacts,
        "group" => &scenes.group.contacts,
        "guild" => &scenes.guild.contacts,
        _ => return None,
    };
    contacts.get(&contact.id)
}

fn qq_contact_enabled(channel: &RemoteImChannelConfig, contact: &RemoteImContact) -> bool {
    if channel.platform != RemoteImPlatform::QqOfficial
        || contact.platform != channel.platform
        || contact.channel_id != channel.id
        || !channel.enabled
    {
        return false;
    }
    let scenes = &channel.qq_scenes;
    let enabled = match contact.remote_contact_type.as_str() {
        "private" => scenes.private.enabled,
        "group" => scenes.group.enabled,
        "guild" => scenes.guild.enabled,
        _ => false,
    };
    enabled
        && qq_scene_override(channel, contact)
            .and_then(|item| item.enabled)
            .unwrap_or(contact.allow_receive && contact.allow_send)
}

fn qq_contact_tool_access(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
) -> QqToolAccess {
    if !qq_contact_enabled(channel, contact) {
        return QqToolAccess::Off;
    }
    let ceiling = match contact.remote_contact_type.as_str() {
        "group" => channel.qq_scenes.group.tool_access,
        "guild" => channel.qq_scenes.guild.tool_access,
        _ => QqToolAccess::Off,
    };
    // 提高场景上限不能让所有已接管对象一起取得管理权。
    ceiling.min(
        qq_scene_override(channel, contact)
            .and_then(|item| item.tool_access)
            .unwrap_or(QqToolAccess::Read),
    )
}

fn qq_board_allowed(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    board_id: &str,
) -> bool {
    contact.remote_contact_type == "guild"
        && !board_id.trim().is_empty()
        && qq_contact_enabled(channel, contact)
        && qq_scene_override(channel, contact)
            .is_some_and(|item| item.board_ids.iter().any(|id| id == board_id))
}

/// 论坛网关事件没有可用于文字频道回复的消息号。保留主题、作者和事件身份，
/// 让直接对话与委托沿用同一条来源校验和认领路径。
struct QqForumTarget<'a> {
    thread_id: &'a str,
    thread_author: &'a str,
    mentioned: bool,
    root: bool,
}

fn qq_forum_target(id: &str) -> Option<QqForumTarget<'_>> {
    let mut parts = id.strip_prefix("forum:")?.split(':');
    let thread_id = qq_query_id(parts.next()?).ok()?;
    let thread_author = qq_query_id(parts.next()?).ok()?;
    let kind = parts.next()?;
    let event_id = qq_query_id(parts.next()?).ok()?;
    let mentioned = match parts.next()? {
        "m" => true,
        "a" if kind == "thread" => false,
        _ => return None,
    };
    if parts.next().is_some() { return None; }
    let root = match kind {
        "thread" if thread_id == event_id => true,
        "post" | "reply" => false,
        _ => return None,
    };
    Some(QqForumTarget { thread_id, thread_author, mentioned, root })
}

fn qq_board_event_allowed(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    board: &str,
    message_id: Option<&str>,
) -> bool {
    if !qq_board_allowed(channel, contact, board) { return false; }
    let Some(id) = message_id else { return false; };
    if !id.starts_with("forum:") { return true; }
    qq_forum_target(id).is_some_and(|target| {
        target.mentioned || qq_scene_override(channel, contact).is_some_and(|item| {
            item.every_thread_board_ids.iter().any(|id| id == board)
        })
    })
}

fn qq_contact_files_allowed(channel: &RemoteImChannelConfig, contact: &RemoteImContact) -> bool {
    let ceiling = match contact.remote_contact_type.as_str() {
        "private" => channel.qq_scenes.private.allow_send_files,
        "group" => channel.qq_scenes.group.allow_send_files,
        _ => false,
    };
    ceiling
        && qq_contact_enabled(channel, contact)
        && qq_scene_override(channel, contact)
            .and_then(|item| item.allow_send_files)
            .unwrap_or(contact.allow_send_files)
}

fn qq_private_merge_enabled(state: &AppState, source: &RemoteImMessageSource) -> bool {
    state_read_config_cached(state).ok().is_some_and(|config| {
        remote_im_channel_by_id(&config, &source.channel_id)
            .is_some_and(|channel| channel.qq_scenes.private.merge_messages)
    })
}

fn qq_contact_agent<'a>(channel: &'a RemoteImChannelConfig, contact: &RemoteImContact) -> &'a str {
    let scenes = &channel.qq_scenes;
    let default = match contact.remote_contact_type.as_str() {
        "private" => &scenes.private.agent_id,
        "group" => &scenes.group.agent_id,
        "guild" => &scenes.guild.agent_id,
        _ => return "",
    };
    qq_scene_override(channel, contact)
        .and_then(|item| item.agent_id.as_deref())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or(default)
}

fn remote_im_resolve_bound_agent(
    state: &AppState,
    contact: &RemoteImContact,
) -> Result<String, String> {
    if contact.platform != RemoteImPlatform::QqOfficial {
        return resolve_contact_agent_id(state, contact.bound_agent_id.as_deref());
    }
    let config = state_read_config_cached(state)?;
    let channel =
        remote_im_channel_by_id(&config, &contact.channel_id).ok_or("QQ 官方机器人不存在")?;
    resolve_contact_agent_id(state, Some(qq_contact_agent(channel, contact)))
}

fn qq_scene_guidance<'a>(channel: &'a RemoteImChannelConfig, contact: &RemoteImContact) -> &'a str {
    let scenes = &channel.qq_scenes;
    let default = match contact.remote_contact_type.as_str() {
        "private" => &scenes.private.response_guidance,
        "group" => &scenes.group.response_guidance,
        "guild" => &scenes.guild.response_guidance,
        _ => return "",
    };
    qq_scene_override(channel, contact)
        .and_then(|item| item.response_guidance.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(default)
        .trim()
}

/// 在入场前生成本次处理用的副本；事件的 @ 标志不能回写为下一条消息的配置。
fn qq_apply_group_rules(
    channel: &RemoteImChannelConfig,
    contact: &mut RemoteImContact,
    meta: Option<&Value>,
) {
    let defaults = &channel.qq_scenes.group;
    let item = qq_scene_override(channel, contact);
    let mode = item
        .and_then(|v| v.activation_mode)
        .unwrap_or(defaults.activation_mode);
    let mentioned = meta
        .and_then(|m| m.get("qqGroupAt"))
        .and_then(Value::as_bool)
        == Some(true);
    contact.activation_mode = match mode {
        QqActivationMode::Mention if mentioned => "always",
        QqActivationMode::Always => "always",
        QqActivationMode::Keyword => "keyword",
        QqActivationMode::Mention | QqActivationMode::Never => "never",
    }
    .to_owned();
    contact.activation_keywords = normalize_contact_activation_keywords(
        item.and_then(|v| v.activation_keywords.as_deref())
            .unwrap_or(&defaults.activation_keywords),
    );
}

fn qq_input_board(input: &RemoteImEnqueueInput) -> Option<&str> {
    let meta = input.payload.provider_meta.as_ref()?;
    if meta.get("guildId")?.as_str()? != input.remote_contact_id {
        return None;
    }
    meta.get("channelId")?
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

fn qq_accept_inbound(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    input: &RemoteImEnqueueInput,
) -> bool {
    if !qq_contact_enabled(channel, contact)
        || input.platform != contact.platform
        || input.channel_id != contact.channel_id
        || input.remote_contact_id != contact.remote_contact_id
        || input.remote_contact_type != contact.remote_contact_type
        || !input
            .platform_message_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
    {
        return false;
    }
    match input.remote_contact_type.as_str() {
        "private" | "group" => true,
        "guild" => qq_input_board(input).is_some_and(|id| {
            qq_board_event_allowed(channel, contact, id, input.platform_message_id.as_deref())
        }),
        _ => false,
    }
}

/// 配置保存后立即更新已有会话的负责人，避免本机打开频道时仍用旧人格。
fn qq_refresh_scene_bindings(state: &AppState, base: &AppConfig, next: &AppConfig) {
    for channel in next
        .remote_im_channels
        .iter()
        .filter(|ch| ch.platform == RemoteImPlatform::QqOfficial)
    {
        let Some(old) = remote_im_channel_by_id(base, &channel.id) else {
            continue;
        };
        if old.qq_scenes == channel.qq_scenes {
            continue;
        }
        let contacts = match state_service_list_remote_im_contacts(state, Some(&channel.id)) {
            Ok(items) => items,
            Err(err) => {
                runtime_log_warn(format!(
                    "[QQ官方机器人] 失败 任务=刷新会话负责人 原因={err}"
                ));
                continue;
            }
        };
        for contact in contacts {
            if contact.bound_conversation_id.is_none()
                || qq_contact_agent(old, &contact) == qq_contact_agent(channel, &contact)
            {
                continue;
            }
            let id = contact.id.clone();
            if let Err(err) = remote_im_resolve_contact_session_target_atomic(state, &id, contact) {
                runtime_log_warn(format!(
                    "[QQ官方机器人] 失败 任务=更新会话负责人 联系人={id} 原因={err}"
                ));
            }
        }
        if old.qq_scenes.group != channel.qq_scenes.group {
            remote_im_reconfigure_channel_behavior_inner(state, &channel.id);
        }
    }
}

/// 只校验本次变动的覆盖，已删除联系人的遗留配置不能阻止其他设置保存。
fn qq_validate_scene_changes(
    state: &AppState,
    base: &AppConfig,
    next: &AppConfig,
) -> Result<bool, String> {
    let mut changed = false;
    for channel in next
        .remote_im_channels
        .iter()
        .filter(|ch| ch.platform == RemoteImPlatform::QqOfficial)
    {
        let old = remote_im_channel_by_id(base, &channel.id)
            .filter(|ch| ch.platform == RemoteImPlatform::QqOfficial)
            .map(|ch| &ch.qq_scenes);
        let new = &channel.qq_scenes;
        if old == Some(new) {
            continue;
        }
        changed = true;
        for (kind, entries, prev) in [
            (
                "private",
                &new.private.contacts,
                old.map(|s| &s.private.contacts),
            ),
            ("group", &new.group.contacts, old.map(|s| &s.group.contacts)),
            ("guild", &new.guild.contacts, old.map(|s| &s.guild.contacts)),
        ] {
            for (id, item) in entries {
                if prev.and_then(|m| m.get(id)) == Some(item) {
                    continue;
                }
                let contact = remote_im_get_contact_by_id(state, id)?;
                if contact.platform != channel.platform
                    || contact.channel_id != channel.id
                    || contact.remote_contact_type != kind
                {
                    return Err("QQ 设置只能应用于当前机器人的同类会话".into());
                }
                if kind != "guild" && !item.board_ids.is_empty()
                    || kind == "guild" && item.allow_send_files.is_some()
                    || kind == "private" && (item.tool_access.is_some() || item.reply_mode.is_some())
                    || kind != "group"
                        && (item.activation_mode.is_some()
                            || item.activation_keywords.is_some()
                            || item.response_strategy.is_some())
                {
                    return Err("该设置不适用于当前 QQ 会话类型".into());
                }
                if item.every_thread_board_ids.iter().any(|id| !item.board_ids.contains(id)) {
                    return Err("每帖回复只能用于已接管的子频道".into());
                }
                for board in &item.board_ids {
                    qq_query_id(board)?;
                }
            }
        }
    }
    Ok(changed)
}
