#[cfg(test)]
mod qq_official_tests {
    use super::*;
    use serde_json::json;

    fn test_channel(credentials: Value) -> RemoteImChannelConfig {
        serde_json::from_value(json!({
            "id": "qq-official-test",
            "name": "QQ 官方机器人",
            "platform": "qq_official",
            "enabled": true,
            "credentials": credentials,
        }))
        .expect("构造 QQ 官方机器人渠道失败")
    }

    #[test]
    fn credentials_resolve_api_base_url_by_sandbox_flag() {
        let official = QqOfficialCredentials::from_value(&json!({ "appId": "1", "appSecret": "s" }));
        assert_eq!(official.api_base_url(), QQ_OFFICIAL_API_BASE_URL);
        assert_eq!(official.normalized_api_timeout_ms(), QQ_OFFICIAL_DEFAULT_HTTP_TIMEOUT_MS);

        let sandbox = QqOfficialCredentials::from_value(&json!({
            "appId": "1",
            "appSecret": "s",
            "sandbox": true,
            "apiTimeoutMs": 3000,
        }));
        assert_eq!(sandbox.api_base_url(), QQ_OFFICIAL_SANDBOX_API_BASE_URL);
        assert_eq!(sandbox.normalized_api_timeout_ms(), 3000);
    }

    #[test]
    fn json_i64_accepts_number_and_string() {
        assert_eq!(qq_official_json_i64(&json!(7200)), Some(7200));
        assert_eq!(qq_official_json_i64(&json!("7200")), Some(7200));
        assert_eq!(qq_official_json_i64(&json!("  ")), None);
        assert_eq!(qq_official_json_i64(&json!(null)), None);
    }

    #[test]
    fn upload_type_maps_supported_media_extensions() {
        assert_eq!(
            qq_official_upload_type_for_item("photo.png", "image/png"),
            QQ_OFFICIAL_UPLOAD_TYPE_IMAGE
        );
        assert_eq!(
            qq_official_upload_type_for_item("photo", "image/jpeg"),
            QQ_OFFICIAL_UPLOAD_TYPE_IMAGE
        );
        assert_eq!(
            qq_official_upload_type_for_item("clip.mp4", "application/octet-stream"),
            QQ_OFFICIAL_UPLOAD_TYPE_VIDEO
        );
        assert_eq!(
            qq_official_upload_type_for_item("voice.silk", "audio/x-silk"),
            QQ_OFFICIAL_UPLOAD_TYPE_VOICE
        );
        // 表情图是 webp、文件名还常是无扩展名的「懵」，图片业务必须按 mime 判，
        // 否则会按文件类型上传，对方收到的是附件卡。
        assert_eq!(
            qq_official_upload_type_for_item("懵", "image/webp"),
            QQ_OFFICIAL_UPLOAD_TYPE_IMAGE
        );
        assert_eq!(
            qq_official_upload_type_for_item("anim.gif", "image/gif"),
            QQ_OFFICIAL_UPLOAD_TYPE_IMAGE
        );
        assert_eq!(
            qq_official_upload_type_for_item("photo.bmp", "application/octet-stream"),
            QQ_OFFICIAL_UPLOAD_TYPE_IMAGE
        );
        assert_eq!(
            qq_official_upload_type_for_item("report.pdf", "application/pdf"),
            QQ_OFFICIAL_UPLOAD_TYPE_FILE
        );
    }

    #[test]
    fn contact_scope_requires_known_contact_type() {
        assert_eq!(
            qq_official_scope_for_contact_type("group"),
            Some(QqOfficialSendScope::Group)
        );
        assert_eq!(
            qq_official_scope_for_contact_type("private"),
            Some(QqOfficialSendScope::C2c)
        );
        assert_eq!(
            qq_official_scope_for_contact_type("channel"),
            Some(QqOfficialSendScope::Channel)
        );
        assert_eq!(qq_official_scope_for_contact_type(""), None);
        assert_eq!(qq_official_scope_for_contact_type("guild"), None);
    }

