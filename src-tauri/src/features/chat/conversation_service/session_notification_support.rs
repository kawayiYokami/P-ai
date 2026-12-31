/// 委托结果回来时要提的一句：结果里的关键判断由主助理自己核验。
const DELEGATE_RESULT_VERIFY_REMINDER: &str =
    include_str!("../../../../resources/prompts/tools/delegate-result-reminder.md");

fn normalized_session_search_keyword(keyword: Option<&str>) -> Option<String> {
    keyword
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_lowercase())
}

fn session_search_hit(haystacks: &[String], keyword: Option<&str>) -> bool {
    let Some(keyword) = normalized_session_search_keyword(keyword) else {
        return true;
    };
    haystacks.iter().any(|value| {
        let normalized = value.trim().to_lowercase();
        !normalized.is_empty() && normalized.contains(&keyword)
    })
}

fn session_notification_source_label(
    title: &str,
    persona_name: Option<&str>,
) -> String {
    let title = title.trim();
    let persona_name = persona_name.unwrap_or("").trim();
    let left = if title.is_empty() { "未命名会话" } else { title };
    let right = if persona_name.is_empty() { "未绑定人格" } else { persona_name };
    format!("[{}·{}]", left, right)
}

fn delegate_completion_notification_label(persona_name: Option<&str>) -> String {
    let persona_name = persona_name.unwrap_or("").trim();
    if persona_name.is_empty() {
        "未绑定人格".to_string()
    } else {
        persona_name.to_string()
    }
}

fn sanitize_fold_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('<', "‹")
        .replace('>', "›")
}

