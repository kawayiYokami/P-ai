const QQ_REMOTE_ONLY: &str = "QQ 私聊和群聊只能由 QQ 消息唤醒，此处仅供查看。";
const QQ_NO_PROACTIVE_SEND: &str = "QQ 只能回复本轮收到的消息，不能主动推送。";
const QQ_MISSING_EVENT: &str = "本轮缺少与当前会话匹配的 QQ 消息，无法启动对话。";

/// 只查会话的真实绑定。前端的来源字段、历史消息和上一轮运行时槽都不是授权。
fn qq_chat_binding(
    state: &AppState,
    conversation_id: &str,
) -> Result<Option<RemoteImContact>, String> {
    let id = conversation_id.trim();
    if id.is_empty() {
        return Ok(None);
    }
    // 普通会话不查联系人库；委托运行时会话不在元数据库里。
    let meta = conversation_service_v2()
        .get_conversation_meta(state, id)
        .ok();
    if meta.as_ref().is_some_and(|item| !item.is_remote_im_contact) {
        return Ok(None);
    }
    if let Some(contact) = remote_im_contact_bound_to_conversation(state, id)? {
        return Ok((contact.platform == RemoteImPlatform::QqOfficial).then_some(contact));
    }
    // 解绑后会话仍可能可见。根键只能用于拒绝已失效的目标，绝不据此授予本机或远程权限。
    if let Some(meta) = meta {
        let channel_id = meta
            .root_conversation_id
            .as_deref()
            .and_then(|root| root.strip_prefix("remote_im_contact:"))
            .and_then(|key| key.split_once(':'))
            .map(|(channel, _)| channel);
        let config = state_read_config_cached(state)?;
        let channel = channel_id.and_then(|id| remote_im_channel_by_id(&config, id));
        if channel.is_none_or(|item| item.platform == RemoteImPlatform::QqOfficial) {
            return Err("远程联系人已解绑，无法启动对话。".into());
        }
    }
    Ok(None)
}

fn qq_check_local_write(state: &AppState, conversation_id: &str) -> Result<(), String> {
    if let Some(contact) = qq_chat_binding(state, conversation_id)? {
        qq_check_guild_input(state, &contact)?;
    }
    Ok(())
}

fn qq_check_guild_input(state: &AppState, contact: &RemoteImContact) -> Result<(), String> {
    if contact.remote_contact_type != "guild" {
        return Err(QQ_REMOTE_ONLY.into());
    }
    let config = state_read_config_cached(state)?;
    if !remote_im_channel_by_id(&config, &contact.channel_id)
        .is_some_and(|channel| qq_contact_enabled(channel, contact))
    {
        return Err("QQ 频道已停用，无法启动对话。".into());
    }
    Ok(())
}

fn qq_is_user_input(event: &ChatPendingEvent) -> bool {
    matches!(event.source, ChatEventSource::User)
        && event.sender_info.is_none()
        && !event.messages.is_empty()
        && event.messages.iter().all(|message| message.role == "user")
}

fn qq_check_chat_ingress(state: &AppState, event: &ChatPendingEvent) -> Result<(), String> {
    let Some(contact) = qq_chat_binding(state, &event.conversation_id)? else {
        return Ok(());
    };
    // 本机系统留痕不授权启动模型，也不携带远程回复目标。
    if matches!(event.source, ChatEventSource::System)
        && event.queue_mode == ChatQueueMode::Reminder
        && !event.activate_assistant
        && event.sender_info.is_none()
    {
        return Ok(());
    }
    if qq_is_user_input(event) {
        return qq_check_guild_input(state, &contact);
    }
    if !qq_event_matches_contact(event, &contact) {
        return Err(QQ_MISSING_EVENT.into());
    }
    Ok(())
}

fn qq_event_matches_contact(event: &ChatPendingEvent, contact: &RemoteImContact) -> bool {
    qq_queue_sender(event).is_some_and(|sender| {
        sender.channel_id.trim() == contact.channel_id
            && sender.remote_contact_type.trim() == contact.remote_contact_type
            && sender.remote_contact_id.trim() == contact.remote_contact_id
            && !sender.sender_id.trim().is_empty()
            && sender
                .platform_message_id
                .as_deref()
                .is_some_and(|id| !id.trim().is_empty())
            && !event.messages.is_empty()
    })
}

