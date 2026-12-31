fn input(kind: &str, board: &str) -> (ChatPendingEvent, RemoteImActivationSource, QqReplyContext) {
    let mut event = crate::tests::qq_board_test_event(board, "请回答这里的问题");
    if kind == "group" {
        event
            .sender_info
            .as_mut()
            .expect("合成发件人")
            .remote_contact_type = kind.into();
        let meta = event.messages[0].provider_meta.as_mut().expect("来源");
        meta["origin"]["contact_type"] = kind.into();
        meta["origin"]["sender_name"] = "群友甲".into();
    }
    let source =
        collect_remote_im_sources_matching(std::slice::from_ref(&event), &[true], |_| true)
            .remove(0);
    let contact = serde_json::from_value(serde_json::json!({
        "id":"record", "channelId": source.channel_id, "platform":"qq_official", "remoteContactType":kind,
        "remoteContactId":source.remote_contact_id, "boundConversationId":event.conversation_id,
        "boundAgentId":event.session_info.agent_id, "allowReceive":true, "allowSend":true,
    })).expect("合成联系人");
    let mut channel = RemoteImChannelConfig {
        platform: RemoteImPlatform::QqOfficial,
        id: source.channel_id.clone(),
        ..Default::default()
    };
    channel.qq_scenes.guild.contacts.insert(
        "record".into(),
        QqContactOverride {
            board_ids: vec!["11".into(), "22".into()],
            ..Default::default()
        },
    );
    channel.qq_scenes.guild.contacts.get_mut("record").expect("频道").response_guidance = Some("频道职责".into());
    channel.qq_scenes.group.response_guidance = "群职责".into();
    let agent = AgentProfile {
        id: event.session_info.agent_id.clone(),
        name: "负责人".into(),
        summary: "公开简介".into(),
        system_prompt: "非公开-人格".into(),
        ..Default::default()
    };
    let context = QqReplyContext {
        config: AppConfig::default(),
        agent,
        api: ApiConfig::default(),
        contact,
        channel,
    };
    (event, source, context)
}

#[test]
fn qq_reply_delegate_prompt_only_has_current_board_and_public_identity() {
    let (event, mut source, context) = input("guild", "11");
    let prompt = qq_reply_prompt(&event, &source, &context).expect("真实事件");
    assert_eq!(prompt.latest_user_text, "成员：请回答这里的问题");
    assert!(prompt.preamble.contains("公开简介") && prompt.preamble.contains("频道职责"));
    assert!(!prompt.preamble.contains("群职责"));
    // 公共说明含“非公开资料”，合成私有字段统一带连字符。
    assert!(!format!("{prompt:?}").contains("非公开-"));
    assert!(prompt.history_messages.is_empty());
    source.qq_board_id = Some("22".into());
    assert!(qq_reply_prompt(&event, &source, &context).is_err());
    source.qq_board_id = Some("11".into());
    source.qq_message_id = Some("另一次触发".into());
    assert!(qq_reply_prompt(&event, &source, &context).is_err());
}

#[test]
fn qq_reply_delegate_group_one_guided_batch_rejects_other_contacts() {
    let (mut event, source, context) = input("group", "11");
    let mut second = event.messages[0].clone();
    second.id = "second".into();
    let origin = &mut second.provider_meta.as_mut().expect("来源")["origin"];
    origin["sender_id"] = "2".into();
    origin["sender_name"] = "群友乙".into();
    origin["platform_message_id"] = "2".into();
    second.parts = vec![MessagePart::Text {
        text: "补充".into(),
        reasoning_content: Some("非公开-推理".into()),
    }];
    event.messages.push(second);
    let prompt = qq_reply_prompt(&event, &source, &context).expect("群秘书已决定应答");
    assert_eq!(
        prompt.latest_user_text,
        "[触发] 群友甲：请回答这里的问题\n群友乙：补充"
    );
    // 公共说明含“非公开资料”，合成私有字段统一带连字符。
    assert!(!format!("{prompt:?}").contains("非公开-"));
    assert!(prompt.preamble.contains("群职责") && !prompt.preamble.contains("频道职责"));
    event.queue_mode = ChatQueueMode::Normal;
    assert!(qq_reply_prompt(&event, &source, &context).is_err());
    event.queue_mode = ChatQueueMode::Guided;
    event.messages[1].provider_meta.as_mut().expect("来源")["origin"]["contact_id"] =
        "other".into();
    assert!(qq_reply_prompt(&event, &source, &context).is_err());
}

