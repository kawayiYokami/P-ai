use super::*;
use serde_json::json;

const MAIN: &str = "qq-synthetic-main";

#[test]
fn qq_history_confirmed_attachments_keep_order_without_local_paths() {
    let mut payload = json!({"content": [
        {"type":"image", "name":"private\\photo.png"},
        {"type":"file", "name":"private/report.pdf", "path":"private/report.pdf"},
        {"type":"image", "url":"private/hidden.png"}
    ]});
    let attachments = "[图片] photo.png\n[文件] report.pdf\n[图片]";
    assert_eq!(qq_sent_history_text(&payload), attachments);
    payload["content"]
        .as_array_mut()
        .expect("合成内容")
        .insert(0, json!({"type":"text", "text":"附件如下"}));
    assert_eq!(
        qq_sent_history_text(&payload),
        format!("附件如下\n{attachments}")
    );
}

fn fixture(scene: &str) -> (AppState, RemoteImContact, RemoteImActivationSource) {
    let state = crate::tests::test_chat_runtime_state();
    state_write_config_cached(&state, &AppConfig::default()).expect("合成配置");
    let contact: RemoteImContact = serde_json::from_value(json!({
        "id":"record", "platform":"qq_official", "channelId":"bot", "remoteContactId":"123",
        "remoteContactType":scene, "boundConversationId":MAIN, "boundAgentId":DEFAULT_AGENT_ID,
    }))
    .expect("合成联系人");
    let mut parent = crate::tests::test_chat_conversation(MAIN, "active", &now_iso());
    parent.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.into();
    parent.root_conversation_id = Some(remote_im_contact_conversation_key(&contact));
    parent.messages.push(original("local-only"));
    let paths = message_store::message_store_paths(&state.data_path, MAIN).expect("合成会话路径");
    message_store::chat_store_write_snapshot(&paths, &parent).expect("保存合成主会话");
    state_service_upsert_remote_im_contact(&state, &contact).expect("保存绑定");
    let source = RemoteImActivationSource {
        channel_id: contact.channel_id.clone(),
        platform: contact.platform.clone(),
        remote_contact_type: scene.to_owned(),
        remote_contact_id: contact.remote_contact_id.clone(),
        remote_contact_name: String::new(),
        qq_conversation_id: Some(MAIN.into()),
        qq_message_id: Some("platform-7".into()),
        qq_board_id: (scene == "guild").then(|| "456".to_string()),
    };
    (state, contact, source)
}

fn original(id: &str) -> ChatMessage {
    ChatMessage {
        id: id.into(),
        role: "user".into(),
        created_at: now_iso(),
        speaker_agent_id: None,
        parts: vec![MessagePart::Text {
            text: id.into(),
            reasoning_content: None,
        }],
        provider_meta: Some(json!({
            "guildId":"123", "channelId":"456", "messageId":"platform-7",
            "origin": {"conversation_id":MAIN, "sender_id":"member", "platform_message_id":"platform-7"}
        })),
        extra_text_blocks: vec![],
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    }
}

fn page(
    state: &AppState,
    input: Value,
) -> Result<RemoteImContactConversationBlockPageOutput, String> {
    remote_im_get_contact_conversation_block_page_inner(
        serde_json::from_value(input).expect("分页请求"),
        state,
    )
}

