#[tauri::command]
async fn get_chat_snapshot(
    input: SessionSelector,
    state: State<'_, AppState>,
) -> Result<ChatSnapshot, String> {
    let app_state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        conversation_service_v2().get_chat_snapshot(&app_state, &input)
    })
    .await
    .map_err(|err| format!("读取聊天快照任务异常：{err}"))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationPreviewMessage {
    message_id: String,
    role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    speaker_agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text_preview: String,
    #[serde(default)]
    has_image: bool,
    #[serde(default)]
    has_pdf: bool,
    #[serde(default)]
    has_audio: bool,
    #[serde(default)]
    has_attachment: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnarchivedConversationSummary {
    conversation_id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary_title: Option<String>,
    updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_message_at: Option<String>,
    message_count: usize,
    body_message_count: usize,
    body_text_length: usize,
    has_assistant_reply: bool,
    unread_count: usize,
    /// 会话问题队列里待用户回答的条数；0 表示没有待定问题，界面不显示提醒。
    #[serde(default)]
    question_count: usize,
    #[serde(default)]
    automation_count: usize,
    agent_id: String,
    #[serde(default)]
    conversation_kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    child_conversation_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    child_conversations: Vec<ChildConversationSummary>,
    #[serde(default)]
    running_delegate_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fork_message_cursor: Option<String>,
    workspace_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_root_path: Option<String>,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    is_system_notification_conversation: bool,
    #[serde(default)]
    is_pinned: bool,
    #[serde(default)]
    is_draft: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pin_index: Option<usize>,    #[serde(skip_serializing_if = "Option::is_none")]
    runtime_state: Option<MainSessionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_todo: Option<String>,
    /// 该会话自己的待办列表，直接取会话运行时待办，供列表行在「正在输入」时显示当前待办。
    #[serde(default)]
    current_todos: Vec<ConversationTodoItem>,
    #[serde(default)]
    wheelchair_mode_enabled: bool,
    #[serde(default)]
    plan_mode_enabled: bool,
    /// 待用户处理的护航建议。只有用户点选项或直接发言才会清空，切换会话不清。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wheelchair_suggestion: Option<WheelchairSuggestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_push_remote_contact_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
    #[serde(default)]
    detached_window_open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    detached_window_label: Option<String>,
    state: ConversationListItemState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    preview_messages: Vec<ConversationPreviewMessage>,
    /// 章节标记列表（mark_chapter 工具写入，随概览项实时同步前端）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chapters: Vec<ConversationChapterMark>,
    /// 会话上记录的外部模型：这条会话里选过的模型，空表示这条会话没选过、用人格默认。
    ///
    /// 与人格上的 `external.model` 是两件事：人格那份只是新建会话时的默认值。
    /// 界面显示「当前用哪个模型」必须读这里，否则在会话里换完模型界面会弹回旧值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external_model: Option<String>,
    /// 会话上记录的外部思考档位，口径同 `external_model`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external_thinking_level: Option<String>,
    /// 这条会话有没有外部执行绑定记录。
    ///
    /// 用来区分「会话里显式选了外部智能体默认模型」（有绑定、模型为空）与「从没选过」
    /// （没有绑定、该回落到人格默认值）——两者都表现为模型为空，不能只看模型。
    #[serde(default)]
    external_binding_present: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChildConversationSummary {
    conversation_id: String,
    title: String,
    status: String,
    conversation_kind: String,
    parent_conversation_id: Option<String>,
    updated_at: String,
    /// 该追问会话自己的执行人格；侧边面板据此显示人格名与头像，不再回落到主会话。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    agent_id: String,
    /// 队员身份标记：在队时是它的角色（人格名），普通追问为空。
    /// 编号只在库里当主键，不随会话下发。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team_name: Option<String>,
    /// 这名队员名下此刻在办的那条议题。没有议题、或只有已完成 / 已关闭时为空。
    /// 按角色在该队看板里查，不用前端自己拿角色名去匹配议题。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_issue: Option<crate::kanban::KanbanActiveIssueSummary>,
    /// 队员此刻在不在跑：busy / idle / error。与议题状态是两个维度，不合并。
    /// 只在队员会话上有值；磁贴在名下没有在办议题时显示它。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member_state: Option<String>,
    /// 该会话当前生效模型的模型名（会话 meta 的模型配置解析而来）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model_name: Option<String>,
    /// 该会话自己的待办列表，取运行时槽里的最新值（待办已是纯内存态，不读持久化 meta）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    current_todos: Vec<ConversationTodoItem>,
    /// 磁贴直显基线：未读数、运行态、轮次错误，后端持久化，前端打开即清零。
    #[serde(default)]
    unread_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runtime_state: Option<MainSessionState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
    /// 最近两条消息的纯文本预览，供溢出标签卡片显示摘要。
    /// 复用会话 meta 里已有的 preview_messages，不额外读消息。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    preview_messages: Vec<ChildConversationPreviewMessage>,
    /// 只读子会话：远程联系人会话下没有队伍身份的子会话（秘书流水仓）。
    /// 前端据此隐藏输入框；写入侧由发送入口统一拒绝。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    read_only: bool,
}

/// 溢出标签卡片里显示的最近两条消息：角色只用来分深浅，不显示说话人头衔。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChildConversationPreviewMessage {
    role: String,
    text_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationListItemState {
    activity: String,
    runtime_state: MainSessionState,
    unread_count: usize,
    open_state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    open_viewer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_viewer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opened_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disabled_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at: Option<String>,
}

impl Default for ConversationListItemState {
    fn default() -> Self {
        Self {
            activity: "idle".to_string(),
            runtime_state: MainSessionState::Idle,
            unread_count: 0,
            open_state: "closed".to_string(),
            open_viewer_id: None,
            current_viewer_id: None,
            opened_by: None,
            disabled_reason: None,
            failed_message: None,
            completed_at: None,
        }
    }
}

const DESKTOP_CHAT_VIEWER_ID: &str = "desktop:chat";
const VSCODE_SIDEBAR_WINDOW_LABEL_PREFIX: &str = "vscode-sidebar:";
const LEGACY_IDE_CHAT_SIDEBAR_WINDOW_LABEL_PREFIX: &str = "ide-chat-sidebar-";
/// 会话概览项里每条消息的摘要字数上限，写入会话 meta 与下发概览项共用。
const CONVERSATION_PREVIEW_TEXT_CHAR_LIMIT: usize = 100;

fn chat_viewer_id_for_window_label(label: &str) -> Option<String> {
    let window_label = label.trim();
    if window_label.is_empty() {
        return None;
    }
    if window_label == "chat" || window_label == "main" {
        return Some(DESKTOP_CHAT_VIEWER_ID.to_string());
    }
    if let Some(client_id) = window_label.strip_prefix(VSCODE_SIDEBAR_WINDOW_LABEL_PREFIX) {
        let client_id = client_id.trim();
        if !client_id.is_empty() {
            return Some(format!("web:{client_id}"));
        }
    }
    if let Some(client_id) = window_label.strip_prefix(LEGACY_IDE_CHAT_SIDEBAR_WINDOW_LABEL_PREFIX) {
        let client_id = client_id.trim();
        if !client_id.is_empty() {
            return Some(format!("web:{client_id}"));
        }
    }
    Some(format!("desktop:window:{window_label}"))
}

fn opened_by_for_window_label(label: &str) -> String {
    let window_label = label.trim();
    if window_label == "chat" || window_label == "main" {
        "main".to_string()
    } else if window_label.starts_with(VSCODE_SIDEBAR_WINDOW_LABEL_PREFIX)
        || window_label.starts_with(LEGACY_IDE_CHAT_SIDEBAR_WINDOW_LABEL_PREFIX)
    {
        "vscode".to_string()
    } else {
        "main".to_string()
    }
}

fn conversation_current_todo_text(conversation: &Conversation) -> Option<String> {
    conversation
        .current_todos
        .iter()
        .find(|item| item.status.trim().eq_ignore_ascii_case("in_progress"))
        .or_else(|| {
            conversation.current_todos.iter().find(|item| {
                !item.status.trim().eq_ignore_ascii_case("completed") && !item.content.trim().is_empty()
            })
        })
        .map(|item| item.content.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn conversation_current_todo_text_from_items(
    todos: &[ConversationTodoItem],
) -> Option<String> {
    todos.iter()
        .find(|item| item.status.trim().eq_ignore_ascii_case("in_progress"))
        .or_else(|| {
            todos.iter().find(|item| {
                !item.status.trim().eq_ignore_ascii_case("completed")
                    && !item.content.trim().is_empty()
            })
        })
        .map(|item| item.content.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DelegateConversationSummary {
    conversation_id: String,
    title: String,
    updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_message_at: Option<String>,
    message_count: usize,
    agent_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    delegate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    archived_at: Option<String>,
}

fn conversation_preview_title(conversation: &Conversation) -> String {
    let text = conversation
        .messages
        .iter()
        .find(|m| {
            m.role == "user"
                && m
                    .speaker_agent_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    != Some(SYSTEM_PERSONA_ID)
        })
        .map(|m| {
            m.parts
                .iter()
                .filter_map(|p| match p {
                    MessagePart::Text { text, .. } => Some(text.trim()),
                    _ => None,
                })
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let compact = clean_text(text.trim());
    let sentence = compact
        .split(['。', '！', '？', '!', '?', ';', '；', '\n', '\r'])
        .map(str::trim)
        .find(|segment| !segment.is_empty())
        .unwrap_or("");
    let preview = if sentence.is_empty() { compact.as_str() } else { sentence };
    if preview.is_empty() {
        "无内容".to_string()
    } else {
        preview.chars().take(12).collect::<String>()
    }
}

fn build_conversation_preview_text(message: &ChatMessage) -> String {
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
    truncate_conversation_preview_text(&clean_text(text.trim()))
}

fn truncate_conversation_preview_text(text: &str) -> String {
    text.chars()
        .take(CONVERSATION_PREVIEW_TEXT_CHAR_LIMIT)
        .collect()
}

fn conversation_message_has_attachment(message: &ChatMessage) -> bool {
    message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("attachments"))
        .and_then(Value::as_array)
        .map(|items| !items.is_empty())
        .unwrap_or(false)
}

fn build_conversation_preview_messages(
    conversation: &Conversation,
    limit: usize,
) -> Vec<ConversationPreviewMessage> {
    build_preview_messages_from_chat_messages(&conversation.messages, limit)
}

fn conversation_workspace_name_fallback(path_text: &str) -> String {
    let normalized = path_text.trim().replace('\\', "/");
    normalized
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path_text.trim().to_string())
}

fn conversation_default_workspace_summary_from_fields(
    state: &AppState,
    shell_workspaces: &[ShellWorkspaceConfig],
    shell_workspace_path: Option<&str>,
) -> (String, Option<String>) {
    let fallback = shell_workspaces
        .iter()
        .find(|workspace| normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_MAIN)
        .or_else(|| shell_workspaces.first());
    if let Some(workspace) = fallback {
        let path = workspace.path.trim().to_string();
        let mut label = workspace.name.trim().to_string();
        if label.is_empty() {
            label = conversation_workspace_name_fallback(&path);
        }
        return (label, Some(path).filter(|value| !value.trim().is_empty()));
    }

    if let Some(path) = shell_workspace_path
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let normalized_path = normalize_terminal_path_for_compare(&PathBuf::from(path));
        if let Ok(workspaces) = terminal_allowed_workspaces_canonical(state) {
            if let Some(workspace) = workspaces.into_iter().find(|workspace| {
                normalize_terminal_path_for_compare(&workspace.path) == normalized_path
            }) {
                let label = workspace.name.trim();
                if !label.is_empty() {
                    return (label.to_string(), Some(path.to_string()));
                }
            }
        }
        return (
            conversation_workspace_name_fallback(path),
            Some(path.to_string()),
        );
    }

    if let Ok(workspace) = terminal_default_workspace_for_conversation_resolved(state, None) {
        let path = workspace.path.to_string_lossy().to_string();
        let mut label = workspace.name.trim().to_string();
        if label.is_empty() {
            label = conversation_workspace_name_fallback(&path);
        }
        return (label, Some(path));
    }

    (String::new(), None)
}

fn conversation_default_workspace_summary_from_meta_view(
    state: &AppState,
    conversation_meta: &ConversationMetaView,
) -> (String, Option<String>) {
    conversation_default_workspace_summary_from_fields(
        state,
        &conversation_meta.shell_workspaces,
        conversation_meta.shell_workspace_path.as_deref(),
    )
}

fn build_preview_messages_from_chat_messages(
    messages: &[ChatMessage],
    limit: usize,
) -> Vec<ConversationPreviewMessage> {
    let mut selected = messages
        .iter()
        .filter(|message| {
            matches!(
                message.role.trim().to_ascii_lowercase().as_str(),
                "user" | "assistant" | "tool"
            )
        })
        .rev()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>();
    selected.reverse();
    selected
        .into_iter()
        .map(|message| {
            let mut has_image = false;
            let mut has_pdf = false;
            let mut has_audio = false;
            for part in &message.parts {
                match part {
                    MessagePart::Image { mime, .. } => {
                        if mime.trim().eq_ignore_ascii_case("application/pdf") {
                            has_pdf = true;
                        } else {
                            has_image = true;
                        }
                    }
                    MessagePart::Audio { .. } => {
                        has_audio = true;
                    }
                    MessagePart::Attachment { mime, .. } => match message_attachment_kind(mime) {
                        "image" => has_image = true,
                        "audio" => has_audio = true,
                        "pdf" => has_pdf = true,
                        _ => {}
                    },
                    MessagePart::Text { .. } => {}
                }
            }
            ConversationPreviewMessage {
                message_id: message.id.clone(),
                role: message.role.clone(),
                speaker_agent_id: message
                    .speaker_agent_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned),
                created_at: Some(message.created_at.clone())
                    .filter(|value| !value.trim().is_empty()),
                text_preview: build_conversation_preview_text(&message),
                has_image,
                has_pdf,
                has_audio,
                has_attachment: conversation_message_has_attachment(&message),
            }
        })
        .collect()
}

fn conversation_list_open_state(
    state: &AppState,
    conversation_id: &str,
) -> (String, Option<String>, Option<String>, Option<String>) {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return ("closed".to_string(), None, None, None);
    }
    if cid == SYSTEM_NOTIFICATION_CONVERSATION_ID {
        return ("closed".to_string(), None, None, None);
    }
    if let Some(label) = detached_chat_window_for_conversation(cid) {
        let opened_by = opened_by_for_window_label(&label);
        let open_viewer_id = chat_viewer_id_for_window_label(&label);
        return ("open".to_string(), Some(opened_by), Some(label), open_viewer_id);
    }
    let opened = state
        .active_chat_view_bindings
        .lock()
        .ok()
        .and_then(|bindings| {
            bindings.values().find_map(|binding| {
                if binding.conversation_id.trim() != cid {
                    return None;
                }
                Some((
                    opened_by_for_window_label(&binding.window_label),
                    chat_viewer_id_for_window_label(&binding.window_label),
                ))
            })
        });
    if let Some((opened_by, open_viewer_id)) = opened {
        ("open".to_string(), Some(opened_by), None, open_viewer_id)
    } else {
        ("closed".to_string(), None, None, None)
    }
}

fn conversation_list_activity_mark(
    state: &AppState,
    conversation_id: &str,
) -> Option<ConversationListActivityMark> {
    state
        .conversation_list_activity_marks
        .lock()
        .ok()
        .and_then(|marks| marks.get(conversation_id.trim()).cloned())
}

fn set_conversation_list_activity_mark(
    state: &AppState,
    conversation_id: &str,
    mark: ConversationListActivityMark,
) {
    if let Ok(mut marks) = state.conversation_list_activity_marks.lock() {
        marks.insert(conversation_id.trim().to_string(), mark);
    }
}

fn clear_conversation_list_activity_mark(state: &AppState, conversation_id: &str) {
    if let Ok(mut marks) = state.conversation_list_activity_marks.lock() {
        marks.remove(conversation_id.trim());
    }
}

fn build_conversation_list_item_state(
    state: &AppState,
    conversation_id: &str,
    unread_count: usize,
    _is_system_notification_conversation: bool,
    current_viewer_id: Option<&str>,
) -> ConversationListItemState {
    let runtime_state = get_conversation_runtime_state(state, conversation_id)
        .unwrap_or(MainSessionState::Idle);
    let (open_state, opened_by, _open_label, open_viewer_id) =
        conversation_list_open_state(state, conversation_id);
    let mark = conversation_list_activity_mark(state, conversation_id);
    let activity = if runtime_state != MainSessionState::Idle {
        "busy".to_string()
    } else {
        mark.as_ref()
            .map(|item| item.activity.trim().to_string())
            .filter(|value| matches!(value.as_str(), "completed" | "failed"))
            .unwrap_or_else(|| "idle".to_string())
    };
    let disabled_reason = if runtime_state == MainSessionState::OrganizingContext {
        Some("organizing_context".to_string())
    } else {
        None
    };
    ConversationListItemState {
        activity,
        runtime_state,
        unread_count,
        open_state,
        open_viewer_id,
        current_viewer_id: current_viewer_id.map(ToOwned::to_owned),
        opened_by,
        disabled_reason,
        failed_message: mark.as_ref().and_then(|item| item.failed_message.clone()),
        completed_at: mark.and_then(|item| item.completed_at),
    }
}

fn build_unarchived_conversation_summary_from_meta_view(
    state: &AppState,
    main_conversation_id: &str,
    pinned_conversation_ids: &[String],
    conversation_meta: &ConversationMetaView,
    current_viewer_id: Option<&str>,
) -> Result<UnarchivedConversationSummary, String> {
    // 群聊会话存在，秘书子会话就必须存在：装配前先把它建/查出来。
    // `side_chat_persist_record` 会把新子会话 push 进父会话元数据，所以装列表必须用刷新后的
    // 那份 meta，不能用进来时的旧拷贝——否则本次装配照样缺秘书磁贴。
    // 建不出来就往上报，不跳过：磁贴缺失不许被静默吞掉。
    let ensured_meta = remote_im_group_contact_by_conversation(state, conversation_meta)?
        .map(|contact| -> Result<ConversationMetaView, String> {
            remote_im_resolve_or_create_secretary_conversation(
                state,
                conversation_meta.id.trim(),
                &contact,
            )?;
            conversation_service_v2().get_conversation_meta(state, conversation_meta.id.trim())
        })
        .transpose()?;
    let conversation_meta = ensured_meta.as_ref().unwrap_or(conversation_meta);
    // 单条路径：本次只构建一个概览，复用会话与现开等价，直接给一个临时会话即可。
    let mut kanban = crate::kanban::KanbanSession::new();
    build_unarchived_conversation_summary_with_kanban(
        state,
        main_conversation_id,
        pinned_conversation_ids,
        conversation_meta,
        current_viewer_id,
        &mut kanban,
        &LiveExternalBindings::load(state),
    )
}

/// 整批概览项共用的一份「人格当前生效的外部绑定」索引。
///
/// `state_read_agents_cached` 命中缓存时也不做零 IO：每次都要对 `agents/` 与
/// `external_agents/` 各算一次目录 mtime（`fs::metadata` + `read_dir` + 每个文件
/// `entry.metadata()`），再把整份 `Vec<AgentProfile>` 克隆出来。逐会话、逐子会话各调一次
/// 会把它放大成 N 次磁盘扫描——与同函数里看板「整批共用一个会话」的约定正好相反。
/// 这里整批只取一次，按 agent_id 建索引。
struct LiveExternalBindings {
    by_agent_id: std::collections::HashMap<String, ExternalAgentBinding>,
}

impl LiveExternalBindings {
    fn load(state: &AppState) -> Self {
        let mut by_agent_id = std::collections::HashMap::new();
        if let Ok(agents) = state_read_agents_cached(state) {
            for agent in agents {
                let Some(spec) = agent.external.as_ref() else {
                    continue;
                };
                let agent_id = agent.id.trim();
                if agent_id.is_empty() {
                    continue;
                }
                by_agent_id.insert(agent_id.to_string(), binding_from_spec(spec));
            }
        }
        Self { by_agent_id }
    }

    /// 该人格当前生效的外部执行绑定；人格不是外部智能体、或查不到时返回 `None`。
    ///
    /// 概览项下发会话记录的模型前要拿它做身份校验：人格换了程序，会话里的旧绑定就作废，
    /// 与执行侧 `read_conversation_external_binding` 同一套判据。
    fn for_agent(&self, agent_id: &str) -> Option<&ExternalAgentBinding> {
        let agent_id = agent_id.trim();
        if agent_id.is_empty() {
            return None;
        }
        self.by_agent_id.get(agent_id)
    }
}

/// 装配一条会话的子会话列表：可见性判据、队伍身份、只读标记都只在这一处定义。
///
/// 前台概览（`build_unarchived_conversation_summary_with_kanban`）与远程联系人会话列表
/// （`list_remote_im_contact_conversations`）共用这一份，禁止另写一套。
/// 远程联系人会话下的秘书流水仓按普通子会话下发，由 `read_only` 标记只读；
/// 可见性只看类型与归档状态。
pub(crate) fn build_child_conversation_summaries(
    state: &AppState,
    conversation_meta: &ConversationMetaView,
    kanban: &mut crate::kanban::KanbanSession,
) -> Vec<ChildConversationSummary> {
    let app_config = state_read_config_cached(state).ok();
    conversation_meta
        .child_conversation_ids
        .iter()
        .filter_map(|child_id| conversation_service_v2().get_conversation_meta(state, child_id).ok())
        .filter(|child| {
            child.conversation_kind.trim() == CONVERSATION_KIND_SIDE_CHAT
                && child.status.trim() != "archived"
        })
        .map(|child| {
            let membership = child.team.membership.as_ref();
            // 队员显示名以队长名册那条为准（外部智能体一律「名字 #N」，内置人格裸名）；
            // 名册里翻不到时退回队员会话自己的身份名（去历史编号前缀）。
            let team_name = membership.map(|entry| {
                conversation_meta
                    .team
                    .members
                    .iter()
                    .find(|member| member.number == entry.number)
                    .map(|member| team_member_display_name(member))
                    .unwrap_or_else(|| strip_legacy_member_number_prefix(&entry.name))
            });
            // 队员身上本来就带着名册编号，按编号直接比对即可，
            // 不必为每名队员各读一次队长会话去把名字换成编号。
            let active_issue = membership.and_then(|entry| {
                let leader = entry.leader_conversation_id.trim();
                if leader.is_empty() {
                    return None;
                }
                kanban.active_issue_for_member(state, leader, entry.number)
            });
            // 复用队伍工具那侧的判定（运行态 + 待处理队列 + 活动标记），
            // 不在概览项里重写一套「忙不忙」的规则。
            let member_state = membership.map(|_| team_member_state(state, &child.id).0);
            let read_only = conversation_meta.conversation_kind.trim()
                == CONVERSATION_KIND_REMOTE_IM_CONTACT
                && membership.is_none();
            let model_name = app_config.as_ref().and_then(|config| {
                let api_id = resolve_effective_conversation_model(state, config, &child.id)?;
                let api = config
                    .api_configs
                    .iter()
                    .find(|api| api.id.trim() == api_id.trim())?;
                let model = api.model.trim();
                (!model.is_empty()).then(|| model.to_string())
            });
            // 待办已改为纯内存态，持久化 meta 里的 current_todos 不再更新；
            // 子会话 / 队员磁贴必须读运行时槽，否则一直显示旧清单。
            let current_todos =
                get_conversation_runtime_todos(state, &child.id).unwrap_or_default();
            ChildConversationSummary {
                conversation_id: child.id.clone(),
                title: child.title.clone(),
                status: child.status.clone(),
                conversation_kind: child.conversation_kind.clone(),
                parent_conversation_id: child.parent_conversation_id.clone(),
                updated_at: child.updated_at.clone(),
                agent_id: child.agent_id.clone(),
                team_name,
                active_issue,
                member_state,
                model_name,
                current_todos,
                unread_count: child.unread_count,
                runtime_state: unarchived_conversation_runtime_state(state, &child.id),
                last_error: child.last_error.clone(),
                preview_messages: child
                    .preview_messages
                    .iter()
                    .map(|item| ChildConversationPreviewMessage {
                        role: item.role.trim().to_string(),
                        text_preview: item.text_preview.trim().to_string(),
                    })
                    .collect(),
                read_only,
            }
        })
        .collect()
}

fn conversation_running_delegate_count(
    state: &AppState,
    conversation_id: &str,
    children: &[ChildConversationSummary],
) -> usize {
    let Ok(threads) = state.delegate_runtime_threads.lock() else {
        return 0;
    };
    threads.values().filter(|thread| {
        thread.root_conversation_id == conversation_id
            || children.iter().any(|child| child.conversation_id == thread.root_conversation_id)
    }).count()
}

/// 构建概览项。看板读取走调用方传进来的会话，批量路径据此在整批里同一块板只读一次；
/// 人格外部绑定同理走 `live_bindings`，整批只扫一次目录。
fn build_unarchived_conversation_summary_with_kanban(
    state: &AppState,
    main_conversation_id: &str,
    pinned_conversation_ids: &[String],
    conversation_meta: &ConversationMetaView,
    current_viewer_id: Option<&str>,
    kanban: &mut crate::kanban::KanbanSession,
    live_bindings: &LiveExternalBindings,
) -> Result<UnarchivedConversationSummary, String> {
    // 秘书创建时持锁推送父会话，广播装配只读已有元数据，不能再次获取联系人锁。
    let conversation_id = conversation_meta.id.trim();
    let question_count = conversation_meta.questions.len();
    let is_system_notification_conversation = conversation_id == main_conversation_id
        || conversation_meta.id.trim() == SYSTEM_NOTIFICATION_CONVERSATION_ID
        || conversation_meta.conversation_kind.trim() == CONVERSATION_KIND_SYSTEM_NOTIFICATION;
    let pin_index = pinned_conversation_ids
        .iter()
        .position(|item| item.trim() == conversation_id);
    let detached_window_label = if is_system_notification_conversation {
        None
    } else {
        detached_chat_window_for_conversation(conversation_id)
    };
    let unread_count = if conversation_meta.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT
    {
        0
    } else {
        conversation_meta.unread_count
    };
    let item_state = build_conversation_list_item_state(
        state,
        conversation_id,
        unread_count,
        is_system_notification_conversation,
        current_viewer_id,
    );
    let (workspace_label, workspace_root_path) =
        conversation_default_workspace_summary_from_meta_view(state, conversation_meta);
    // 会话记录的外部模型只有在「人格当前还指向同一个外部智能体」时才作数：
    // 人格换了程序，旧绑定就不该继续对外显摆那个模型（执行侧也是这么判的，
    // 见 `read_conversation_external_binding`）。两边口径不齐会让显示与执行再次错位。
    let live_external_binding = live_bindings.for_agent(&conversation_meta.agent_id);
    let trusted_external_binding = conversation_meta.external_agent.as_ref().filter(|stored| {
        live_external_binding.is_some_and(|fresh| same_external_cli_identity(stored, fresh))
    });
    // 列表与 id 列表必须同一判据：子会话由 `build_child_conversation_summaries` 统一装配，
    // id 列表直接取自同一份结果，不另写一套可见性过滤。
    let child_conversations = build_child_conversation_summaries(state, conversation_meta, kanban);
    let child_conversation_ids = child_conversations
        .iter()
        .map(|child| child.conversation_id.clone())
        .collect::<Vec<_>>();
    let runtime_todos = get_conversation_runtime_todos(state, conversation_id).unwrap_or_default();
    Ok(UnarchivedConversationSummary {
        conversation_id: conversation_meta.id.clone(),
        title: conversation_meta.title.clone(),
        summary_title: conversation_meta.latest_summary_title.clone(),
        updated_at: conversation_meta.updated_at.clone(),
        last_message_at: conversation_meta.last_message_at.clone(),
        message_count: conversation_meta.message_count,
        body_message_count: conversation_meta.body_message_count,
        body_text_length: conversation_meta.body_text_length,
        has_assistant_reply: conversation_meta.has_assistant_reply,
        unread_count,
        question_count,
        automation_count: conversation_automation_count(conversation_id)?,
        agent_id: conversation_meta.agent_id.clone(),
        conversation_kind: conversation_meta.conversation_kind.clone(),
        running_delegate_count: conversation_running_delegate_count(
            state, &conversation_meta.id, &child_conversations,
        ),
        child_conversation_ids,
        child_conversations,
        parent_conversation_id: conversation_meta
            .parent_conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
        fork_message_cursor: conversation_meta
            .fork_message_cursor
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
        workspace_label,
        workspace_root_path,
        is_active: conversation_meta.status.trim() == "active",
        is_system_notification_conversation,
        is_pinned: is_system_notification_conversation || pin_index.is_some(),
        is_draft: conversation_meta.is_draft,
        pin_index,
        runtime_state: unarchived_conversation_runtime_state(state, &conversation_meta.id),
        current_todo: conversation_current_todo_text_from_items(&runtime_todos),
        current_todos: runtime_todos,
        wheelchair_mode_enabled: get_conversation_wheelchair_mode_enabled(state, conversation_id).unwrap_or(false),
        plan_mode_enabled: get_conversation_plan_mode_enabled(state, conversation_id).unwrap_or(false),
        wheelchair_suggestion: get_conversation_wheelchair_suggestion(state, conversation_id)
            .unwrap_or(None),
        auto_push_remote_contact_id: conversation_meta.auto_push_remote_contact_id.clone(),
        last_error: conversation_meta.last_error.clone(),
        detached_window_open: detached_window_label.is_some(),
        detached_window_label,
        state: item_state,
        preview_messages: conversation_meta
            .preview_messages
            .iter()
            .map(|message| ConversationPreviewMessage {
                message_id: message.message_id.clone(),
                role: message.role.clone(),
                speaker_agent_id: message.speaker_agent_id.clone(),
                created_at: message.created_at.clone(),
                text_preview: message.text_preview.clone(),
                has_image: message.has_image,
                has_pdf: message.has_pdf,
                has_audio: message.has_audio,
                has_attachment: message.has_attachment,
            })
            .collect(),
        chapters: conversation_meta.chapters.clone(),
        // 模型与档位读会话上那份：人格上的 `external.model` 只是新建会话时的默认值，
        // 会话里选过以后这两项就以会话为准（与 `read_conversation_external_binding` 同一口径）。
        external_model: trusted_external_binding.and_then(|binding| binding.model.clone()),
        external_thinking_level: trusted_external_binding
            .and_then(|binding| binding.thinking_level.clone()),
        external_binding_present: trusted_external_binding.is_some(),
        ..Default::default()
    })
}

fn conversation_body_text_length(conversation: &Conversation) -> usize {
    conversation
        .messages
        .iter()
        .filter(|message| {
            matches!(
                message.role.trim().to_ascii_lowercase().as_str(),
                "user" | "assistant"
            )
        })
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.trim()),
            _ => None,
        })
        .map(|text| text.chars().count())
        .sum()
}