/// 出队后按此刻的绑定和权限复核。返回值只表示本轮是否有本机频道身份。
fn qq_check_activation(
    state: &AppState,
    conversation_id: &str,
    events: &[ChatPendingEvent],
    sources: &[RemoteImActivationSource],
) -> Result<bool, String> {
    let Some(contact) = qq_chat_binding(state, conversation_id)? else {
        // 排队时有实际 QQ 来源，出队时已解绑，不能降级成普通对话。
        if sources
            .iter()
            .any(|source| source.platform == RemoteImPlatform::QqOfficial)
            || events.iter().any(|event| qq_queue_sender(event).is_some())
        {
            return Err(QQ_MISSING_EVENT.into());
        }
        return Ok(false);
    };
    if events.is_empty()
        || events
            .iter()
            .any(|event| event.conversation_id != conversation_id)
    {
        return Err(QQ_MISSING_EVENT.into());
    }
    if sources.is_empty()
        && events
            .iter()
            .all(|event| event.activate_assistant && qq_is_user_input(event))
    {
        qq_check_guild_input(state, &contact)?;
        return Ok(true);
    }
    let [source] = sources else {
        return Err(QQ_MISSING_EVENT.into());
    };
    let config = state_read_config_cached(state)?;
    let channel = remote_im_channel_by_id(&config, &contact.channel_id)
        .ok_or_else(|| "QQ 机器人不存在。".to_string())?;
    // 与外发共用联系人、消息号、会话和板块授权校验，排队后暂停或撤权同样生效。
    qq_check_remote_source(channel, &contact, conversation_id, source)?;
    let mut found_trigger = false;
    for event in events {
        if !qq_event_matches_contact(event, &contact)
            || (contact.remote_contact_type == "guild"
                && qq_guild_event_board(event) != source.qq_board_id.as_deref())
            || (contact.remote_contact_type == "group"
                && !remote_im_event_is_guided_direct_dispatch(event))
        {
            return Err(QQ_MISSING_EVENT.into());
        }
        let message_id = event
            .sender_info
            .as_ref()
            .and_then(|sender| sender.platform_message_id.as_deref());
        found_trigger |= event.activate_assistant
            && message_id.map(str::trim) == source.qq_message_id.as_deref();
    }
    if !found_trigger {
        return Err(QQ_MISSING_EVENT.into());
    }
    Ok(false)
}

#[cfg(test)]
mod qq_chat_activation_tests {
    use super::*;

    const ID: &str = "qq-synthetic-chat";

    fn fixture(scene: &str) -> (AppState, AppConfig, ChatPendingEvent) {
        let state = crate::tests::test_chat_runtime_state();
        let contact: RemoteImContact = serde_json::from_value(serde_json::json!({
            "id": "record", "channelId": "bot", "platform": "qq_official",
            "remoteContactType": scene, "remoteContactId": "123", "boundConversationId": ID,
            "allowReceive": true, "allowSend": true,
        }))
        .expect("合成 QQ 绑定");
        let mut config = AppConfig::default();
        let mut channel = RemoteImChannelConfig {
            id: contact.channel_id.clone(),
            name: "合成机器人".into(),
            platform: RemoteImPlatform::QqOfficial,
            enabled: true,
            ..Default::default()
        };
        channel.qq_scenes.guild.contacts.insert(
            contact.id.clone(),
            QqContactOverride {
                enabled: Some(true),
                board_ids: vec!["456".into()],
                ..Default::default()
            },
        );
        config.remote_im_channels = vec![channel];
        state_write_config_cached(&state, &config).expect("写入合成配置");
        let mut conversation = crate::tests::test_chat_conversation(ID, "active", &now_iso());
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.into();
        conversation.root_conversation_id = Some(remote_im_contact_conversation_key(&contact));
        state_schedule_conversation_persist(&state, &conversation).expect("建立合成会话");
        state_service_upsert_remote_im_contact(&state, &contact).expect("保存合成绑定");
        let mut event =
            build_recovery_system_guided_event(&state, ID, "合成正文").expect("合成事件");
        event.source = ChatEventSource::RemoteIm;
        event.runtime_context = None;
        event.messages[0].speaker_agent_id = None;
        event.messages[0].provider_meta =
            Some(serde_json::json!({"guildId":"123", "channelId":"456"}));
        event.sender_info = Some(RemoteImMessageSource {
            channel_id: contact.channel_id,
            platform: contact.platform,
            im_name: "QQ".into(),
            remote_contact_type: scene.into(),
            remote_contact_id: contact.remote_contact_id,
            remote_contact_name: "示例".into(),
            sender_id: "789".into(),
            sender_name: "成员".into(),
            sender_avatar_url: None,
            platform_message_id: Some("current-message".into()),
        });
        (state, config, event)
    }