    #[test]
    fn channel_scope_uses_channel_endpoint_and_omits_msg_seq() {
        assert_eq!(
            QqOfficialSendScope::Channel.api_path("CHANNEL_1", "messages"),
            "/channels/CHANNEL_1/messages"
        );
        assert_eq!(
            QqOfficialSendScope::Group.api_path("GROUP_1", "messages"),
            "/v2/groups/GROUP_1/messages"
        );
        assert_eq!(
            QqOfficialSendScope::C2c.api_path("USER_1", "messages"),
            "/v2/users/USER_1/messages"
        );

        // 频道请求体不带 msg_type，也不带 msg_seq，只带 content 与 msg_id。
        let mut body = qq_official_build_text_body(QqOfficialSendScope::Channel, "你好");
        assert_eq!(body, json!({ "content": "你好" }));
        qq_official_apply_passive(
            &mut body,
            QqOfficialSendScope::Channel,
            Some(("msg-1", 1)),
        );
        assert_eq!(body.get("msg_id"), Some(&json!("msg-1")));
        assert!(body.get("msg_seq").is_none());
        assert!(body.get("msg_type").is_none());

        // 群聊与单聊维持原有 msg_type 与 msg_seq 约定。
        let mut group_body = qq_official_build_text_body(QqOfficialSendScope::Group, "在吗");
        assert_eq!(
            group_body.get("msg_type"),
            Some(&json!(QQ_OFFICIAL_MSG_TYPE_TEXT))
        );
        qq_official_apply_passive(
            &mut group_body,
            QqOfficialSendScope::Group,
            Some(("msg-1", 2)),
        );
        assert_eq!(group_body.get("msg_id"), Some(&json!("msg-1")));
        assert_eq!(group_body.get("msg_seq"), Some(&json!(2)));
    }

    #[test]
    fn channel_passive_slot_uses_five_minute_window() {
        let fresh = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now(),
            reply_count: 0,
        };
        assert!(qq_official_passive_slot(QqOfficialSendScope::Channel, Some(&fresh)).is_some());