fn conversation_body_message_count(conversation: &Conversation) -> usize {
    conversation
        .messages
        .iter()
        .filter(|message| {
            matches!(
                message.role.trim().to_ascii_lowercase().as_str(),
                "user" | "assistant"
            )
        })
        .count()
}

fn unarchived_conversation_sort_key(summary: &UnarchivedConversationSummary) -> (&str, &str) {
    (
        summary
            .last_message_at
            .as_deref()
            .unwrap_or(summary.updated_at.as_str()),
        summary.updated_at.as_str(),
    )
}

fn sort_unarchived_conversation_summaries(
    summaries: Vec<UnarchivedConversationSummary>,
) -> Vec<UnarchivedConversationSummary> {
    let mut ordered = summaries;
    ordered.sort_by(|a, b| {
        if a.is_system_notification_conversation != b.is_system_notification_conversation {
            return b
                .is_system_notification_conversation
                .cmp(&a.is_system_notification_conversation);
        }
        if a.is_pinned != b.is_pinned {
            return b.is_pinned.cmp(&a.is_pinned);
        }
        if a.is_pinned && b.is_pinned {
            let a_index = a.pin_index.unwrap_or(usize::MAX);
            let b_index = b.pin_index.unwrap_or(usize::MAX);
            return a_index
                .cmp(&b_index)
                .then_with(|| a.conversation_id.cmp(&b.conversation_id));
        }
        let (a_primary, a_secondary) = unarchived_conversation_sort_key(a);
        let (b_primary, b_secondary) = unarchived_conversation_sort_key(b);
        b_primary
            .cmp(a_primary)
            .then_with(|| b_secondary.cmp(a_secondary))
            .then_with(|| a.conversation_id.cmp(&b.conversation_id))
    });
    ordered
}