    fn sources(event: &ChatPendingEvent) -> Vec<RemoteImActivationSource> {
        collect_remote_im_sources_matching(std::slice::from_ref(event), &[true], |_| true)
    }

    #[test]
    fn qq_forum_first_reply_is_scoped_to_thread_and_current_board_policy() {
        let (state, mut config, mut event) = fixture("guild");
        let set_id = |event: &mut ChatPendingEvent, id: &str| {
            event.sender_info.as_mut().expect("合成来源").platform_message_id = Some(id.into());
        };
        let claim = |event: &ChatPendingEvent| qq_claim_reply_event(&state, event);
        set_id(&mut event, "forum:11:789:thread:11:a");
        assert!(claim(&event).is_err(), "旧配置仅接受点名");
        let entry = config.remote_im_channels[0].qq_scenes.guild.contacts.get_mut("record").expect("频道");
        entry.every_thread_board_ids = vec!["456".into()];
        state_write_config_cached(&state, &config).expect("每帖回复");
        assert!(claim(&event).expect("无点名主帖").is_some());
        let mut other = event.clone();
        set_id(&mut other, "forum:12:789:thread:12:a");
        assert!(!qq_guided_batch_compatible(&event, &other, None));
        let both = collect_remote_im_sources_matching(
            &[event.clone(), other.clone()], &[true, true], |_| true,
        );
        assert_eq!(both.len(), 2, "不能把同一板块的两个主帖当成同一回复目标");
        set_id(&mut event, "forum:11:789:thread:11:m");
        assert!(claim(&event).expect("重复点名主帖").is_none());
        config.remote_im_channels[0].qq_scenes.guild.contacts.get_mut("record").expect("频道").every_thread_board_ids.clear();
        state_write_config_cached(&state, &config).expect("切回仅点名");
        assert!(claim(&other).is_err());
        set_id(&mut event, "forum:11:789:post:13:a");
        assert!(claim(&event).is_err());
        set_id(&mut event, "forum:11:789:post:13:m");
        assert!(claim(&event).expect("楼内点名").is_some());
        assert!(claim(&event).expect("楼内重投").is_none());
    }

    #[test]
    fn qq_local_reminder_is_separate_and_cannot_activate() {
        for scene in ["private", "group", "guild"] {
            let (state, _, remote) = fixture(scene);
            let mut note = remote.clone();
            note.source = ChatEventSource::System;
            note.queue_mode = ChatQueueMode::Reminder;
            note.activate_assistant = false;
            note.sender_info = None;
            note.messages[0].role = "system".into();
            assert!(qq_check_chat_ingress(&state, &note).is_ok());
            assert!(!qq_guided_batch_compatible(&note, &remote, None));
            assert!(!qq_guided_batch_compatible(&remote, &note, None));
            assert!(qq_check_activation(&state, ID, std::slice::from_ref(&note), &[]).is_err());
            note.activate_assistant = true;
            assert!(qq_check_chat_ingress(&state, &note).is_err());
        }
    }

