// ==================== 外部执行的本轮正文提取 ====================
//
// 外部 CLI 拿到的是「这一轮投递进来的正文」。用户发消息时它是 user 角色，队员会话里
// 投递进来的是队长来信（`team_system_message` 按发件人身份写成 assistant 角色）。
// 只看 user 会让外部队员每一封来信都失败在「外部执行需要非空消息正文」。

#[test]
fn external_turn_prompt_prefers_user_message_in_round() {
    let created_at = now_iso();
    let mut event = test_pending_event("conversation-external-prompt-user");
    event.messages = vec![
        test_text_message("assistant", "上一轮的说法", &created_at),
        test_text_message("user", "本轮原话", &created_at),
    ];
    assert_eq!(
        external_turn_prompt_from_events(&[event]).as_deref(),
        Some("本轮原话"),
        "本轮有用户消息时，外部执行拿到的必须是用户原话"
    );
}

#[test]
fn external_turn_prompt_falls_back_to_team_mail_without_user_message() {
    let created_at = now_iso();
    let mut event = test_pending_event("conversation-external-prompt-mail");
    event.source = ChatEventSource::Team;
    event.messages = vec![test_text_message("assistant", "第一封信：报身份", &created_at)];
    assert_eq!(
        external_turn_prompt_from_events(&[event]).as_deref(),
        Some("第一封信：报身份"),
        "队员会话收到的团队来信是 assistant 角色，外部执行必须能取到它"
    );
}

#[test]
fn external_turn_prompt_keeps_none_for_textless_messages() {
    let created_at = now_iso();
    let mut event = test_pending_event("conversation-external-prompt-attachment");
    let mut message = test_text_message("user", "占位", &created_at);
    // 纯附件消息没有文本部分：不猜它的语义，仍交给调用方按「非空正文」报错。
    message.parts = Vec::new();
    event.messages = vec![message];
    assert!(
        external_turn_prompt_from_events(&[event]).is_none(),
        "没有文本部分时不能凭空编一句正文出来"
    );
}

#[test]
fn external_turn_prompt_joins_every_text_part() {
    let created_at = now_iso();
    let mut event = test_pending_event("conversation-external-prompt-parts");
    let mut message = test_text_message("user", "第一段", &created_at);
    message.parts.push(MessagePart::Text {
        text: "  第二段带空白  ".to_string(),
        reasoning_content: None,
    });
    event.messages = vec![message];
    assert_eq!(
        external_turn_prompt_from_events(&[event]).as_deref(),
        Some("第一段\n  第二段带空白  "),
        "同一条消息的多段文本一段都不能丢，原有空白也不裁"
    );
}