fn delegate_conversation_summary_from_runtime_thread(
    thread: &DelegateRuntimeThread,
) -> DelegateConversationSummary {
    let last_message_at = thread
        .conversation
        .messages
        .last()
        .map(|m| m.created_at.clone());
    DelegateConversationSummary {
        conversation_id: thread.delegate_id.clone(),
        title: if thread.title.trim().is_empty() {
            conversation_preview_title(&thread.conversation)
        } else {
            thread.title.clone()
        },
        updated_at: thread.conversation.updated_at.clone(),
        last_message_at,
        message_count: thread.conversation.messages.len(),
        agent_id: thread.target_agent_id.clone(),
        delegate_id: Some(thread.delegate_id.clone()),
        root_conversation_id: Some(thread.root_conversation_id.clone()),
        archived_at: thread.archived_at.clone(),
    }
}

fn unarchived_conversation_runtime_state(
    state: &AppState,
    conversation_id: &str,
) -> Option<MainSessionState> {
    match get_conversation_runtime_state(state, conversation_id) {
        Ok(MainSessionState::Idle) => None,
        Ok(value) => Some(value),
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 读取运行态失败 任务=unarchived_runtime_state 错误={}",
                err
            ));
            None
        }
    }
}

fn ensure_unarchived_conversation_not_organizing(
    state: &AppState,
    conversation_id: &str,
) -> Result<(), String> {
    if get_conversation_runtime_state(state, conversation_id)? == MainSessionState::OrganizingContext {
        return Err("当前会话正在后台归档或整理上下文，暂时不能切换。".to_string());
    }
    Ok(())
}