        let stale = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now()
                - chrono::Duration::seconds(QQ_OFFICIAL_CHANNEL_PASSIVE_WINDOW_SECS + 1),
            reply_count: 0,
        };
        assert!(qq_official_passive_slot(QqOfficialSendScope::Channel, Some(&stale)).is_none());
    }

    #[test]
    fn channel_text_items_are_joined_and_media_is_rejected() {
        let items = vec![
            json!({ "type": "text", "text": "你好" }),
            json!({ "type": "text", "text": "，在吗" }),
        ];
        assert_eq!(
            qq_official_channel_text_from_items(&items),
            Ok("你好，在吗".to_string())
        );
        assert!(qq_official_channel_text_from_items(&[
            json!({ "type": "image", "data": "..." })
        ])
        .is_err());
        assert!(qq_official_channel_text_from_items(&[json!({ "type": "text", "text": "  " })]).is_err());
    }

    #[test]
    fn channel_intent_plan_degrades_to_group_and_c2c_only() {
        let forum = QqOfficialChannelIntentPlan::Forum;
        let public = forum.fallback().expect("论坛不可用时仍保留文字频道");
        assert_eq!(forum.intents(), public.intents() | (1 << 28));
        assert!(forum.guild_subscribed());
        assert_eq!(
            public.intents(),
            QQ_OFFICIAL_INTENT_GROUP_AND_C2C | QQ_OFFICIAL_INTENT_PUBLIC_GUILD_MESSAGES
        );

        let disabled = public.fallback().expect("公域被拒后关闭频道意图");
        assert_eq!(disabled, QqOfficialChannelIntentPlan::Disabled);
        assert_eq!(disabled.intents(), QQ_OFFICIAL_INTENT_GROUP_AND_C2C);
        assert_eq!(disabled.fallback(), None);

        assert!(public.guild_subscribed());
        assert!(!disabled.guild_subscribed());
    }

    #[test]
    fn qq_forum_recognizes_only_real_mentions_and_new_threads() {
        let mut input = json!({"guild_id":47129941624960822_u64,"channel_id":123,"author_id":456,
            "thread_info":{"thread_id":"B_a-1","title":[{"type":1,"text_info":{"text":"问题"}}],
            "content":[{"type":1,"text_info":{"text":"@机器人"}}]}});
        let root = qq_forum_message("FORUM_THREAD_CREATE", &input, "789").expect("主帖");
        assert_eq!(root["id"], "forum:B_a-1:456:thread:B_a-1:a");
        let parsed = qq_official_parse_inbound_identity(&root, QqOfficialInboundScene::Channel).expect("频道");
        assert_eq!(parsed.remote_contact_id, "47129941624960822");
        assert_eq!(parsed.content, "问题\n@机器人");
        assert!(qq_forum_message("FORUM_THREAD_UPDATE", &input, "789").is_none());
        assert!(qq_forum_message("FORUM_THREAD_CREATE", &input, "456").is_none());
        input["post_info"] = json!({"thread_id":"B_a-1","post_id":"c_2","content":[
            {"type":2,"at_info":{"type":1,"user_info":{"id":"789"}}}]});
        assert!(qq_forum_message("FORUM_POST_CREATE", &input, "111").is_none());
        let post = qq_forum_message("FORUM_POST_CREATE", &input, "789").expect("楼内点名");
        assert_eq!(post["id"], "forum:B_a-1:0:post:c_2:m");
    }

    #[test]
    fn passive_slot_expires_outside_window() {
        let fresh = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now(),
            reply_count: 0,
        };
        let slot = qq_official_passive_slot(QqOfficialSendScope::Group, Some(&fresh));
        assert!(slot.is_some());

        let stale = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now()
                - chrono::Duration::seconds(QQ_OFFICIAL_GROUP_PASSIVE_WINDOW_SECS + 1),
            reply_count: 0,
        };
        assert!(qq_official_passive_slot(QqOfficialSendScope::Group, Some(&stale)).is_none());
        // 单聊窗口更长，同一时间点仍然可用
        assert!(qq_official_passive_slot(QqOfficialSendScope::C2c, Some(&stale)).is_some());
        assert!(qq_official_passive_slot(QqOfficialSendScope::Group, None).is_none());
    }

    #[test]
    fn passive_slot_respects_reply_quota() {
        let exhausted = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now(),
            reply_count: QQ_OFFICIAL_GROUP_PASSIVE_MAX_REPLIES,
        };
        assert!(qq_official_passive_slot(QqOfficialSendScope::Group, Some(&exhausted)).is_none());
        // 同样的次数在单聊上限（4 次）下已超限
        assert!(qq_official_passive_slot(QqOfficialSendScope::C2c, Some(&exhausted)).is_none());

        let once = QqOfficialPassiveContext {
            msg_id: "msg-1".to_string(),
            received_at: chrono::Utc::now(),
            reply_count: 1,
        };
        let slot = qq_official_passive_slot(QqOfficialSendScope::Group, Some(&once))
            .expect("窗口内且未超次数时应可用");
        assert_eq!(slot.msg_id, "msg-1");
        assert_eq!(slot.next_seq, 2);
        assert_eq!(slot.remaining, QQ_OFFICIAL_GROUP_PASSIVE_MAX_REPLIES - 1);
    }

    #[tokio::test]
    async fn passive_context_key_uses_platform_openid() {
        let manager = qq_official_manager();
        let channel_id = "qq-official-passive-key-test";
        let openid = "OPENID_TEST_1";
        manager
            .record_passive_context(channel_id, openid, "msg-1")
            .await;
        let context = manager
            .passive_context(channel_id, openid, "msg-1")
            .await
            .expect("按平台 openid 记录后应能查到");
        assert_eq!(context.msg_id, "msg-1");
        assert_eq!(context.reply_count, 0);
        let reply = QqOfficialReply {
            channel_id,
            openid,
            scope: QqOfficialSendScope::Group,
            message_id: "msg-1",
        };
        manager.claim_passive_reply(&reply).await.expect("认领回复");
        assert_eq!(
            manager
                .passive_context(channel_id, openid, "msg-1")
                .await
                .expect("应能查到")
                .reply_count,
            1
        );
        // 空标识不写入脏键
        manager
            .record_passive_context(channel_id, "", "msg-2")
            .await;
        assert!(manager.passive_context(channel_id, "", "msg-2").await.is_none());
        manager.stop_channel(channel_id).await;
        assert!(manager.passive_context(channel_id, openid, "msg-1").await.is_none());
    }

    #[tokio::test]
    async fn qq_passive_reply_never_borrows_a_later_message_or_another_board() {
        let manager = QqOfficialManager::new();
        let reply = QqOfficialReply {
            channel_id: "bot-a",
            openid: "board-a",
            scope: QqOfficialSendScope::Channel,
            message_id: "m1",
        };
        manager
            .record_passive_context("bot-a", "board-b", "m1")
            .await;
        manager
            .record_passive_context("bot-b", "board-a", "m1")
            .await;
        assert!(manager.claim_passive_reply(&reply).await.is_err());
        manager
            .record_passive_context("bot-a", "board-a", "m1")
            .await;
        let first = manager
            .claim_passive_reply(&reply)
            .await
            .expect("同一个板块");
        assert_eq!((first.msg_id.as_str(), first.next_seq), ("m1", 1));
        manager
            .record_passive_context("bot-a", "board-a", "m2")
            .await;
        manager.record_passive_context("bot-a", "board-a", "m1").await;
        let old = manager.claim_passive_reply(&reply).await.expect("后续入站不覆盖本轮，重放不重置配额");
        assert_eq!((old.msg_id.as_str(), old.next_seq), ("m1", 2));
        let absent = QqOfficialReply { message_id: "missing", ..reply };
        assert!(manager.claim_passive_reply(&absent).await.is_err());
        let next = QqOfficialReply {
            message_id: "m2",
            ..reply
        };
        for seq in 1..=QQ_OFFICIAL_CHANNEL_PASSIVE_MAX_REPLIES {
            assert_eq!(
                manager
                    .claim_passive_reply(&next)
                    .await
                    .expect("有效配额")
                    .next_seq,
                i64::from(seq)
            );
        }
        assert!(manager.claim_passive_reply(&next).await.is_err());
        let expired = QqOfficialPassiveContext {
            msg_id: "m2".into(),
            reply_count: 0,
            received_at: chrono::Utc::now()
                - chrono::Duration::seconds(QQ_OFFICIAL_CHANNEL_PASSIVE_WINDOW_SECS + 1),
        };
        assert!(next.slot(Some(&expired)).is_err());
    }

    #[test]
    fn md5_and_sha1_match_known_vectors() {
        assert_eq!(qq_official_md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            qq_official_sha1_hex(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn inbound_identity_parses_c2c_event() {
        let data = json!({
            "id": "ROBOT1.0_msg",
            "author": { "user_openid": "USER_OPENID_1", "username": "红豆" },
            "content": "你好",
            "message_type": 0,
        });
        let identity = qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::C2c)
            .expect("解析单聊事件");

        assert_eq!(identity.message_id, "ROBOT1.0_msg");
        assert_eq!(identity.remote_contact_type, "private");
        assert_eq!(identity.remote_contact_id, "USER_OPENID_1");
        assert_eq!(identity.sender_id, "USER_OPENID_1");
        assert_eq!(identity.sender_name, "红豆");
        assert_eq!(identity.remote_contact_name.as_deref(), Some("红豆"));
        assert_eq!(identity.content, "你好");
    }

    #[test]
    fn inbound_identity_parses_group_event() {
        let data = json!({
            "id": "ROBOT1.0_group_msg",
            "author": { "member_openid": "MEMBER_OPENID_1", "username": "小红" },
            "group_openid": "GROUP_OPENID_1",
            "content": "在吗",
            "message_type": 0,
        });
        let identity = qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::Group)
            .expect("解析群聊事件");
        assert_eq!(identity.remote_contact_type, "group");
        assert_eq!(identity.remote_contact_id, "GROUP_OPENID_1");
        assert_eq!(identity.sender_id, "MEMBER_OPENID_1");
        assert_eq!(identity.sender_name, "小红");
        assert_eq!(identity.remote_contact_name, None);
    }

    #[test]
    fn inbound_identity_rejects_missing_openid() {
        let missing_user = json!({ "id": "m1", "author": { "username": "x" }, "content": "hi" });
        assert!(qq_official_parse_inbound_identity(
            &missing_user,
            QqOfficialInboundScene::C2c
        )
        .is_err());

        let missing_group = json!({ "id": "m2", "author": { "member_openid": "m" }, "content": "hi" });
        assert!(qq_official_parse_inbound_identity(
            &missing_group,
            QqOfficialInboundScene::Group
        )
        .is_err());

        assert!(qq_official_parse_inbound_identity(
            &json!("not-object"),
            QqOfficialInboundScene::C2c
        )
        .is_err());
    }

    #[test]
    fn inbound_identity_parses_channel_event() {
        let data = json!({
            "id": "CHANNEL_MSG_1",
            "channel_id": "CHANNEL_1",
            "guild_id": "GUILD_1",
            "author": { "id": "USER_1", "username": "红豆", "bot": false },
            "content": "<@!BOT_1> 你好",
            "timestamp": "2026-12-31T12:00:00+08:00",
        });
        let identity =
            qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::Channel)
                .expect("解析频道事件");
        assert_eq!(identity.message_id, "CHANNEL_MSG_1");
        assert_eq!(identity.message_type, QQ_OFFICIAL_MESSAGE_TYPE_PLAIN);
        assert_eq!(identity.remote_contact_type, "guild");
        assert_eq!(identity.remote_contact_id, "GUILD_1");
        assert_eq!(identity.remote_contact_name, None);
        assert_eq!(identity.sender_id, "USER_1");
        assert_eq!(identity.sender_name, "红豆");
        assert_eq!(identity.guild_id.as_deref(), Some("GUILD_1"));
        assert_eq!(identity.content, "你好");
    }

    #[test]
    fn inbound_identity_rejects_channel_event_without_channel_id() {
        let data = json!({
            "id": "m1",
            "guild_id": "GUILD_1",
            "author": { "id": "USER_1" },
            "content": "你好",
        });
        assert!(qq_official_parse_inbound_identity(
            &data,
            QqOfficialInboundScene::Channel
        )
        .is_err());
    }

    #[test]
    fn inbound_identity_ignores_channel_bot_author() {
        let data = json!({
            "id": "m1",
            "channel_id": "CHANNEL_1",
            "guild_id": "GUILD_1",
            "author": { "id": "BOT_2", "username": "另一个机器人", "bot": true },
            "content": "你好",
        });
        assert!(qq_official_parse_inbound_identity(
            &data,
            QqOfficialInboundScene::Channel
        )
        .is_err());
    }

    #[test]
    fn channel_mentions_are_stripped_from_content() {
        assert_eq!(
            qq_official_strip_channel_mentions("<@!BOT_1> 你好"),
            "你好"
        );
        assert_eq!(
            qq_official_strip_channel_mentions("<@BOT_1> 你好 <@123>"),
            "你好"
        );
        assert_eq!(qq_official_strip_channel_mentions("<@!BOT_1>"), "");
        assert_eq!(qq_official_strip_channel_mentions("a <@ b"), "a <@ b");
        assert_eq!(qq_official_strip_channel_mentions("普通文本"), "普通文本");
    }

    #[test]
    fn enqueue_input_carries_message_id_and_provider_meta() {
        let channel = test_channel(json!({ "appId": "1", "appSecret": "s" }));
        let data = json!({
            "id": "ROBOT1.0_msg",
            "author": { "user_openid": "USER_1", "username": "红豆" },
            "content": "你好",
            "message_type": 0,
        });
        let identity = qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::C2c)
            .expect("解析单聊事件");

        let parts = vec![ChatIngressPart::Text {
            text: "你好".to_string(),
        }];
        let input = qq_official_build_enqueue_input(
            &channel,
            &identity,
            &data,
            parts,
            QqOfficialInboundScene::C2c,
            false,
        );
        assert_eq!(input.platform, RemoteImPlatform::QqOfficial);
        assert_eq!(input.platform_message_id.as_deref(), Some("ROBOT1.0_msg"));
        assert_eq!(input.remote_contact_type, "private");
        assert_eq!(input.payload.text.as_deref(), Some("你好"));
        let meta = input.payload.provider_meta.as_ref().expect("provider_meta");
        assert_eq!(meta.get("messageId").and_then(Value::as_str), Some("ROBOT1.0_msg"));
        assert_eq!(meta.get("userOpenId").and_then(Value::as_str), Some("USER_1"));
        assert!(meta.get("groupId").map(Value::is_null).unwrap_or(false));
    }

    #[test]
    fn enqueue_input_flags_group_scope_in_provider_meta() {
        let channel = test_channel(json!({ "appId": "1", "appSecret": "s" }));
        let data = json!({
            "id": "ROBOT1.0_group_msg",
            "author": { "member_openid": "MEMBER_1", "username": "小红" },
            "group_openid": "GROUP_1",
            "content": "在吗",
        });
        let identity = qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::Group)
            .expect("解析群聊事件");
        let parts = vec![ChatIngressPart::Text {
            text: "在吗".to_string(),
        }];
        let input = qq_official_build_enqueue_input(
            &channel,
            &identity,
            &data,
            parts,
            QqOfficialInboundScene::Group,
            false,
        );
        assert_eq!(input.remote_contact_type, "group");
        let meta = input.payload.provider_meta.as_ref().expect("provider_meta");
        assert_eq!(meta.get("groupId").and_then(Value::as_str), Some("GROUP_1"));
        assert_eq!(meta.get("memberOpenId").and_then(Value::as_str), Some("MEMBER_1"));
        assert_eq!(meta.get("qqGroupAt").and_then(Value::as_bool), Some(false));
    }

    #[test]
    fn enqueue_input_flags_channel_scope_in_provider_meta() {
        let channel = test_channel(json!({ "appId": "1", "appSecret": "s" }));
        let data = json!({
            "id": "CHANNEL_MSG_1",
            "channel_id": "CHANNEL_1",
            "guild_id": "GUILD_1",
            "author": { "id": "USER_1", "username": "红豆", "bot": false },
            "content": "<@!BOT_1> 在吗",
        });
        let identity =
            qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::Channel)
                .expect("解析频道事件");
        let parts = vec![ChatIngressPart::Text {
            text: identity.content.clone(),
        }];
        let input = qq_official_build_enqueue_input(
            &channel,
            &identity,
            &data,
            parts,
            QqOfficialInboundScene::Channel,
            false,
        );
        assert_eq!(input.remote_contact_type, "guild");
        assert_eq!(input.remote_contact_id, "GUILD_1");
        assert_eq!(input.platform_message_id.as_deref(), Some("CHANNEL_MSG_1"));
        assert_eq!(input.payload.text.as_deref(), Some("在吗"));
        let meta = input.payload.provider_meta.as_ref().expect("provider_meta");
        assert_eq!(meta.get("channelId").and_then(Value::as_str), Some("CHANNEL_1"));
        assert_eq!(meta.get("guildId").and_then(Value::as_str), Some("GUILD_1"));
        assert_eq!(meta.get("qqGroupAt").and_then(Value::as_bool), Some(false));
        assert!(meta.get("groupId").map(Value::is_null).unwrap_or(false));
        assert!(meta.get("userOpenId").map(Value::is_null).unwrap_or(false));
        assert!(meta.get("memberOpenId").map(Value::is_null).unwrap_or(false));
    }

    #[test]
    fn group_at_flag_only_set_for_group_at_event() {
        assert!(qq_official_event_is_group_at(
            QQ_OFFICIAL_EVENT_GROUP_AT_MESSAGE_CREATE
        ));
        assert!(!qq_official_event_is_group_at(
            QQ_OFFICIAL_EVENT_GROUP_MESSAGE_CREATE
        ));
        assert!(!qq_official_event_is_group_at(
            QQ_OFFICIAL_EVENT_C2C_MESSAGE_CREATE
        ));
        assert!(!qq_official_event_is_group_at(""));
        // 旧事件/未知事件名不能当成群 @。
        assert!(!qq_official_event_is_group_at("GROUP_MESSAGE"));
    }

    #[test]
    fn group_at_event_marks_provider_meta_true_and_plain_group_false() {
        let channel = test_channel(json!({ "appId": "1", "appSecret": "s" }));
        let data = json!({
            "id": "ROBOT1.0_group_msg",
            "author": { "member_openid": "MEMBER_1", "username": "小红" },
            "group_openid": "GROUP_1",
            "content": "在吗",
        });
        let identity = qq_official_parse_inbound_identity(&data, QqOfficialInboundScene::Group)
            .expect("解析群聊事件");
        let parts = vec![ChatIngressPart::Text {
            text: "在吗".to_string(),
        }];

        let group_at = qq_official_build_enqueue_input(
            &channel,
            &identity,
            &data,
            parts.clone(),
            QqOfficialInboundScene::Group,
            true,
        );
        let group_at_meta = group_at.payload.provider_meta.as_ref().expect("provider_meta");
        assert_eq!(
            group_at_meta.get("qqGroupAt").and_then(Value::as_bool),
            Some(true)
        );

        let plain_group = qq_official_build_enqueue_input(
            &channel,
            &identity,
            &data,
            parts.clone(),
            QqOfficialInboundScene::Group,
            false,
        );
        let plain_meta = plain_group
            .payload
            .provider_meta
            .as_ref()
            .expect("provider_meta");
        assert_eq!(
            plain_meta.get("qqGroupAt").and_then(Value::as_bool),
            Some(false)
        );

        // 非群场景即使误传 group_at=true 也不能写成群 @。
        let c2c_data = json!({
            "id": "ROBOT1.0_c2c_msg",
            "author": { "user_openid": "USER_1", "username": "红豆" },
            "content": "你好",
        });
        let c2c_identity =
            qq_official_parse_inbound_identity(&c2c_data, QqOfficialInboundScene::C2c)
                .expect("解析单聊事件");
        let c2c_input = qq_official_build_enqueue_input(
            &channel,
            &c2c_identity,
            &c2c_data,
            vec![ChatIngressPart::Text {
                text: "你好".to_string(),
            }],
            QqOfficialInboundScene::C2c,
            true,
        );
        let c2c_meta = c2c_input
            .payload
            .provider_meta
            .as_ref()
            .expect("provider_meta");
        assert_eq!(
            c2c_meta.get("qqGroupAt").and_then(Value::as_bool),
            Some(false)
        );
    }

    #[test]
    fn guild_boards_parse_keeps_kind_and_skips_invalid_items() {
        let body = json!([
            { "id": "BOARD_TEXT", "name": "使用答疑", "type": 0 },
            { "id": "BOARD_VOICE", "name": "语音大厅", "type": 2 },
            { "name": "缺 id 的板块", "type": 0 },
            { "id": "BOARD_TEXT", "name": "重复 id", "type": 0 },
        ]);
        let boards = qq_official_parse_guild_boards(&body).expect("解析子频道列表");
        assert_eq!(
            boards,
            vec![
                QqOfficialGuildBoard {
                    id: "BOARD_TEXT".to_string(),
                    name: "使用答疑".to_string(),
                    kind: 0,
                },
                QqOfficialGuildBoard {
                    id: "BOARD_VOICE".to_string(),
                    name: "语音大厅".to_string(),
                    kind: 2,
                },
            ]
        );
        let serialized = serde_json::to_value(&boards[0]).expect("序列化子频道");
        assert_eq!(
            serialized,
            json!({ "id": "BOARD_TEXT", "name": "使用答疑", "kind": 0 })
        );

        let wrapped = json!({ "channels": [{ "id": "BOARD_2", "name": "功能反馈", "kind": 0 }] });
        assert_eq!(
            qq_official_parse_guild_boards(&wrapped).expect("解析包裹结构"),
            vec![QqOfficialGuildBoard {
                id: "BOARD_2".to_string(),
                name: "功能反馈".to_string(),
                kind: 0,
            }]
        );
        assert!(qq_official_parse_guild_boards(&json!({ "items": [] })).is_err());
        assert!(qq_official_parse_guild_boards(&json!("bad")).is_err());
    }

    #[test]
    fn guild_boards_url_rejects_unsafe_guild_id() {
        assert_eq!(
            qq_official_guild_boards_url("https://api.sgroup.qq.com", "GUILD_1")
                .expect("构造子频道地址"),
            "https://api.sgroup.qq.com/guilds/GUILD_1/channels"
        );
        assert!(qq_official_guild_boards_url("https://api.sgroup.qq.com", "").is_err());
        assert!(qq_official_guild_boards_url("https://api.sgroup.qq.com", "../other").is_err());
    }

    #[tokio::test]
    async fn scene_status_reports_actual_subscription_and_observed_group_events() {
        let manager = QqOfficialManager::new();
        let initial = manager.scene_status("qq-channel").await;
        assert_eq!(initial, QqOfficialSceneStatus::default());
        assert!(!initial.guild_subscribed);
        assert!(!initial.group_full_messages);

        manager.set_state("qq-channel", true, None, None).await;
        manager.set_guild_subscription("qq-channel", QqOfficialChannelIntentPlan::Forum).await;
        assert!(manager.scene_status("qq-channel").await.forum_subscribed);
        manager.set_guild_subscription("qq-channel", QqOfficialChannelIntentPlan::Public).await;
        assert!(!manager.scene_status("qq-channel").await.forum_subscribed);
        let subscribed = manager.scene_status("qq-channel").await;
        assert!(subscribed.guild_subscribed);
        assert!(!subscribed.group_full_messages);

        // 只有真正观察到 GROUP_MESSAGE_CREATE 才置真。
        manager.mark_group_full_message_observed("qq-channel").await;
        let observed = manager.scene_status("qq-channel").await;
        assert!(observed.guild_subscribed);
        assert!(observed.group_full_messages);
        assert_eq!(
            serde_json::to_value(observed).expect("序列化场景状态"),
            json!({ "guildSubscribed": true, "forumSubscribed": false, "groupFullMessages": true })
        );

        // 断线后频道订阅不再成立；渠道停止后连群消息观察也清零。
        manager.set_state("qq-channel", false, None, None).await;
        let disconnected = manager.scene_status("qq-channel").await;
        assert!(!disconnected.guild_subscribed);
        assert!(disconnected.group_full_messages);

        manager.stop_channel_inner("qq-channel").await;
        let stopped = manager.scene_status("qq-channel").await;
        assert!(!stopped.guild_subscribed);
        assert!(!stopped.group_full_messages);

        // 未知渠道不假设任何能力。
        assert_eq!(manager.scene_status("missing-channel").await, QqOfficialSceneStatus::default());
    }

    #[test]
    fn command_error_serializes_kind_and_fields_without_parsing_text() {
        let timeout = QqOfficialCommandError::Timeout {
            timeout_ms: QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS,
            detail: format!(
                "请求 QQ 子频道列表超时（{}ms）",
                QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS
            ),
        };
        assert_eq!(timeout.message(), "请求 QQ 子频道列表超时（10000ms）");
        assert_eq!(
            serde_json::to_value(&timeout).expect("序列化超时错误"),
            json!({
                "kind": "timeout",
                "timeoutMs": QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS,
                "detail": "请求 QQ 子频道列表超时（10000ms）",
            })
        );

        let remote = QqOfficialCommandError::Remote {
            status: Some(502),
            detail: "请求 QQ 子频道列表失败: HTTP 502".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&remote).expect("序列化远端错误"),
            json!({
                "kind": "remote",
                "status": 502,
                "detail": "请求 QQ 子频道列表失败: HTTP 502",
            })
        );

        let url_err = qq_official_guild_boards_url("https://api.sgroup.qq.com", "../other")
            .expect_err("越界 guild id 应被拒绝");
        assert_eq!(
            serde_json::to_value(&url_err).expect("序列化入参错误")["kind"],
            json!("invalidInput")
        );
        let parse_err = qq_official_parse_guild_boards(&json!("bad"))
            .expect_err("响应格式不符应报错");
        assert_eq!(
            serde_json::to_value(&parse_err).expect("序列化远端错误")["kind"],
            json!("remote")
        );
        // 线程层兜底只把未知字符串归为内部缺陷；业务分类不靠文案反推。
        let internal = QqOfficialCommandError::from("线程任务异常".to_string());
        assert_eq!(
            serde_json::to_value(&internal).expect("序列化内部错误")["kind"],
            json!("internal")
        );
    }

    #[tokio::test]
    async fn web_inner_entries_keep_string_error_boundary() {
        let boards_result: Result<Vec<QqOfficialGuildBoard>, String> =
            qq_official_list_guild_boards_inner(
                &AppState::default(),
                QqOfficialListGuildBoardsInput {
                    contact_id: "   ".to_string(),
                },
            )
            .await;
        assert_eq!(
            boards_result.expect_err("空联系人应报错"),
            "联系人 ID 不能为空"
        );

        let scene_result: Result<QqOfficialSceneStatus, String> =
            qq_official_scene_status_inner(QqOfficialSceneStatusInput {
                channel_id: "  ".to_string(),
            })
            .await;
        assert_eq!(scene_result.expect_err("空渠道应报错"), "渠道 ID 不能为空");

        let structured = qq_official_scene_status_core(QqOfficialSceneStatusInput {
            channel_id: "  ".to_string(),
        })
        .await
        .expect_err("空渠道应返回结构化错误");
        assert!(matches!(
            structured,
            QqOfficialCommandError::InvalidInput { .. }
        ));
        assert_eq!(
            serde_json::to_value(&structured).expect("序列化场景状态错误")["kind"],
            json!("invalidInput")
        );
    }
}