#[tokio::test]
async fn qq_history_guild_is_read_only_and_keeps_origin_out_of_main() {
    let (state, contact, source) = fixture("guild");
    let history = json!({"contactId":"record", "track":"history"});
    assert!(page(&state, history.clone())
        .expect("首屏")
        .messages
        .is_empty());
    assert!(remote_im_find_secretary_conversation(&state, MAIN)
        .expect("查侧会话")
        .is_none());
    let original = original("pai-7");
    qq_append_guild_history(&state, &contact, &original)
        .await
        .expect("记录原文");
    qq_append_guild_history(&state, &contact, &original)
        .await
        .expect("重复补写");
    assert_eq!(
        page(&state, history.clone())
            .expect("补写后历史")
            .messages
            .len(),
        1
    );
    let side = remote_im_find_secretary_conversation(&state, MAIN)
        .expect("查侧会话")
        .expect("有历史");
    assert!(remote_im_reject_secretary_write_target(&state, &side).is_err());
    assert_eq!(
        message_origin_string(&original, "conversation_id"),
        Some(MAIN)
    );
    assert_eq!(
        page(&state, history.clone())
            .expect("待回执")
            .messages
            .len(),
        1
    );
    qq_append_sent_history(&state, &source, "实际送达的正文")
        .await
        .expect("确认发送");
    let main = page(&state, json!({"contactId":"record"})).expect("默认主会话");
    assert_eq!(main.messages.len(), 1);
    assert_eq!(main.messages[0].id, "local-only");
    let records = page(&state, history.clone()).expect("问答");
    assert_eq!(records.messages.len(), 2);
    let question = &records.messages[0];
    assert_eq!(question.id, original.id);
    assert_eq!(
        message_origin_string(question, "conversation_id"),
        Some(side.as_str())
    );
    assert_eq!(message_origin_string(question, "sender_id"), Some("member"));
    let reply = &records.messages[1];
    assert_eq!(reply.role, "assistant");
    assert!(
        matches!(reply.parts.as_slice(), [MessagePart::Text { text, reasoning_content: None }] if text == "实际送达的正文")
    );
    assert_eq!(
        reply.provider_meta.as_ref().expect("板块")["channelId"],
        "456"
    );
    assert!(reply.tool_call.is_none() && reply.mcp_call.is_none());
    for wrong_id in ["platform-7", "local-only"] {
        let mut request = history.clone();
        request["anchorMessageId"] = json!(wrong_id);
        assert!(
            page(&state, request).is_err(),
            "不能按平台号或其他轨道的消息定位"
        );
    }
}

#[tokio::test]
async fn qq_history_group_reuses_secretary_and_web_anchor_selects_older_page() {
    let (state, contact, source) = fixture("group");
    let side =
        remote_im_resolve_or_create_secretary_conversation(&state, MAIN, &contact).expect("群秘书");
    let records: Vec<_> = (0..200).map(|i| original(&format!("pai-{i}"))).collect();
    conversation_service_v2()
        .append_messages(&state, &side, &records)
        .await
        .expect("合成群入站");
    qq_append_sent_history(&state, &source, "第 201 条")
        .await
        .expect("群回执");
    let latest = page(&state, json!({"contactId":"record", "track":"history"})).expect("最新一页");
    assert_eq!(latest.selected_block_id, 2);
    assert_eq!(latest.messages.len(), 1);
    assert_eq!(latest.messages[0].role, "assistant");
    assert_eq!(latest.blocks[1].first_message_id, "pai-100");
    assert_eq!(latest.blocks[1].last_message_id, "pai-199");
    assert!(latest.has_prev_block && !latest.has_next_block);
    let input =
        json!({"contactId":"record", "track":"history", "blockId":2, "anchorMessageId":"pai-103"});
    let desktop = page(&state, input.clone()).expect("桌面按本地 ID 定位");
    assert_eq!(desktop.selected_block_id, 1);
    assert!(desktop.has_prev_block && desktop.has_next_block);
    assert_eq!(desktop.messages.len(), 100);
    assert_eq!(desktop.messages[3].id, "pai-103");
    for params in [input.clone(), json!({"input":input})] {
        let web = ide_chat_remote_im_block_page_command(&state, params)
            .await
            .expect("Web 按本地 ID 定位");
        assert_eq!(web, serde_json::to_value(&desktop).expect("桌面回包"));
    }
    let first = page(
        &state,
        json!({"contactId":"record", "track":"history", "blockId":0}),
    )
    .expect("第一页");
    assert!(!first.has_prev_block && first.has_next_block);
    assert_eq!(first.messages[99].id, "pai-99");
}

#[tokio::test]
async fn qq_history_rejects_stale_binding_and_private_contact() {
    let (state, mut contact, source) = fixture("guild");
    let saved = contact.clone();
    qq_append_guild_history(&state, &saved, &original("pai-1"))
        .await
        .expect("原文");
    contact.bound_conversation_id = None;
    state_service_upsert_remote_im_contact(&state, &contact).expect("解绑");
    assert!(qq_append_sent_history(&state, &source, "迟到回执")
        .await
        .is_err());
    assert!(qq_append_guild_history(&state, &saved, &original("pai-2"))
        .await
        .is_err());
    let history = json!({"contactId":"record", "track":"history"});
    assert!(page(&state, history.clone()).is_err(), "不得按根键找回");
    let (private, _, _) = fixture("private");
    assert!(page(&private, history).is_err());
}