#[tauri::command]
async fn list_unarchived_conversations(
    state: State<'_, AppState>,
) -> Result<Vec<UnarchivedConversationSummary>, String> {
    let app_state = state.inner().clone();
    tokio::task::spawn_blocking(move || list_unarchived_conversations_blocking(&app_state))
        .await
        .map_err(|err| format!("读取未归档会话列表任务异常：{err}"))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListUnarchivedConversationsChangedSinceInput {
    #[serde(default)]
    since: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListUnarchivedConversationsChangedSinceOutput {
    changed: Vec<UnarchivedConversationSummary>,
    #[serde(default)]
    deleted_ids: Vec<String>,
    server_time: String,
}

#[derive(Debug, Default)]
struct OverviewBroadcastWatermarkState {
    conversation_times: std::collections::HashMap<String, String>,
    removed_times: std::collections::HashMap<String, String>,
    known_ids: std::collections::HashSet<String>,
    known_ids_initialized: bool,
    last_server_time: String,
}

static OVERVIEW_BROADCAST_WATERMARK_STATE: OnceLock<Mutex<OverviewBroadcastWatermarkState>> =
    OnceLock::new();

fn overview_broadcast_watermark_state() -> &'static Mutex<OverviewBroadcastWatermarkState> {
    OVERVIEW_BROADCAST_WATERMARK_STATE
        .get_or_init(|| Mutex::new(OverviewBroadcastWatermarkState::default()))
}

fn overview_next_server_time_locked(state: &mut OverviewBroadcastWatermarkState) -> String {
    let now = now_iso();
    let next = if state.last_server_time.trim().is_empty() || now > state.last_server_time {
        now
    } else {
        parse_iso(&state.last_server_time)
            .and_then(|value| value.checked_add(time::Duration::seconds(1)))
            .and_then(|value| value.format(&Rfc3339).ok())
            .unwrap_or(now)
    };
    state.last_server_time = next.clone();
    next
}

fn overview_reserve_server_time() -> String {
    match overview_broadcast_watermark_state().lock() {
        Ok(mut guard) => overview_next_server_time_locked(&mut guard),
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=生成服务端水位 错误={}",
                err
            ));
            now_iso()
        }
    }
}