#[test]
fn qq_reply_delegate_only_attaches_one_authorized_read_tool() {
    let state = crate::tests::test_chat_runtime_state();
    for (kind, name, path, expected) in [
        (
            "guild",
            "qq_channel",
            "channel/threads",
            "/channels/11/threads",
        ),
        ("group", "qq_group", "members", "/v2/groups/123/members"),
    ] {
        let (_, source, mut context) = input(kind, "11");
        let build = |ctx: &QqReplyContext| {
            qq_reply_tools(
                &state,
                ctx,
                "agent::child::remote_reply_delegate:child",
                &source,
                "child",
            )
        };
        let tools = build(&context);
        assert_eq!(tools.tools.len(), 1);
        assert_eq!(tools.tools[0].name(), name);
        assert_eq!(tools.tool_definitions.len(), 1);
        let properties = &tools.tool_definitions[0].parameters["properties"];
        assert!(properties.get("body").is_none());
        assert_eq!(properties["method"]["enum"], serde_json::json!(["GET"]));
        let target = RemoteImToolTarget {
            channel: context.channel.clone(),
            contact: context.contact.clone(),
            source: Some(source.clone()),
            round_owner: "child".into(),
        };
        let query = |method: &str, path: &str| {
            qq_authorized_path(
                &target,
                name,
                &serde_json::from_value(
                    serde_json::json!({"action":"api","method":method,"path":path}),
                )
                .expect("查询"),
            )
        };
        assert_eq!(query("GET", path).expect("本对象只读"), expected);
        assert!(query("POST", "guild/roles").is_err());
        assert!(query("GET", "guild/channels").is_err());
        context.api.enable_tools = false;
        assert!(build(&context).tools.is_empty());
        context.api.enable_tools = true;
        context.channel.qq_scenes.guild.contacts.get_mut("record").expect("频道").enabled = Some(false);
        context.channel.qq_scenes.group.tool_access = QqToolAccess::Off;
        assert!(build(&context).tools.is_empty());
    }
}

#[tokio::test]
async fn qq_reply_delegate_query_rejects_mixed_or_closed_threads() {
    let state = crate::tests::test_chat_runtime_state();
    let (_, a, _) = input("guild", "11");
    let (_, b, _) = input("guild", "22");
    let session = "agent::child::remote_reply_delegate:child";
    let mut turn = RemoteImToolTurn {
        sources: vec![a, b],
        round_owner: "child".into(),
    };
    assert_eq!(
        qq_load_query_target(&state, session, &turn)
            .await
            .err()
            .as_deref(),
        Some("QQ 委托来源不唯一")
    );
    turn.sources.pop();
    assert_eq!(
        qq_load_query_target(&state, session, &turn)
            .await
            .err()
            .as_deref(),
        Some("QQ 委托已结束")
    );
}

#[test]
fn qq_reply_delegate_threads_finish_out_of_order_without_touching_parent() {
    let state = crate::tests::test_chat_runtime_state();
    let (a, source_a, context) = input("guild", "11");
    let (b, source_b, _) = input("guild", "22");
    let root = &a.conversation_id;
    let mut parent = crate::tests::test_chat_conversation(root, "active", &now_iso());
    parent.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.into();
    parent
        .messages
        .push(qq_reply_message("user", "本机管理", None, None));
    parent.shell_workspace_path = Some("local-only".into());
    state_schedule_conversation_persist(&state, &parent).expect("合成父会话");
    flush_pending_persists_blocking(&state).expect("写入合成父会话");
    {
        let mut slots = lock_conversation_runtime_slots(&state).expect("合成管理轮");
        let slot = conversation_slot_mut(&mut slots, root);
        slot.round_owner = "local".into();
        slot.local_qq_guild_turn = true;
        slot.state = MainSessionState::AssistantStreaming;
    }
    let (first, guard_a, _) =
        qq_start_reply_thread(&state, &a, &source_a, "task-a", &context).expect("委托甲");
    let (second, guard_b, _) =
        qq_start_reply_thread(&state, &b, &source_b, "task-b", &context).expect("委托乙");
    assert_ne!(first.delegate_id, second.delegate_id);
    assert!(!first.notify_assistant_when_done);
    let mut reply = tool_loop_guided_close_reply("内部推理".into(), vec![], None);
    reply.assistant_text = "中间轮说明".into();
    assert!(qq_reply_conclusion(&reply).is_err());
    reply.final_response_text = "  乙结论  ".into();
    assert_eq!(
        qq_finish_reply_thread(&state, &second, guard_b, Ok(reply)).expect("成功"),
        "乙结论"
    );
    assert!(qq_finish_reply_thread(&state, &first, guard_a, Err("模型不可用".into())).is_err());
    for (task, delegate, status, count) in [
        ("task-a", first, DELEGATE_STATUS_FAILED, 1),
        ("task-b", second, DELEGATE_STATUS_COMPLETED, 2),
    ] {
        let id = &delegate.delegate_id;
        assert!(delegate_runtime_thread_get(&state, id)
            .expect("查询运行态")
            .is_none());
        assert_eq!(
            delegate_store_get_delegate(&state.data_path, id)
                .expect("读取状态")
                .status,
            status
        );
        let child = delegate_conversation_store_read(&state.data_path, id)
            .expect("读取委托")
            .expect("独立子会话");
        assert!(child.archived_at.is_some() && child.shell_workspace_path.is_none());
        assert_eq!(child.messages.len(), count);
        assert_eq!(
            child.messages[0].provider_meta.as_ref().expect("委托来源")["taskId"],
            task
        );
        if count == 2 {
            assert_eq!(
                message_text_parts(&child.messages[1]).as_deref(),
                Some("乙结论")
            );
        }
    }
    let meta = conversation_service_v2()
        .get_conversation_meta(&state, root)
        .expect("父会话");
    assert_eq!(meta.message_count, 1);
    let slots = lock_conversation_runtime_slots(&state).expect("状态");
    let slot = slots.get(root).expect("管理轮仍在");
    assert_eq!(slot.round_owner, "local");
    assert!(slot.local_qq_guild_turn && slot.active_remote_im_activation_sources.is_empty());
    assert!(slot.pending_queue.is_empty());
    assert!(matches!(slot.state, MainSessionState::AssistantStreaming));
}