fn neutralize_fold_markup(content: &str) -> String {
    content
        .lines()
        .map(|line| {
            let trimmed = line.trim().to_ascii_lowercase();
            if trimmed == "</details>"
                || trimmed == "</summary>"
                || trimmed == "<details>"
                || trimmed == "<summary>"
                || trimmed.starts_with("<details ")
            {
                format!("\\{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 拼一段折叠 markdown：标题进 `<summary>`，正文在折叠体内，正文里自带的结构标签先被转义。
///
/// `open` 决定默认展开还是收起。两处调用方都用收起：系统提醒的正文是次要信息，
/// 队伍邮件的形态是「标题在外面、内容折叠」，两面一致。
fn format_fold_block(title: &str, content: &str, open: bool) -> String {
    let attrs = if open { " open" } else { "" };
    format!(
        "<details{attrs}>\n<summary>{}</summary>\n{}\n</details>",
        sanitize_fold_title(title),
        neutralize_fold_markup(content.trim()),
    )
}

fn format_system_user_fold(title: &str, content: &str) -> String {
    format_fold_block(title, content, false)
}

fn build_delegate_completion_notification_body(
    state: &AppState,
    target_agent_id: &str,
    delegate_title: &str,
    content: &str,
) -> Result<String, String> {
    let normalized_title = delegate_title.trim();
    if normalized_title.is_empty() {
        return Err("委托标题不能为空".to_string());
    }
    let normalized_content = content.trim();
    if normalized_content.is_empty() {
        return Err("通知正文不能为空".to_string());
    }
    let runtime_snapshot = load_runtime_organization_snapshot(state)?;
    let persona_name = runtime_snapshot
        .agents
        .iter()
        .find(|agent| agent.id.trim() == target_agent_id.trim())
        .map(|agent| agent.name.trim().to_string());
    let label = delegate_completion_notification_label(persona_name.as_deref());
    let title = format!("{label}的{normalized_title}委托执行成功");
    Ok(format_system_user_fold(
        &title,
        &format!("{normalized_content}\n\n{}", DELEGATE_RESULT_VERIFY_REMINDER.trim()),
    ))
}

fn build_session_notification_body(
    state: &AppState,
    source_conversation_id: &str,
    content: &str,
) -> Result<String, String> {
    let normalized_conversation_id = source_conversation_id.trim();
    if normalized_conversation_id.is_empty() {
        return Err("sourceConversationId 不能为空".to_string());
    }
    let normalized_content = content.trim();
    if normalized_content.is_empty() {
        return Err("通知正文不能为空".to_string());
    }
    let runtime_snapshot = load_runtime_organization_snapshot(state)?;
    let conversation_meta = conversation_service_v2()
        .get_conversation_meta(state, normalized_conversation_id)
        .map_err(|_| "来源会话不存在".to_string())?;
    let persona_name = runtime_snapshot
        .agents
        .iter()
        .find(|agent| agent.id.trim() == conversation_meta.agent_id.trim())
        .map(|agent| agent.name.trim().to_string())
        .filter(|value| !value.is_empty());
    let label = session_notification_source_label(
        &conversation_meta.title,
        persona_name.as_deref(),
    );
    Ok(format_system_user_fold(&label, normalized_content))
}

fn build_session_notification_message(text: &str) -> ChatMessage {
    ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now_iso(),
        speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
        parts: vec![MessagePart::Text {
            text: text.to_string(),
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(serde_json::json!({
            "messageKind": "session_notification",
            "sessionNotification": true,
        })),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    }
}

fn selected_messages_notification_content(selected_messages: &[ChatMessage]) -> String {
    selected_messages
        .iter()
        .map(|message| {
            let speaker = match message.role.trim().to_ascii_lowercase().as_str() {
                "user" => "用户",
                "assistant" => "助手",
                "system" => "系统",
                "tool" => "工具",
                _ => "消息",
            };
            let text = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    MessagePart::Text { text, .. } => Some(text.trim()),
                    _ => None,
                })
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() {
                format!("[{speaker}]: [空消息]")
            } else {
                format!("[{speaker}]: {text}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[derive(Debug, Clone)]
struct SessionNotificationDispatchRequest {
    state: AppState,
    target_conversation_id: String,
    body: String,
    message: ChatMessage,
    action: String,
    /// 本地会话入队时使用的队列模式：引导会激活主助理，提醒只落历史。
    queue_mode: ChatQueueMode,
}

fn session_notification_body_preview(body: &str) -> String {
    let preview = body.trim().chars().take(60).collect::<String>();
    if preview.is_empty() {
        "[空正文]".to_string()
    } else {
        preview
    }
}

fn session_notification_dispatch_sender(
) -> Result<&'static std::sync::mpsc::Sender<SessionNotificationDispatchRequest>, String> {
    static SENDER: OnceLock<std::sync::mpsc::Sender<SessionNotificationDispatchRequest>> =
        OnceLock::new();
    if let Some(sender) = SENDER.get() {
        return Ok(sender);
    }

    let (tx, rx) = std::sync::mpsc::channel::<SessionNotificationDispatchRequest>();
    std::thread::Builder::new()
        .name("session-notification-worker".to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("session-notification-async")
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => {
                    runtime_log_error(format!(
                        "[聊天] 失败 任务=启动后台投递 worker 原因={err}"
                    ));
                    return;
                }
            };
            runtime_log_info("[聊天] 完成 任务=启动后台投递 worker".to_string());
            for request in rx {
                runtime_log_debug(format!(
                    "[聊天] 开始 任务=接收投递请求 动作={} 正文预览={}",
                    request.action,
                    session_notification_body_preview(&request.body)
                ));
                runtime.spawn(async move {
                    let outcome =
                        futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(
                            process_session_notification_dispatch_request(request),
                        ))
                        .await;
                    match outcome {
                        Ok(Ok(())) => {}
                        Ok(Err(err)) => runtime_log_error(format!(
                            "[聊天] 失败 任务=执行会话投递 原因={err}"
                        )),
                        Err(panic_payload) => {
                            let panic_text = panic_payload
                                .downcast_ref::<&str>()
                                .map(|text| (*text).to_string())
                                .or_else(|| {
                                    panic_payload.downcast_ref::<String>().cloned()
                                })
                                .unwrap_or_else(|| "未知 panic".to_string());
                            runtime_log_error(format!(
                                "[聊天] 失败 任务=执行会话投递 原因=投递协程 panic 崩溃={panic_text}"
                            ));
                        }
                    }
                });
            }
            runtime_log_warn("[聊天] 跳过 任务=后台投递 worker 原因=请求通道已关闭".to_string());
        })
        .map_err(|err| format!("启动会话通知 worker 失败: {err}"))?;

    let _ = SENDER.set(tx);
    SENDER
        .get()
        .ok_or_else(|| "会话通知 worker 启动后未注册 sender".to_string())
}

fn enqueue_system_user_forward(
    state: &AppState,
    target_conversation_id: &str,
    text: &str,
    action: &str,
) -> Result<(), String> {
    enqueue_system_user_forward_with_mode(
        state,
        target_conversation_id,
        text,
        action,
        ChatQueueMode::Guided,
    )
}

/// 只留痕不激活：与引导同形入队并落历史，但不激活主助理，也不参与打断与让位判据。
///
/// 后台终端写回用它——任务结束时用户要的是「能查到结果」，不是被助手主动接话。
fn enqueue_system_user_forward_as_reminder(
    state: &AppState,
    target_conversation_id: &str,
    text: &str,
    action: &str,
) -> Result<(), String> {
    enqueue_system_user_forward_with_mode(
        state,
        target_conversation_id,
        text,
        action,
        ChatQueueMode::Reminder,
    )
}

/// 引导投递：会激活主助理开新回合，用于需要助手接住结果的系统通知
/// （如后台 shell 自然完成、执行失败、超时）。
fn enqueue_system_user_forward_as_guided(
    state: &AppState,
    target_conversation_id: &str,
    text: &str,
    action: &str,
) -> Result<(), String> {
    enqueue_system_user_forward_with_mode(
        state,
        target_conversation_id,
        text,
        action,
        ChatQueueMode::Guided,
    )
}

fn enqueue_system_user_forward_with_mode(
    state: &AppState,
    target_conversation_id: &str,
    text: &str,
    action: &str,
    queue_mode: ChatQueueMode,
) -> Result<(), String> {
    enqueue_session_notification_dispatch_with_mode(
        state,
        target_conversation_id,
        text,
        &build_session_notification_message(text),
        action,
        queue_mode,
    )
}

fn enqueue_session_notification_dispatch(
    state: &AppState,
    target_conversation_id: &str,
    body: &str,
    message: &ChatMessage,
    action: &str,
) -> Result<(), String> {
    enqueue_session_notification_dispatch_with_mode(
        state,
        target_conversation_id,
        body,
        message,
        action,
        ChatQueueMode::Guided,
    )
}

fn enqueue_session_notification_dispatch_with_mode(
    state: &AppState,
    target_conversation_id: &str,
    body: &str,
    message: &ChatMessage,
    action: &str,
    queue_mode: ChatQueueMode,
) -> Result<(), String> {
    let normalized_target_conversation_id = target_conversation_id.trim();
    if qq_chat_binding(state, normalized_target_conversation_id)?.is_some() {
        return Err(QQ_NO_PROACTIVE_SEND.to_string());
    }
    let sender = session_notification_dispatch_sender()?;
    runtime_log_info(format!(
        "[聊天] 开始 任务=投递请求入队 动作={} 正文预览={}",
        action,
        session_notification_body_preview(body)
    ));
    sender
        .send(SessionNotificationDispatchRequest {
            state: state.clone(),
            target_conversation_id: normalized_target_conversation_id.to_string(),
            body: body.to_string(),
            message: message.clone(),
            action: action.to_string(),
            queue_mode,
        })
        .map_err(|err| format!("投递会话通知入队失败: {err}"))?;
    runtime_log_info(format!(
        "[聊天] 完成 任务=投递请求入队 动作={}",
        action
    ));
    Ok(())
}

async fn process_session_notification_dispatch_request(
    request: SessionNotificationDispatchRequest,
) -> Result<(), String> {
    let started_at = std::time::Instant::now();
    runtime_log_info(format!(
        "[聊天] 开始 任务=执行会话投递 动作={}",
        request.action
    ));

    let service = conversation_service_v2();
    let target_conversation_id = request.target_conversation_id.trim().to_string();
    let target_conversation_meta = service
        .get_conversation_meta(&request.state, &target_conversation_id)
        .map_err(|err| {
            runtime_log_error(format!(
                "[聊天] 失败 任务=目标会话元数据读取 动作={} 原因={err}",
                request.action
            ));
            format!("目标会话元数据读取失败: {err}")
        })?;
    runtime_log_info(format!(
        "[聊天] 节点 任务=投递元数据读取完成 动作={} 远程IM联系人={} 类型={} 耗时={}",
        request.action,
        target_conversation_meta.is_remote_im_contact,
        target_conversation_meta.conversation_kind.trim(),
        started_at.elapsed().as_millis()
    ));

    if target_conversation_meta.is_remote_im_contact {
        // 远程联系人保持原投递：渠道外发 + 历史写入 + 前端事件
        service
            .deliver_session_notification(
                &request.state,
                &target_conversation_id,
                &request.body,
                &request.message,
                &request.action,
            )
            .await?;
        runtime_log_info(format!(
            "[聊天] 完成 任务=会话间投递 动作={} 耗时={}",
            request.action,
            started_at.elapsed().as_millis()
        ));
        return Ok(());
    }

    // 运行时能力判据：未归档的本地 chat / side_chat 会话都能收通知（分支会话是 side_chat）
    if !service
        .conversation_meta_is_local_conversation_runtime_meta_view(&target_conversation_meta)
    {
        return Err(format!(
            "目标会话不支持通知投递，kind={}",
            target_conversation_meta.conversation_kind.trim()
        ));
    }

    // 本地普通会话：系统引导消息入队（Guided），会话空闲时插话并激活主助理开新回合
    let conversation = service
        .get_conversation_metadata_record(&request.state, &target_conversation_id)?;
    let mut runtime_context =
        runtime_context_new("session_notification", "session_notification");
    runtime_context.request_id = Some(format!(
        "session-notification-request-{}",
        Uuid::new_v4()
    ));
    runtime_context.dispatch_id = Some(format!(
        "session-notification-dispatch-{}",
        Uuid::new_v4()
    ));
    runtime_context.target_conversation_id = Some(target_conversation_id.clone());
    runtime_context.root_conversation_id = conversation
        .root_conversation_id
        .clone()
        .or_else(|| Some(target_conversation_id.clone()));
    runtime_context.executor_agent_id = Some(conversation.agent_id.clone());
    // 只有引导会开新回合；提醒只落历史，用户回来看得到，但助手不会被激活接话。
    let activate_assistant = request.queue_mode == ChatQueueMode::Guided;
    let event = ChatPendingEvent {
        id: format!("session-notification-{}", Uuid::new_v4()),
        conversation_id: target_conversation_id.clone(),
        created_at: now_iso(),
        created_at_ms: now_unix_ms(),
        source: ChatEventSource::System,
        queue_mode: request.queue_mode,
        held: false,
        messages: vec![request.message.clone()],
        activate_assistant,
        assistant_message_id: None,
        session_info: ChatSessionInfo {
            agent_id: conversation.agent_id.clone(),
        },
        runtime_context: Some(runtime_context),
        sender_info: None,
    };
    let ingress = ingress_chat_event(&request.state, event)?;
    let ingress_kind = match &ingress {
        ChatEventIngress::Direct(_) => "direct",
        ChatEventIngress::Queued { .. } => "queued",
    };
    runtime_log_info(format!(
        "[聊天] 节点 任务=引导消息入队 动作={} 入口={} 耗时={}",
        request.action,
        ingress_kind,
        started_at.elapsed().as_millis()
    ));
    trigger_chat_event_after_ingress_with_delay(
        &request.state,
        ingress,
        std::time::Duration::from_secs(1),
    );
    runtime_log_info(format!(
        "[聊天] 完成 任务=会话间投递 动作={} 耗时={}",
        request.action,
        started_at.elapsed().as_millis()
    ));
    Ok(())
}