fn overview_remember_full_list_at(summaries: &[UnarchivedConversationSummary], server_time: &str) {
    let ids = summaries
        .iter()
        .map(|item| item.conversation_id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<std::collections::HashSet<_>>();
    match overview_broadcast_watermark_state().lock() {
        Ok(mut guard) => {
            guard.known_ids = ids;
            guard.known_ids_initialized = true;
            guard
                .conversation_times
                .retain(|_, changed_at| changed_at.as_str() > server_time);
            guard
                .removed_times
                .retain(|_, removed_at| removed_at.as_str() > server_time);
        }
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=记录全量基线 错误={}",
                err
            ));
        }
    }
}

fn overview_register_item_watermark(conversation_id: &str) -> String {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return overview_reserve_server_time();
    }
    match overview_broadcast_watermark_state().lock() {
        Ok(mut guard) => {
            let server_time = overview_next_server_time_locked(&mut guard);
            guard
                .conversation_times
                .insert(cid.to_string(), server_time.clone());
            guard.removed_times.remove(cid);
            guard.known_ids.insert(cid.to_string());
            guard.known_ids_initialized = true;
            server_time
        }
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=记录单项广播 错误={}",
                err
            ));
            now_iso()
        }
    }
}

fn overview_register_item_broadcast(
    state: &AppState,
    payload: &UnarchivedConversationOverviewItemUpdatedPayload,
) {
    let conversation_id = payload.conversation.conversation_id.trim();
    let server_time = overview_register_item_watermark(conversation_id);
    let emitted_payload = UnarchivedConversationOverviewItemUpdatedPayload {
        conversation: payload.conversation.clone(),
        server_time,
    };
    ide_chat_broadcast_notification(
        "conversation.overviewItemUpdated",
        serde_json::json!(&emitted_payload),
    );
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=推送单会话概览 阶段=获取app_handle 错误={}",
                err
            ));
            None
        }
    };
    let Some(app_handle) = app_handle else {
        runtime_log_debug(format!(
            "[聊天] 跳过 任务=推送单会话概览 原因=app_handle_missing"
        ));
        return;
    };
    // 单会话概览：对话页列表 + 归档页未归档列表都要刷
    window_event_routing::emit_to_audience(&app_handle, "easy-call:conversation-overview-item-updated", &emitted_payload);
}

fn overview_register_missing_item(conversation_id: &str) {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return;
    }
    match overview_broadcast_watermark_state().lock() {
        Ok(mut guard) => {
            if !guard.known_ids.contains(cid) && !guard.conversation_times.contains_key(cid) {
                return;
            }
            let server_time = overview_next_server_time_locked(&mut guard);
            guard.conversation_times.remove(cid);
            guard.removed_times.insert(cid.to_string(), server_time);
            guard.known_ids.remove(cid);
            guard.known_ids_initialized = true;
        }
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=记录单项移除 错误={}",
                err
            ));
        }
    }
}

fn overview_register_full_broadcast(
    summaries: &[UnarchivedConversationSummary],
) -> String {
    let current_ids = summaries
        .iter()
        .map(|item| item.conversation_id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<std::collections::HashSet<_>>();
    match overview_broadcast_watermark_state().lock() {
        Ok(mut guard) => {
            let server_time = overview_next_server_time_locked(&mut guard);
            let removed_ids = if guard.known_ids_initialized {
                guard
                    .known_ids
                    .difference(&current_ids)
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            for id in &current_ids {
                guard
                    .conversation_times
                    .insert(id.clone(), server_time.clone());
                guard.removed_times.remove(id);
            }
            for id in removed_ids {
                guard.conversation_times.remove(&id);
                guard.removed_times.insert(id, server_time.clone());
            }
            guard.known_ids = current_ids;
            guard.known_ids_initialized = true;
            server_time
        }
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=记录全量广播 错误={}",
                err
            ));
            now_iso()
        }
    }
}

fn overview_watermark_changes_since(
    since: &str,
) -> (Vec<String>, Vec<String>, String) {
    match overview_broadcast_watermark_state().lock() {
        Ok(guard) => {
            let changed_ids = guard
                .conversation_times
                .iter()
                .filter(|(_, changed_at)| changed_at.trim() > since)
                .map(|(conversation_id, _)| conversation_id.clone())
                .collect::<Vec<_>>();
            let deleted_ids = guard
                .removed_times
                .iter()
                .filter(|(_, removed_at)| removed_at.trim() > since)
                .map(|(conversation_id, _)| conversation_id.clone())
                .collect::<Vec<_>>();
            let server_time = guard.last_server_time.trim().to_string();
            (changed_ids, deleted_ids, server_time)
        }
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=读取差量水位 起始={} 错误={}",
                since, err
            ));
            (Vec::new(), Vec::new(), now_iso())
        }
    }
}

fn overview_updated_payload_with_server_time(
    payload: &UnarchivedConversationOverviewUpdatedPayload,
    server_time: &str,
) -> serde_json::Value {
    let mut value = serde_json::json!(payload);
    if let serde_json::Value::Object(ref mut object) = value {
        object.insert(
            "serverTime".to_string(),
            serde_json::Value::String(server_time.to_string()),
        );
    }
    value
}

#[tauri::command]
async fn list_unarchived_conversations_changed_since(
    input: ListUnarchivedConversationsChangedSinceInput,
    state: State<'_, AppState>,
) -> Result<ListUnarchivedConversationsChangedSinceOutput, String> {
    let app_state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        list_unarchived_conversations_changed_since_blocking(&app_state, &input)
    })
    .await
    .map_err(|err| format!("读取未归档会话列表差量任务异常：{err}"))?
}

fn list_unarchived_conversations_changed_since_blocking(
    state: &AppState,
    input: &ListUnarchivedConversationsChangedSinceInput,
) -> Result<ListUnarchivedConversationsChangedSinceOutput, String> {
    let since = input
        .since
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    if since.is_empty() {
        let server_time = overview_reserve_server_time();
        let changed = list_unarchived_conversations_blocking(state)?;
        overview_remember_full_list_at(&changed, &server_time);
        return Ok(ListUnarchivedConversationsChangedSinceOutput {
            changed,
            deleted_ids: Vec::new(),
            server_time,
        });
    }

    let (changed_ids, mut deleted_ids, server_time) = overview_watermark_changes_since(since);
    // 差量查询不再全量枚举全部会话：按 changed_ids 直读单条 summary（O(k)，k=实际变更数）。
    // 整批一次读：k 条变更只取一次会话锁，问题库与看板库各开一次，不再按条重复开库。
    // 直读不到说明该会话已消失（可能未走 register_missing_item 的路径），追加进 deleted_ids 兜底。
    let batch_ids = changed_ids
        .iter()
        .map(|conversation_id| conversation_id.trim().to_string())
        .filter(|conversation_id| !conversation_id.is_empty())
        .collect::<Vec<_>>();
    let mut changed = Vec::new();
    if batch_ids.is_empty() {
        // 没有任何变更时不去会话锁上白排一次队。
        deleted_ids.sort();
        deleted_ids.dedup();
        return Ok(ListUnarchivedConversationsChangedSinceOutput {
            changed,
            deleted_ids,
            server_time,
        });
    }
    match conversation_service_v2().read_unarchived_conversation_summaries(state, &batch_ids) {
        Ok(summaries) => {
            for (conversation_id, summary) in batch_ids.iter().zip(summaries) {
                match summary {
                    Some(summary) => changed.push(summary),
                    None => {
                        if !deleted_ids.iter().any(|deleted_id| deleted_id == conversation_id) {
                            deleted_ids.push(conversation_id.to_string());
                        }
                    }
                }
            }
        }
        Err(err) => {
            // 读取失败不等于删除：保留 watermark 中的这些 id，下次差量查询自然重试；
            // 误判为删除会污染前端列表，把仍存在的会话从客户端移除。
            runtime_log_warn(format!(
                "[聊天] 跳过 任务=按 id 直读差量概览 数量={} 错误={}",
                batch_ids.len(),
                err
            ));
        }
    }
    deleted_ids.sort();
    deleted_ids.dedup();
    Ok(ListUnarchivedConversationsChangedSinceOutput {
        changed,
        deleted_ids,
        server_time,
    })
}