    #[test]
    fn qq_private_and_group_require_the_current_event_even_after_a_real_turn() {
        for scene in ["private", "group"] {
            let (state, mut config, event) = fixture(scene);
            let current = sources(&event);
            let events = std::slice::from_ref(&event);
            assert!(qq_check_chat_ingress(&state, &event).is_ok());
            assert_eq!(qq_check_activation(&state, ID, events, &current), Ok(false));
            assert!(qq_check_activation(&state, ID, &[], &current).is_err());
            let mut old = current.clone();
            old[0].qq_message_id = Some("old-message".into());
            assert!(qq_check_activation(&state, ID, events, &old).is_err());
            assert!(qq_check_activation(&state, ID, events, &[]).is_err());
            let mut local = event.clone();
            local.sender_info = None;
            set_conversation_remote_im_activation_sources(&state, ID, current.clone())
                .expect("留存旧来源");
            for source in [
                ChatEventSource::User,
                ChatEventSource::Task,
                ChatEventSource::System,
                ChatEventSource::Delegate,
                ChatEventSource::Team,
                ChatEventSource::RemoteIm,
            ] {
                local.source = source;
                assert!(ingress_chat_event(&state, local.clone()).is_err());
                let batch = std::slice::from_ref(&local);
                assert!(qq_check_activation(&state, ID, batch, &[]).is_err());
                assert!(qq_check_activation(&state, ID, batch, &current).is_err());
            }
            assert_eq!(qq_check_local_write(&state, ID), Err(QQ_REMOTE_ONLY.into()));
            let session = SessionSelector {
                api_config_id: None,
                agent_id: event.session_info.agent_id.clone(),
                conversation_id: Some(ID.into()),
            };
            assert_eq!(
                check_local_chat_request(&state, Some(&session)),
                Err(QQ_REMOTE_ONLY.into())
            );
            if scene == "group" {
                let mut normal = event.clone();
                normal.queue_mode = ChatQueueMode::Normal;
                assert!(qq_check_activation(&state, ID, &[normal], &current).is_err());
            }
            let channel = &mut config.remote_im_channels[0];
            if scene == "private" {
                channel.qq_scenes.private.enabled = false;
            } else {
                channel.qq_scenes.group.enabled = false;
            }
            state_write_config_cached(&state, &config).expect("排队后暂停场景");
            assert!(qq_check_activation(&state, ID, events, &current).is_err());
            assert!(enqueue_session_notification_dispatch(
                &state,
                ID,
                "示例",
                &event.messages[0],
                "test"
            )
            .is_err());
        }
    }

    #[test]
    fn qq_unbound_conversation_cannot_fall_back_to_local_chat() {
        for scene in ["private", "group", "guild"] {
            let (state, _, mut event) = fixture(scene);
            let remote = sources(&event);
            assert!(
                state_service_remove_remote_im_contact(&state, "record").expect("解绑合成联系人")
            );
            assert!(
                qq_check_activation(&state, ID, std::slice::from_ref(&event), &remote).is_err()
            );
            event.source = ChatEventSource::User;
            event.sender_info = None;
            assert!(qq_check_local_write(&state, ID).is_err());
            assert!(qq_check_chat_ingress(&state, &event).is_err());
            assert!(qq_check_activation(&state, ID, &[event], &[]).is_err());
        }
    }

    #[test]
    fn qq_guild_rechecks_board_and_never_inherits_local_turn() {
        let (state, mut config, mut event) = fixture("guild");
        let remote = sources(&event);
        let events = std::slice::from_ref(&event);
        assert_eq!(qq_check_activation(&state, ID, events, &remote), Ok(false));
        assert!(qq_check_activation(&state, ID, events, &[]).is_err());
        config.remote_im_channels[0]
            .qq_scenes
            .guild
            .contacts
            .get_mut("record")
            .expect("频道设置")
            .board_ids
            .clear();
        state_write_config_cached(&state, &config).expect("排队后撤销板块");
        assert!(qq_check_activation(&state, ID, events, &remote).is_err());
        event.sender_info = None;
        event.source = ChatEventSource::System;
        assert!(qq_check_activation(&state, ID, std::slice::from_ref(&event), &[]).is_err());
        event.source = ChatEventSource::User;
        let local = qq_check_activation(&state, ID, std::slice::from_ref(&event), &[])
            .expect("本机对话无需板块");
        assert!(local);
        assert!(!qq_is_local_guild_turn(&state, ID));
        let first = begin_conversation_round_owner(&state, ID, local, &[]).expect("本机轮次");
        set_conversation_runtime_state(&state, ID, MainSessionState::AssistantStreaming)
            .expect("进入流式");
        assert!(qq_is_local_guild_turn(&state, ID));
        assert!(enqueue_session_notification_dispatch(
            &state,
            ID,
            "示例",
            &event.messages[0],
            "test"
        )
        .is_err());
        let second = begin_conversation_round_owner(&state, ID, false, &remote).expect("远端接管");
        assert!(!qq_is_local_guild_turn(&state, ID));
        assert_eq!(finish_conversation_round(&state, ID, &first), Ok(false));
        assert_eq!(
            get_conversation_remote_im_activation_sources(&state, ID),
            Ok(remote)
        );
        assert_eq!(finish_conversation_round(&state, ID, &second), Ok(true));
        assert!(!qq_is_local_guild_turn(&state, ID));
        config.remote_im_channels[0].qq_scenes.guild.contacts.get_mut("record").expect("频道").enabled = Some(false);
        state_write_config_cached(&state, &config).expect("停用频道");
        assert!(qq_check_activation(&state, ID, &[event], &[]).is_err());
    }
}
