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

/// 链路级：用户消息里的图片与文件 → round events 提取 → ACP 块 / 正文路径行。
///
/// 调度器构造的是 trigger_only 请求，payload 全空；附件只能从这条消息的 `parts` 取。
/// 这个测试走的就是那条真实取数路径，避免再出现「函数本身能跑、数据根本没进来」。
#[test]
fn external_turn_round_events_attachments_reach_the_prompt() {
    let created_at = now_iso();
    let mut message = test_text_message("user", "看图", &created_at);
    message.parts.push(MessagePart::Image {
        mime: "image/jpeg".to_string(),
        bytes_base64: "data:image/jpeg;base64,QUJD".to_string(),
        name: Some("截图.jpg".to_string()),
        compressed: false,
    });
    message.parts.push(MessagePart::Attachment {
        path: r"E:\docs\合同.pdf".to_string(),
        mime: "application/pdf".to_string(),
        name: "合同.pdf".to_string(),
    });
    let mut event = test_pending_event("conversation-external-attachment-chain");
    event.messages = vec![message];

    let prompt = external_turn_prompt_from_events(&[event.clone()]).expect("正文从同一条消息取");
    assert_eq!(prompt, "看图");

    let extracted = external_turn_attachments_from_events(&[event]);
    assert_eq!(extracted.len(), 2, "文本块不参与附件提取");
    assert_eq!(
        extracted[0].bytes_base64.as_deref(),
        Some("QUJD"),
        "图片的 data URL 前缀必须剥掉，否则 base64 解码必失败"
    );
    assert_eq!(extracted[0].mime, "image/jpeg");
    assert_eq!(extracted[1].path.as_deref(), Some(r"E:\docs\合同.pdf"));

    let runtime = test_runtime();
    let acp = runtime.block_on(collect_external_attachments(&extracted, true));
    assert!(acp.fallback_lines.is_empty(), "ACP 通道不应再落正文路径行");
    assert_eq!(acp.blocks.len(), 2);
    match &acp.blocks[0] {
        AcpPromptAttachment::Image {
            mime_type,
            data_base64,
            path,
        } => {
            assert_eq!(mime_type, "image/jpeg");
            assert_eq!(data_base64, "QUJD", "图片内容必须真的进了 image 块");
            if let Some(path) = path {
                let _ = std::fs::remove_file(path);
            }
        }
        other => panic!("第一块应是 image，实际 {other:?}"),
    }
    match &acp.blocks[1] {
        AcpPromptAttachment::ResourceLink { path, .. } => {
            assert_eq!(path, r"E:\docs\合同.pdf", "非图片文件走资源链接")
        }
        other => panic!("第二块应是 resource_link，实际 {other:?}"),
    }

    let fallback = runtime.block_on(collect_external_attachments(&extracted, false));
    assert!(fallback.blocks.is_empty(), "非 ACP 通道没有内容块");
    let request_text = prompt_text_with_attachments(&prompt, &fallback.fallback_lines);
    assert!(
        request_text.contains("[附件图片]"),
        "图片必须留下可读路径行，实际: {request_text}"
    );
    assert!(
        request_text.contains(r"[附件文件] E:\docs\合同.pdf（application/pdf）"),
        "文件路径必须原样落到正文，实际: {request_text}"
    );
    for line in &fallback.fallback_lines {
        if let Some(rest) = line.strip_prefix("[附件图片] ") {
            let path = rest.split('（').next().unwrap_or(rest);
            let _ = std::fs::remove_file(path);
        }
    }
}

// ==================== 外置智能体的待办工具 ====================
//
// 对端（agy 用 `update_steps`、其它 CLI 用 TodoWrite 一类）自己的待办才是这一轮进度的真值。
// 认法必须按语义，不按后端写死；认不出来就不碰会话清单。

#[test]
fn external_agent_todo_items_reads_agy_update_steps() {
    let input = serde_json::json!({
        "steps": [
            { "status": "done", "title": "核查计划文档" },
            { "status": "in_progress", "title": "写单测" },
            { "status": "pending", "title": "跑 typecheck" },
        ]
    });
    let items = external_agent_todo_items("update_steps", &input)
        .expect("update_steps 应被认成待办工具");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].content, "核查计划文档");
    assert_eq!(
        items[0].status, "completed",
        "对端的 done 在 PAI 三态里就是 completed"
    );
    assert_eq!(items[1].status, "in_progress");
    assert_eq!(items[2].status, "pending");
}

#[test]
fn external_agent_todo_items_reads_todowrite_and_ignores_file_tools() {
    let todo_input = serde_json::json!({
        "todos": [{ "status": "completed", "content": "改渲染层" }]
    });
    let items = external_agent_todo_items("TodoWrite", &todo_input)
        .expect("TodoWrite 这类型号应被认成待办工具");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].content, "改渲染层");
    assert_eq!(items[0].status, "completed");

    let read_input = serde_json::json!({ "Path": "D:/x/a.rs", "StartLine": 1 });
    assert!(
        external_agent_todo_items("read_file", &read_input).is_none(),
        "读文件不是待办工具，不能改会议清单"
    );
    assert!(external_agent_todo_items("run_command", &read_input).is_none());
}

#[test]
fn external_agent_todo_items_reads_codex_update_plan() {
    let input = serde_json::json!({
        "explanation": "先统一客户端与连接策略",
        "plan": [
            { "step": "梳理 fetch 与 websearch 的 Client 创建点", "status": "in_progress" },
            { "step": "实现共享 client", "status": "pending" },
        ]
    });
    let items =
        external_agent_todo_items("update_plan", &input).expect("codex 的 update_plan 应被认成待办工具");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].content, "梳理 fetch 与 websearch 的 Client 创建点");
    assert_eq!(items[0].status, "in_progress");
    assert_eq!(items[1].status, "pending");
}

#[test]
fn external_agent_todo_items_reads_claude_desktop_update_plan() {
    // Claude Code Desktop 的待办工具带命名空间，数组叫 items。
    let input = serde_json::json!({
        "items": [
            { "content": "查看 preview 启动配置", "status": "in_progress" },
            { "content": "后台起前端 dev 服务", "status": "pending" },
        ]
    });
    let items = external_agent_todo_items("mcp__ccd_turn__update_plan", &input)
        .expect("ccd_turn 的 update_plan 应被认成待办工具");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].content, "查看 preview 启动配置");
    assert_eq!(items[0].status, "in_progress");
    assert_eq!(items[1].status, "pending");
}

#[test]
fn external_agent_todo_items_skips_items_without_text() {
    let input = serde_json::json!({
        "steps": [
            { "status": "pending", "title": "   " },
            { "status": "pending", "title": "留下我" },
        ]
    });
    let items = external_agent_todo_items("update_steps", &input).expect("应被认成待办工具");
    assert_eq!(items.len(), 1, "没有正文的项不能变成一条空待办");
    assert_eq!(items[0].content, "留下我");
}