fn list_unarchived_conversations_blocking(
    state: &AppState,
) -> Result<Vec<UnarchivedConversationSummary>, String> {
    let summaries = conversation_service_v2()
        .list_unarchived_conversation_summaries(state)?
        .summaries;
    if !summaries.is_empty() {
        return Ok(summaries);
    }

    runtime_log_info("[聊天] 开始 任务=确保默认未归档会话 触发条件=未归档会话列表为空".to_string());
    let create_input = CreateUnarchivedConversationInput {
        api_config_id: None,
        agent_id: Some(state_service_get_assistant_agent_id(state)?),
        title: None,
        copy_source_conversation_id: None,
        shell_workspaces: None,
        shell_work_mode: None,        shell_work_branch: None,
        shell_autonomous_mode: None,
        is_draft: None, conversation_kind: None,
    };
    let result = conversation_service_v2().create_conversation(state, &create_input)?;
    let _ = emit_unarchived_conversation_overview_item_updated_from_state(
        state,
        &result.conversation_id,
    );
    runtime_log_debug(format!(
        "[聊天] 完成 任务=确保默认未归档会话 概览数={}",
        result.overview_payload.unarchived_conversations.len()
    ));
    Ok(result.overview_payload.unarchived_conversations)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetActiveUnarchivedConversationInput {
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetActiveUnarchivedConversationOutput {
    conversation_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwitchActiveConversationSnapshotInput {
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundConversationLightSnapshotInput {
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    resume_projection: bool,
    #[serde(default)]
    mark_read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwitchActiveConversationSnapshotOutput {
    conversation_id: String,
    messages: Vec<ChatMessage>,
    has_more_history: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime_state: Option<MainSessionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_todo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    current_todos: Vec<ConversationTodoItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preferred_api_config_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_goal: Option<ConversationGoalState>,
    /// 整份会话 meta：题目条目、todo、goal、短 ID 全在里面。
    /// 切换会话是「一次到位」，不再让前端另发一次 question_list 去补题目。
    conversation_meta: ConversationMetaView,
    unarchived_conversations: Vec<UnarchivedConversationSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundConversationLightSnapshotOutput {
    conversation_id: String,
    messages: Vec<ChatMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_message_id: Option<String>,
    has_more_history: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime_state: Option<MainSessionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_todo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    current_todos: Vec<ConversationTodoItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preferred_api_config_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_goal: Option<ConversationGoalState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation: Option<UnarchivedConversationSummary>,
    /// 整份会话 meta：题目条目、todo、goal、短 ID 全在里面，切会话一次到位。
    conversation_meta: ConversationMetaView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stream_cache: Option<ConversationStreamRuntimeCacheSnapshot>,
    #[serde(default)]
    should_bind_stream: bool,
    #[serde(default)]
    resume_projection_authoritative: bool,
}

#[derive(Debug, Clone)]
struct ForegroundConversationSnapshotCore {
    conversation_id: String,
    messages: Vec<ChatMessage>,
    last_message_id: Option<String>,
    has_more_history: bool,
    runtime_state: Option<MainSessionState>,
    current_todo: Option<String>,
    current_todos: Vec<ConversationTodoItem>,
    preferred_api_config_id: Option<String>,
    active_goal: Option<ConversationGoalState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundConversationFreshnessInput {
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundConversationFreshnessOutput {
    conversation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}

const DEFAULT_FOREGROUND_SNAPSHOT_RECENT_LIMIT: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationPlanModeInput {
    conversation_id: String,
    plan_mode_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationPlanModeOutput {
    conversation_id: String,
    plan_mode_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetDraftTeamMembersInput {
    conversation_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamRecruitConversationInput {
    conversation_id: String,
    agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamRecruitConversationOutput {
    conversation_id: String,
    parent_conversation_id: String,
    /// 队员的角色（人格名）。
    role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationWheelchairModeInput {
    conversation_id: String,
    wheelchair_mode_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationWheelchairModeOutput {
    conversation_id: String,
    wheelchair_mode_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationPreferredModelInput {
    conversation_id: String,
    #[serde(default)]
    preferred_api_config_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationPreferredModelOutput {
    conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    preferred_api_config_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationAutoPushRemoteContactInput {
    conversation_id: String,
    #[serde(default)]
    remote_contact_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConversationAutoPushRemoteContactOutput {
    conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_contact_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnarchivedConversationOverviewUpdatedPayload {
    unarchived_conversations: Vec<UnarchivedConversationSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preferred_conversation_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnarchivedConversationOverviewItemUpdatedPayload {
    conversation: UnarchivedConversationSummary,
    server_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationTodosUpdatedPayload {
    conversation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_todo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    current_todos: Vec<ConversationTodoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationPinUpdatedPayload {
    conversation_id: String,
    is_pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pin_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationRuntimeStateUpdatedPayload {
    conversation_id: String,
    runtime_state: MainSessionState,
}

fn emit_unarchived_conversation_overview_updated_payload(
    state: &AppState,
    payload: &UnarchivedConversationOverviewUpdatedPayload,
) {
    let server_time = overview_register_full_broadcast(&payload.unarchived_conversations);
    let event_payload = overview_updated_payload_with_server_time(payload, &server_time);
    ide_chat_broadcast_notification("conversation.overviewUpdated", event_payload.clone());
    let started_at = std::time::Instant::now();
    runtime_log_debug(format!(
        "[聊天] 开始 任务=推送未归档会话概览 会话数={} 服务端时间={}",
        payload.unarchived_conversations.len(),
        server_time
    ));
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(err) => {
            runtime_log_error(format!("[聊天] 失败 任务=推送未归档会话概览 阶段=获取app_handle 错误={}", err));
            None
        }
    };
    let Some(app_handle) = app_handle else {
        runtime_log_debug("[聊天] 跳过 任务=推送未归档会话概览 原因=app_handle_missing".to_string());
        return;
    };
    // 会话概览：对话页列表 + 归档页未归档列表都要刷
    let outcome = window_event_routing::emit_to_audience(
        &app_handle,
        CHAT_CONVERSATION_OVERVIEW_UPDATED_EVENT,
        &event_payload,
    );
    // 定向投递后「目标窗口都没建」是常态，只记 debug；但没送到就不能打「完成」。
    if outcome == window_event_routing::RouteOutcome::Undelivered {
        runtime_log_debug(format!(
            "[聊天] 跳过 任务=推送未归档会话概览 事件={} 原因=目标窗口均未就绪 耗时={}",
            CHAT_CONVERSATION_OVERVIEW_UPDATED_EVENT,
            started_at.elapsed().as_millis()
        ));
        return;
    }
    runtime_log_debug(format!(
        "[聊天] 完成 任务=推送未归档会话概览 事件={} 会话数={} 服务端时间={} 耗时={}",
        CHAT_CONVERSATION_OVERVIEW_UPDATED_EVENT,
        payload.unarchived_conversations.len(),
        server_time,
        started_at.elapsed().as_millis()
    ));
}

fn emit_unarchived_conversation_overview_item_updated_payload(
    state: &AppState,
    payload: &UnarchivedConversationOverviewItemUpdatedPayload,
) {
    overview_register_item_broadcast(state, payload);
}

/// 追问 / 队员会话（side_chat）挂在前台会话的概览项里，沿父链向上找到
/// 真正出现在「未归档会话列表」的那条会话（正常就是它的父会话）。
/// 带环保护：脏数据里父链打结时返回 `None`，宁可这次不广播也不死循环。
fn side_chat_overview_owner_conversation_id(
    state: &AppState,
    conversation: &UnarchivedConversationSummary,
) -> Result<Option<String>, String> {
    let mut visited = std::collections::HashSet::<String>::new();
    visited.insert(conversation.conversation_id.trim().to_string());
    let mut parent_id = conversation
        .parent_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    while let Some(candidate) = parent_id {
        if !visited.insert(candidate.clone()) {
            return Ok(None);
        }
        let meta = conversation_service_v2().get_conversation_meta(state, &candidate)?;
        if meta.conversation_kind.trim() != CONVERSATION_KIND_SIDE_CHAT {
            return Ok(Some(candidate));
        }
        parent_id = meta
            .parent_conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
    }
    Ok(None)
}

fn emit_unarchived_conversation_overview_item_updated_from_state(
    state: &AppState,
    conversation_id: &str,
) -> Result<bool, String> {
    let Some(conversation) = conversation_service_v2()
        .read_overview_broadcast_item(state, conversation_id)?
    else {
        overview_register_missing_item(conversation_id);
        return Ok(false);
    };
    // 追问会话（side_chat）只出现在侧边追问视图，不参与前台会话列表：
    // 不能把它自己当概览项广播，否则前端 applyConversationOverviewItemUpdated
    // 会无条件 push 进「最近会话」列表。但侧会话与队员磁贴的待办 / 状态读的正是
    // 父会话概览项里的 childConversations，所以改发父会话概览项：前端按同一
    // conversationId 原位替换，不会往列表里新增条目。
    if conversation.conversation_kind.trim() == CONVERSATION_KIND_SIDE_CHAT {
        let Some(owner_id) = side_chat_overview_owner_conversation_id(state, &conversation)? else {
            return Ok(true);
        };
        let Some(owner) = conversation_service_v2()
            .read_overview_broadcast_item(state, &owner_id)?
        else {
            return Ok(true);
        };
        emit_unarchived_conversation_overview_item_updated_payload(
            state,
            &UnarchivedConversationOverviewItemUpdatedPayload {
                conversation: owner,
                server_time: String::new(),
            },
        );
        return Ok(true);
    }
    emit_unarchived_conversation_overview_item_updated_payload(
        state,
        &UnarchivedConversationOverviewItemUpdatedPayload {
            conversation,
            server_time: String::new(),
        },
    );
    Ok(true)
}

fn emit_conversation_todos_updated_payload(
    state: &AppState,
    payload: &ConversationTodosUpdatedPayload,
) {
    ide_chat_broadcast_notification("conversation.todosUpdated", serde_json::json!(payload));
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(err) => {
            runtime_log_error(format!("[系统] 获取 app_handle 失败：锁已损坏 错误={}", err));
            None
        }
    };
    let Some(app_handle) = app_handle else {
        runtime_log_debug(format!("[系统] 推送跳过：无法获取 app_handle"));
        return;
    };
    // 只被对话页消费，定向投递避免唤醒隐藏窗口
    window_event_routing::emit_to_audience(&app_handle, "easy-call:conversation-todos-updated", payload);
}

fn emit_conversation_pin_updated_payload(
    state: &AppState,
    payload: &ConversationPinUpdatedPayload,
) {
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(err) => {
            runtime_log_error(format!("[聊天] 获取 app_handle 失败：锁已损坏 错误={}", err));
            None
        }
    };
    let Some(app_handle) = app_handle else {
        runtime_log_debug(format!("[聊天] 推送跳过：无法获取 app_handle"));
        return;
    };
    // 只被对话页消费，定向投递避免唤醒隐藏窗口
    window_event_routing::emit_to_audience(&app_handle, "easy-call:conversation-pin-updated", payload);
}

fn emit_conversation_runtime_state_updated_payload(
    state: &AppState,
    payload: &ConversationRuntimeStateUpdatedPayload,
) {
    ide_chat_broadcast_notification("conversation.runtimeStateUpdated", serde_json::json!(payload));
    let started_at = std::time::Instant::now();
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(err) => {
            runtime_log_error(format!(
                "[聊天] 失败 任务=推送会话运行态 阶段=获取app_handle 错误={}",
                err
            ));
            None
        }
    };
    let Some(app_handle) = app_handle else {
        runtime_log_debug(format!(
            "[聊天] 跳过 任务=推送会话运行态 原因=app_handle_missing"
        ));
        return;
    };
    // 只被对话页消费，定向投递避免唤醒隐藏窗口
    window_event_routing::emit_to_audience(&app_handle, "easy-call:conversation-runtime-state-updated", payload);
    runtime_log_debug(format!(
        "[聊天] 完成 任务=推送会话运行态 状态={} 耗时={}",
        payload.runtime_state.as_str(),
        started_at.elapsed().as_millis()
    ));
}

fn normalize_conversation_todos(
    todos: Vec<ConversationTodoItem>,
) -> Vec<ConversationTodoItem> {
    todos
        .into_iter()
        .filter_map(|item| {
            let content = item.content.trim().to_string();
            if content.is_empty() {
                return None;
            }
            let status = item.status.trim().to_ascii_lowercase();
            if !matches!(status.as_str(), "pending" | "in_progress" | "completed") {
                return None;
            }
            Some(ConversationTodoItem { content, status })
        })
        .collect()
}

fn update_conversation_todos_and_emit(
    state: &AppState,
    conversation_id: &str,
    todos: Vec<ConversationTodoItem>,
) -> Result<(), String> {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return Ok(());
    }
    let next_todos = normalize_conversation_todos(todos);
    let stored_todos = if !next_todos.is_empty()
        && next_todos.iter().all(|item| item.status == "completed")
    {
        Vec::new()
    } else {
        next_todos.clone()
    };
    if let Some(mut conversation) = delegate_runtime_thread_conversation_get(state, cid)? {
        if conversation.current_todos == stored_todos {
            return Ok(());
        }
        conversation.current_todos = stored_todos.clone();
        conversation.updated_at = now_iso();
        let current_todo = conversation_current_todo_text(&conversation);
        delegate_runtime_thread_conversation_update(state, cid, conversation)?;
        let todo_payload = ConversationTodosUpdatedPayload {
            conversation_id: cid.to_string(),
            current_todo,
            current_todos: stored_todos,
        };
        emit_conversation_todos_updated_payload(state, &todo_payload);
        // 待办也属于概览项内容：走同一份概览推送并登记水位线，列表才能按差量拿到最新待办。
        emit_unarchived_conversation_overview_item_updated_from_state(state, cid)?;
        return Ok(());
    }
    // Todo 已改为纯内存态，只写 ConversationRuntimeSlot，不再持久化到 SQLite。
    let changed = set_conversation_runtime_todos(state, cid, stored_todos.clone())?;
    if !changed {
        return Ok(());
    }
    let current_todo = conversation_current_todo_text_from_items(&stored_todos);
    let todo_payload = ConversationTodosUpdatedPayload {
        conversation_id: cid.to_string(),
        current_todo,
        current_todos: stored_todos,
    };
    emit_conversation_todos_updated_payload(state, &todo_payload);
    emit_unarchived_conversation_overview_item_updated_from_state(state, cid)?;
    Ok(())
}

fn emit_unarchived_conversation_overview_updated_from_state(state: &AppState) -> Result<(), String> {
    let total_started_at = std::time::Instant::now();
    let payload_started_at = std::time::Instant::now();
    let payload = conversation_service_v2().refresh_unarchived_conversation_overview(state)?;
    let payload_elapsed_ms = payload_started_at.elapsed().as_millis();
    let emit_started_at = std::time::Instant::now();
    emit_unarchived_conversation_overview_updated_payload(state, &payload);
    let emit_elapsed_ms = emit_started_at.elapsed().as_millis();
    runtime_log_debug(format!(
        "[聊天] 状态刷新耗时 总计={}ms 构建概览={}ms 事件推送={}ms",
        total_started_at.elapsed().as_millis(),
        payload_elapsed_ms,
        emit_elapsed_ms
    ));
    Ok(())
}

#[tauri::command]
async fn set_active_unarchived_conversation(
    input: SetActiveUnarchivedConversationInput,
    state: State<'_, AppState>,
) -> Result<SetActiveUnarchivedConversationOutput, String> {
    let app_state = state.inner().clone();
    // 命中=conversation_service_v2：改会话「当前活跃」标记并落盘。
    offload_blocking("set_active_unarchived_conversation", move || {
        let conversation_id =
            conversation_service_v2().set_active_conversation(&app_state, &input)?;
        Ok(SetActiveUnarchivedConversationOutput { conversation_id })
    })
    .await
}

#[cfg(test)]
mod conversation_snapshot_api_tests {
    use super::*;

    fn test_summary(
        conversation_id: &str,
        updated_at: &str,
        parent_conversation_id: Option<&str>,
    ) -> UnarchivedConversationSummary {
        UnarchivedConversationSummary {
            conversation_id: conversation_id.to_string(),
            title: conversation_id.to_string(),
            updated_at: updated_at.to_string(),
            last_message_at: Some(updated_at.to_string()),
            message_count: 1,
            body_message_count: 1,
            has_assistant_reply: true,
            agent_id: "agent-a".to_string(),
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            parent_conversation_id: parent_conversation_id.map(ToOwned::to_owned),
            workspace_label: "默认会话目录".to_string(),
            state: ConversationListItemState {
                current_viewer_id: Some(DESKTOP_CHAT_VIEWER_ID.to_string()),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn sort_unarchived_conversation_summaries_should_group_main_pinned_and_recent() {
        let mut main = test_summary("main", "2026-04-18T10:00:00Z", None);
        main.is_system_notification_conversation = true;
        main.is_pinned = true;
        let mut pinned = test_summary("pinned", "2026-04-18T10:01:00Z", None);
        pinned.is_pinned = true;
        pinned.pin_index = Some(0);
        let recent = test_summary("recent", "2026-04-18T10:03:00Z", None);
        let older = test_summary("older", "2026-04-18T10:02:00Z", None);
        let ordered = sort_unarchived_conversation_summaries(vec![
            older,
            recent,
            pinned,
            main,
        ]);
        let ids = ordered
            .iter()
            .map(|item| item.conversation_id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["main", "pinned", "recent", "older"]);
    }

    #[test]
    fn build_conversation_preview_text_should_truncate_to_20_chars() {
        let message = ChatMessage {
            id: "message-1".to_string(),
            role: "assistant".to_string(),
            created_at: "2026-06-15T00:00:00Z".to_string(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: "123456789012345678901234567890".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };

        assert_eq!(
            build_conversation_preview_text(&message),
            "12345678901234567890"
        );
    }

    /// 父会话 + side_chat 子会话：子会话的持久化 meta 里留旧待办，运行时槽里是新待办。
    fn persist_parent_with_side_chat(
        state: &AppState,
        parent_id: &str,
        side_id: &str,
        persisted_todos: Vec<ConversationTodoItem>,
    ) -> Conversation {
        let now = now_iso();
        let mut parent = crate::tests::test_chat_conversation(parent_id, "active", &now);
        parent.child_conversation_ids = vec![side_id.to_string()];
        write_conversation_shard(&state.data_path, &parent).expect("write parent shard");
        state_mark_conversation_direct_persisted(state, &parent).expect("mark parent persisted");

        let mut side = crate::tests::test_chat_conversation(side_id, "active", &now);
        side.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        side.parent_conversation_id = Some(parent_id.to_string());
        side.current_todos = persisted_todos;
        write_conversation_shard(&state.data_path, &side).expect("write side chat shard");
        state_mark_conversation_direct_persisted(state, &side).expect("mark side chat persisted");
        parent
    }

    #[test]
    fn child_conversation_summary_should_read_runtime_todos_instead_of_persisted_meta() {
        // 守的是「待办改为纯内存态后，子会话概览仍读持久化 meta」这条退化：
        // 队员磁贴 / 侧会话标签会一直停在旧清单上。
        let state = crate::tests::test_chat_runtime_state();
        let parent_id = "conv-child-summary-todo-parent";
        let side_id = "conv-child-summary-todo-side";
        let parent = persist_parent_with_side_chat(
            &state,
            parent_id,
            side_id,
            vec![ConversationTodoItem {
                content: "持久化旧步骤".to_string(),
                status: "in_progress".to_string(),
            }],
        );

        set_conversation_runtime_todos(
            &state,
            side_id,
            vec![ConversationTodoItem {
                content: "运行时新步骤".to_string(),
                status: "in_progress".to_string(),
            }],
        )
        .expect("seed runtime todos for side chat");

        let parent_meta = conversation_service_v2()
            .get_conversation_meta(&state, &parent.id)
            .expect("read parent meta");
        let mut kanban = crate::kanban::KanbanSession::new();
        let children = build_child_conversation_summaries(&state, &parent_meta, &mut kanban);

        assert_eq!(children.len(), 1, "父会话下应有一条 side_chat 子会话");
        assert_eq!(children[0].conversation_id, side_id);
        assert_eq!(
            children[0].current_todos,
            vec![ConversationTodoItem {
                content: "运行时新步骤".to_string(),
                status: "in_progress".to_string(),
            }],
            "子会话概览必须读运行时待办，不能读持久化 meta 里的旧值"
        );
    }

    #[test]
    fn side_chat_overview_update_should_broadcast_parent_item_and_keep_side_chat_out_of_list() {
        // 守的是「side_chat 概览更新早退不广播」这条退化：侧会话待办变了，
        // 父会话概览项里的 childConversations 不刷新，队员磁贴 / 侧会话标签拿不到最新待办；
        // 但也不能把 side_chat 自己播成列表项，否则前端会把它推进「最近会话」列表。
        let state = crate::tests::test_chat_runtime_state();
        let parent_id = "conv-side-overview-parent";
        let side_id = "conv-side-overview-child";
        persist_parent_with_side_chat(&state, parent_id, side_id, Vec::new());

        let (probe_tx, mut probe_rx) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
        let probe_id = format!("side-chat-todo-probe-{}", Uuid::new_v4());
        if let Ok(mut clients) = ide_context_chat_clients().lock() {
            clients.insert(probe_id.clone(), probe_tx);
        }

        let next_todos = vec![ConversationTodoItem {
            content: "侧会话新待办".to_string(),
            status: "in_progress".to_string(),
        }];
        let emit_result = update_conversation_todos_and_emit(&state, side_id, next_todos.clone());

        if let Ok(mut clients) = ide_context_chat_clients().lock() {
            clients.remove(&probe_id);
        }
        emit_result.expect("update side chat todos and emit");

        let mut parent_items = Vec::new();
        let mut side_chat_items = Vec::new();
        while let Ok(message) = probe_rx.try_recv() {
            if message["method"].as_str() != Some("conversation.overviewItemUpdated") {
                continue;
            }
            let conversation = &message["params"]["conversation"];
            let conversation_id = conversation["conversationId"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            if conversation_id == parent_id {
                parent_items.push(conversation.clone());
            }
            if conversation_id == side_id {
                side_chat_items.push(conversation.clone());
            }
        }

        assert!(
            side_chat_items.is_empty(),
            "side_chat 不得作为概览项单独广播，否则前端会把它推进最近会话列表：{side_chat_items:?}"
        );
        assert_eq!(
            parent_items.len(),
            1,
            "侧会话待办变更必须重发父会话概览项，让 childConversations 带上最新待办"
        );
        let children = parent_items[0]["childConversations"]
            .as_array()
            .expect("父会话概览项必须带 childConversations");
        let side_child = children
            .iter()
            .find(|child| child["conversationId"].as_str() == Some(side_id))
            .expect("父会话概览项里必须有这条侧会话");
        assert_eq!(
            side_child["currentTodos"],
            serde_json::json!([{"content": "侧会话新待办", "status": "in_progress"}]),
            "重发的父会话概览项里，侧会话待办必须是运行时最新值"
        );
    }

    #[test]
    fn changing_conversation_workspace_should_emit_overview_item_with_new_workspace() {
        // 守的是「改工作区后不推概览项」这条退化：侧边栏的来源徽标与项目分组读概览项的
        // workspaceLabel / workspaceRootPath，不推送就停在旧项目上。
        let state = crate::tests::test_chat_runtime_state();
        let old_root = state.llm_workspace_path.join("old-project");
        let new_root = state.llm_workspace_path.join("new-project");
        std::fs::create_dir_all(&old_root).expect("create old workspace dir");
        std::fs::create_dir_all(&new_root).expect("create new workspace dir");

        let conversation_id = "conv-workspace-overview-item";
        let now = now_iso();
        let mut conversation = crate::tests::test_chat_conversation(conversation_id, "active", &now);
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "workspace-old".to_string(),
            name: "旧项目".to_string(),
            path: old_root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: "full_access".to_string(),
            built_in: false,
        }];
        write_conversation_shard(&state.data_path, &conversation).expect("write shard");
        state_mark_conversation_direct_persisted(&state, &conversation).expect("mark persisted");

        let (probe_tx, mut probe_rx) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
        let probe_id = format!("workspace-overview-probe-{}", Uuid::new_v4());
        if let Ok(mut clients) = ide_context_chat_clients().lock() {
            clients.insert(probe_id.clone(), probe_tx);
        }

        let result = apply_conversation_chat_workspace_changes(
            &state,
            conversation_id,
            Some(None),
            Some(vec![ShellWorkspaceConfig {
                id: "workspace-new".to_string(),
                name: "新项目".to_string(),
                path: new_root.to_string_lossy().to_string(),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: "full_access".to_string(),
                built_in: false,
            }]),
            None,
            None,
            None,
            None,
            None,
        );

        if let Ok(mut clients) = ide_context_chat_clients().lock() {
            clients.remove(&probe_id);
        }
        result.expect("update conversation shell workspace");

        let mut workspace_items = Vec::new();
        while let Ok(message) = probe_rx.try_recv() {
            if message["method"].as_str() != Some("conversation.overviewItemUpdated") {
                continue;
            }
            let item = &message["params"]["conversation"];
            if item["conversationId"].as_str() == Some(conversation_id) {
                workspace_items.push(item.clone());
            }
        }

        let last = workspace_items
            .last()
            .expect("改工作区后必须推送该会话的概览项");
        assert_eq!(
            last["workspaceLabel"].as_str(),
            Some("新项目"),
            "概览项的工作区标签必须换成新项目"
        );
        assert_eq!(
            last["workspaceRootPath"].as_str(),
            Some(new_root.to_string_lossy().as_ref()),
            "概览项的工作区根路径必须换成新项目"
        );
    }
}
