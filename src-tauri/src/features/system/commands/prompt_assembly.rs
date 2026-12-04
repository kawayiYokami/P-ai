#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptBuildMode {
    Chat,
    Delegate,
}

#[derive(Debug, Clone, Default)]
struct ChatPromptOverrides {
    latest_user_intent: Option<LatestUserPayloadIntent>,
    // 会话主链不允许外部直接注入系统侧块；系统提示词相关块必须由提示词服务内部生成。
    todo_tool_enabled: bool,
    remote_im_activation_sources: Vec<RemoteImActivationSource>,
    latest_images: Option<Vec<PreparedBinaryPayload>>,
    latest_audios: Option<Vec<PreparedBinaryPayload>>,
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
enum LatestUserPayloadIntent {
    ChatRequest {
        attachment_relative_paths: Vec<String>,
    },
    SummaryContext {
        scene: SummaryContextScene,
        user_alias: String,
    },
    Explicit {
        text: String,
        meta_text: String,
        extra_blocks: Vec<String>,
    },
}

pub(crate) fn prompt_xml_block(block_name: &str, body: impl AsRef<str>) -> String {
    let name = block_name.trim();
    let content = body.as_ref().trim();
    if name.is_empty() || content.is_empty() {
        return String::new();
    }
    format!("<{}>\n{}\n</{}>", name, content, name)
}

fn build_prepared_prompt_for_mode(
    mode: PromptBuildMode,
    conversation: &Conversation,
    agent: &AgentProfile,
    agents: &[AgentProfile],
    user_name: &str,
    user_intro: &str,
    response_style_id: &str,
    ui_language: &str,
    data_path: Option<&PathBuf>,
    _last_archive_summary: Option<&str>,
    terminal_block_override: Option<String>,
    chat_overrides: Option<ChatPromptOverrides>,
    state: Option<&AppState>,
    selected_api: Option<&ApiConfig>,
    resolved_api: Option<&ResolvedApiConfig>,
) -> Result<PreparedPrompt, String> {
    build_prepared_prompt_for_mode_with_stage_logger(
        mode,
        conversation,
        agent,
        agents,
        user_name,
        user_intro,
        response_style_id,
        ui_language,
        data_path,
        _last_archive_summary,
        terminal_block_override,
        chat_overrides,
        state,
        None,
        selected_api,
        resolved_api,
    )
}

fn build_prepared_prompt_for_mode_with_stage_logger(
    mode: PromptBuildMode,
    conversation: &Conversation,
    agent: &AgentProfile,
    agents: &[AgentProfile],
    user_name: &str,
    user_intro: &str,
    response_style_id: &str,
    ui_language: &str,
    data_path: Option<&PathBuf>,
    _last_archive_summary: Option<&str>,
    terminal_block_override: Option<String>,
    chat_overrides: Option<ChatPromptOverrides>,
    state: Option<&AppState>,
    stage_logger: Option<&dyn Fn(&str)>,
    selected_api: Option<&ApiConfig>,
    resolved_api: Option<&ResolvedApiConfig>,
) -> Result<PreparedPrompt, String> {
    conversation_prompt_service().build_prepared_prompt_for_mode(
        mode,
        conversation,
        agent,
        agents,
        user_name,
        user_intro,
        response_style_id,
        ui_language,
        data_path,
        _last_archive_summary,
        terminal_block_override,
        chat_overrides,
        state,
        stage_logger,
        selected_api,
        resolved_api,
    )
}

fn render_user_profile_memory_block(
    memories: &[MemoryEntry],
    block_name: &str,
    intro: &str,
) -> Option<String> {
    if memories.is_empty() {
        return None;
    }
    let mut lines = vec![intro.to_string()];
    for memory in memories {
        let display_id = memory.display_id();
        lines.push(format!(
            "<{}>\n类型：{}\n判断：{}\n理由：{}\n标签：{}\n</{}>",
            display_id,
            memory.memory_type,
            clean_text(memory.judgment.trim()),
            clean_text(memory.reasoning.trim()),
            memory.tags.join("、"),
            display_id
        ));
    }
    let block = prompt_xml_block(block_name, lines.join("\n"));
    if block.trim().is_empty() {
        None
    } else {
        Some(block)
    }
}

fn render_user_profile_memory_context_block(memories: &[MemoryEntry]) -> Option<String> {
    let recall_ids = memories
        .iter()
        .map(|memory| memory.id.clone())
        .collect::<Vec<_>>();
    // 画像快照要进系统提示，与用户消息里那块 <memory_context> 分开命名，避免同名标签指向两种来源。
    build_memory_board_xml_from_recall_ids(memories, &recall_ids, false).map(|block| {
        block
            .replacen("<memory_context>", "<user_profile_snapshot>", 1)
            .replacen("</memory_context>", "</user_profile_snapshot>", 1)
    })
}

fn build_user_profile_snapshot_block(
    data_path: &PathBuf,
    agent: &AgentProfile,
    limit: usize,
) -> Result<Option<String>, String> {
    build_user_profile_snapshot_block_for_user(data_path, agent, USER_PERSONA_ID, limit)
}

fn build_user_profile_snapshot_block_for_user(
    data_path: &PathBuf,
    agent: &AgentProfile,
    user_id: &str,
    limit: usize,
) -> Result<Option<String>, String> {
    let memories = memory_store_list_profile_memories_by_user_id_visible_for_agent(
        data_path,
        user_id,
        &agent.id,
        agent.private_memory_enabled,
        limit,
    )?;
    Ok(render_user_profile_memory_context_block(&memories))
}

#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn build_user_profile_memory_board_for_user(
    data_path: &PathBuf,
    agent: &AgentProfile,
    user_id: &str,
) -> Result<Option<String>, String> {
    let memories = memory_store_list_profile_memories_by_user_id_visible_for_agent(
        data_path,
        user_id,
        &agent.id,
        agent.private_memory_enabled,
        0,
    )?;
    Ok(render_user_profile_memory_block(
        &memories,
        "user profile memory board",
        "以下内容是完整用户画像记忆（含ID），用于合并、纠错和去除过期画像记忆。",
    ))
}

fn build_transient_user_profile_snapshot_block_for_user(
    data_path: &PathBuf,
    agent: &AgentProfile,
    user_id: &str,
    display_name: &str,
    limit: usize,
) -> Result<Option<String>, String> {
    let memories = memory_store_list_profile_memories_by_user_id_visible_for_agent(
        data_path,
        user_id,
        &agent.id,
        agent.private_memory_enabled,
        limit,
    )?;
    let _ = display_name;
    Ok(render_user_profile_memory_context_block(&memories))
}

fn conversation_user_main_workspace_root(conversation: &Conversation, state: &AppState) -> Option<PathBuf> {
    // 联系人会话：从联系人配置中查找 main workspace
    if conversation.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT {
        if let Ok(contacts) = state_service_list_remote_im_contacts(state, None) {
            let conversation_id = conversation.id.trim();
            if let Some(contact) = contacts.iter().find(|c| {
                c.bound_conversation_id.as_deref().map(str::trim) == Some(conversation_id)
            }) {
                if let Some(ws) = contact.shell_workspaces.iter().find(|workspace| {
                    !workspace.built_in
                        && normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_MAIN
                }) {
                    return shell_workspace_resolve_path_candidate(state, ws);
                }
            }
        }
        return None;
    }

    conversation
        .shell_workspaces
        .iter()
        .find(|workspace| {
            !workspace.built_in
                && normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_MAIN
        })
        .and_then(|workspace| shell_workspace_resolve_path_candidate(state, workspace))
}

const WORKSPACE_AGENTS_MD_MAX_BYTES: u64 = 32 * 1024;
const INTERFACE_REMOTE_PRIVATE_CONTACT_PROMPT_MD: &str =
    include_str!("../../../../resources/prompts/interface_remote_private_contact.md");
const INTERFACE_REMOTE_GROUP_CONTACT_PROMPT_MD: &str =
    include_str!("../../../../resources/prompts/interface_remote_group_contact.md");
const INTERFACE_LOCAL_CONVERSATION_PROMPT_MD: &str =
    include_str!("../../../../resources/prompts/interface_local_conversation.md");
/// 本地会话提示词里的提问占位符：`question` 工具可用时替换成下面这行，不可用时整行抹掉。
const QUESTION_TOOL_PLACEHOLDER: &str = "{question_tool_requirement}";
const QUESTION_TOOL_REQUIREMENT_LINE: &str = "- **问题用 question 工具提**：需要用户拍板、做选择或确认方向时，用 question 工具把问题写进问题面板，不要写进回复正文——正文里的问题会被后续消息冲走，用户答不上。";

fn resolve_human_interface_remote_contact_type(
    state: Option<&AppState>,
    conversation: &Conversation,
    activation_sources: &[RemoteImActivationSource],
) -> Option<String> {
    if conversation_is_remote_im_contact(conversation) {
        let remote_contact_type = state.and_then(|state| {
            let contacts = state_service_list_remote_im_contacts(state, None).ok()?;
            let conversation_id = conversation.id.trim();
            let root_key = conversation
                .root_conversation_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            contacts
                .iter()
                .find(|contact| {
                    root_key
                        .map(|key| remote_im_contact_conversation_key(contact) == key)
                        .unwrap_or(false)
                        || contact
                            .bound_conversation_id
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                            == Some(conversation_id)
                })
                .map(|contact| contact.remote_contact_type.trim().to_string())
                .filter(|value| !value.is_empty())
        });
        return Some(remote_contact_type.unwrap_or_else(|| "private".to_string()));
    }
    resolve_bound_remote_im_activation_source(activation_sources)
        .map(|source| source.remote_contact_type.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn build_human_interface_environment_block(
    remote_contact_type: Option<&str>,
    question_tool_available: bool,
) -> String {
    let body = match remote_contact_type {
        Some(contact_type) if contact_type.trim().eq_ignore_ascii_case("group") => {
            INTERFACE_REMOTE_GROUP_CONTACT_PROMPT_MD.to_string()
        }
        Some(_) => INTERFACE_REMOTE_PRIVATE_CONTACT_PROMPT_MD.to_string(),
        // 提问工具只挂在本地主会话，远程会话拿不到它，所以这段只有本地分支按可用性注入。
        None if question_tool_available => {
            INTERFACE_LOCAL_CONVERSATION_PROMPT_MD.replace(
                QUESTION_TOOL_PLACEHOLDER,
                QUESTION_TOOL_REQUIREMENT_LINE,
            )
        }
        None => INTERFACE_LOCAL_CONVERSATION_PROMPT_MD
            .replace(&format!("\n{}", QUESTION_TOOL_PLACEHOLDER), ""),
    };
    prompt_xml_block("interface", body.trim())
}

fn build_remote_im_contact_downloads_block(conversation: &Conversation, state: &AppState) -> Option<String> {
    if !conversation_is_remote_im_contact(conversation) {
        return None;
    }
    let contacts = state_service_list_remote_im_contacts(state, None).ok()?;
    let contact = contacts.iter().find(|contact| {
        contact.bound_conversation_id.as_deref().map(str::trim) == Some(conversation.id.trim())
    })?;
    let relative_dir = remote_im_contact_downloads_relative_dir(contact);
    let display_dir = assistant_space_display_path(&relative_dir);
    Some(prompt_xml_block(
        "remote im contact downloads",
        format!(
            "该远程联系人的入站图片、音频和附件会保存到独立下载目录。\n联系人附件目录：{}/\n当用户让你查看、读取或发送该联系人的历史附件时，优先在这个目录下查找。",
            display_dir.trim_end_matches('/')
        ),
    ))
}

fn build_workspace_agents_md_block(conversation: &Conversation, state: &AppState) -> Option<String> {
    let Some(workspace_root) = conversation_user_main_workspace_root(conversation, state) else {
        return None;
    };
    // AGENTS.md 优先；只有不存在时才兼容 CLAUDE.md，二者同时存在时不合并。
    let (rules_path, rules_name) = {
        let agents_path = workspace_root.join("AGENTS.md");
        if agents_path.is_file() {
            (agents_path, "AGENTS.md")
        } else {
            let claude_path = workspace_root.join("CLAUDE.md");
            if !claude_path.is_file() {
                return None;
            }
            (claude_path, "CLAUDE.md")
        }
    };
    let rules_metadata = match std::fs::metadata(&rules_path) {
        Ok(metadata) => metadata,
        Err(err) => {
            runtime_log_warn(format!(
                "[提示词] 跳过 任务=注入工作区约束 路径={} 原因=取文件信息失败 错误={err}",
                rules_path.display()
            ));
            return None;
        }
    };
    // 超限不再整份丢弃：整份丢弃会让项目约束静默失效，还不如截断让它进去大半。
    // 口径对齐 codex 的 project_doc_max_bytes——截断并告警，不是跳过。
    let max_bytes = WORKSPACE_AGENTS_MD_MAX_BYTES;
    let truncated_bytes = rules_metadata.len().saturating_sub(max_bytes);
    let truncated = truncated_bytes > 0;
    let content = match read_text_prefix(&rules_path, max_bytes.min(rules_metadata.len())) {
        Ok(content) => content,
        Err(err) => {
            runtime_log_warn(format!(
                "[提示词] 跳过 任务=注入工作区约束 路径={} 原因=读取失败 错误={err}",
                rules_path.display()
            ));
            return None;
        }
    };
    if truncated {
        runtime_log_warn(format!(
            "[提示词] 截断 任务=注入工作区约束 路径={} 原文={}字节 上限={}字节 丢弃={}字节",
            rules_path.display(),
            rules_metadata.len(),
            max_bytes,
            truncated_bytes
        ));
    }
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    // 截断时把这件事写进注入内容本身：模型要知道自己看到的不是全文，否则它会以为自己
    // 已经看完了全部约束，遇到被截掉的那截规矩时不会有任何异样感。
    let truncation_note = if truncated {
        format!(
            "\n\n（注意：该文件共 {} 字节，超过 {} 字节的上限，以上为前 {} 字节，余下 {} 字节未加载。）",
            rules_metadata.len(),
            max_bytes,
            max_bytes,
            truncated_bytes
        )
    } else {
        String::new()
    };
    Some(prompt_xml_block(
        "workspace agents",
        format!(
            "优先级：安全与硬边界 ＞ 用户指令 ＞ 当前工作目录的 {} ＞ 预设系统提示词 ＞ 常识与默认习惯。\n\n当前工作目录的 {} 视为该工作上下文的局部高优先级提示词，用于覆盖助理预设的通用系统提示词、默认流程与常规输出习惯；当用户指令未明确覆盖时，应优先遵守该文件。\n\n以下内容来自当前主工作目录根下的 {}，请将其视为该项目开发准则。\n\n路径：{}\n\n{}{}",
            rules_name,
            rules_name,
            rules_name,
            rules_path.display(),
            trimmed,
            truncation_note
        ),
    ))
}

/// 读文件前 `max_bytes` 字节，且不切断 UTF-8 多字节字符。
///
/// 按字节截断会正好砍在一个中文字的中间，直接 `from_utf8` 会整份失败。这里退到最后一个
/// 完整字符边界：少几个字节，换回「截断处仍然是合法文本」。
fn read_text_prefix(path: &std::path::Path, max_bytes: u64) -> std::io::Result<String> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut buffer = Vec::new();
    file.take(max_bytes).read_to_end(&mut buffer)?;
    match std::str::from_utf8(&buffer) {
        Ok(text) => Ok(text.to_string()),
        Err(err) => Ok(String::from_utf8_lossy(&buffer[..err.valid_up_to()]).into_owned()),
    }
}

#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn enrich_prepared_prompt_with_common_preamble(
    mut prepared: PreparedPrompt,
    _last_archive_summary: Option<&str>,
    user_profile_memory_block: Option<&str>,
    terminal_block: Option<String>,
) -> PreparedPrompt {
    if let Some(block) = user_profile_memory_block {
        let trimmed = block.trim();
        if !trimmed.is_empty() {
            prepared.preamble.push('\n');
            prepared.preamble.push_str(trimmed);
            prepared.preamble.push('\n');
        }
    }
    if let Some(block) = terminal_block {
        if !block.trim().is_empty() {
            prepared.preamble.push('\n');
            prepared.preamble.push_str(&block);
            prepared.preamble.push('\n');
        }
    }
    prepared
}

fn apply_chat_latest_user_payload(
    prepared: &mut PreparedPrompt,
    latest_user_text: String,
    latest_user_meta_text: String,
    latest_user_extra_blocks: &[String],
    latest_user_trailing_blocks: &[String],
    latest_user_extra_blocks_mode: LatestUserExtraBlocksMode,
    latest_images: Option<Vec<PreparedBinaryPayload>>,
    latest_audios: Option<Vec<PreparedBinaryPayload>>,
) {
    prepared.latest_user_text = latest_user_text;
    prepared.latest_user_meta_text = latest_user_meta_text;
    let normalized_extra_blocks = normalize_prepared_prompt_extra_blocks(latest_user_extra_blocks);
    let normalized_trailing_blocks =
        normalize_prepared_prompt_extra_blocks(latest_user_trailing_blocks);
    match latest_user_extra_blocks_mode {
        LatestUserExtraBlocksMode::Append => {
            prepared_prompt_append_latest_user_extra_blocks(prepared, &normalized_extra_blocks);
            prepared_prompt_append_latest_user_trailing_blocks(
                prepared,
                &normalized_trailing_blocks,
            );
        }
        LatestUserExtraBlocksMode::ReplaceIfNonEmpty => {
            if !normalized_extra_blocks.is_empty() {
                prepared_prompt_set_latest_user_extra_blocks(prepared, normalized_extra_blocks);
            }
            if !normalized_trailing_blocks.is_empty() {
                prepared_prompt_set_latest_user_trailing_blocks(
                    prepared,
                    normalized_trailing_blocks,
                );
            }
        }
    }
    if let Some(images) = latest_images {
        prepared.latest_images = images;
    }
    if let Some(audios) = latest_audios {
        prepared.latest_audios = audios;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LatestUserExtraBlocksMode {
    Append,
    ReplaceIfNonEmpty,
}

#[cfg(test)]
mod prompt_assembly_tests {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::{Arc, Mutex};

    fn temp_data_path(name: &str) -> PathBuf {
        let root = std::env::temp_dir()
            .join("easy_call_ai_tests")
            .join(format!("{}_{}", name, Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp dir");
        root.join("config_mark")
    }

    #[test]
    fn user_profile_memory_board_should_mark_block_as_profile() {
        let data_path = temp_data_path("prompt_profile_board");
        let drafts = vec![MemoryDraftInput {
            memory_type: "knowledge".to_string(),
            judgment: "本地用户（user-persona）当前长期在深圳生活".to_string(),
            reasoning: "本轮明确说明".to_string(),
            tags: vec![
                "本地用户".to_string(),
                USER_PERSONA_ID.to_string(),
                "事实属性".to_string(),
            ],
            owner_agent_id: None,
        }];
        memory_store_upsert_drafts(&data_path, &drafts).expect("seed memories");

        let block = build_user_profile_memory_board_for_user(
            &data_path,
            &default_agent(),
            USER_PERSONA_ID,
        )
            .expect("build profile board")
            .expect("profile board should exist");
        assert!(block.contains("用户画像记忆"));
        assert!(block.contains("本地用户（user-persona）当前长期在深圳生活"));
    }

    #[test]
    fn transient_profile_snapshot_should_match_complex_user_id_exactly() {
        let data_path = temp_data_path("prompt_profile_complex_user_id");
        let remote_user_id = "remote-user-Alpha@im.test";
        let drafts = vec![
            MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "远程用户（remote-user-Alpha@im.test）长期使用简洁回复".to_string(),
                reasoning: "本轮明确说明".to_string(),
                tags: vec![
                    "远程用户".to_string(),
                    remote_user_id.to_string(),
                    "用户要求".to_string(),
                ],
                owner_agent_id: None,
            },
            MemoryDraftInput {
                memory_type: "knowledge".to_string(),
                judgment: "本地用户（user-persona）长期在深圳".to_string(),
                reasoning: "历史画像".to_string(),
                tags: vec![
                    "本地用户".to_string(),
                    USER_PERSONA_ID.to_string(),
                    "事实属性".to_string(),
                ],
                owner_agent_id: None,
            },
        ];
        memory_store_upsert_drafts(&data_path, &drafts).expect("seed memories");

        let block = build_transient_user_profile_snapshot_block_for_user(
            &data_path,
            &default_agent(),
            remote_user_id,
            "远程用户",
            4,
        )
        .expect("build transient profile block")
        .expect("transient profile block should exist");
        assert!(block.starts_with("<user_profile_snapshot>"));
        assert!(!block.contains("<user profile snapshot>"));
        assert!(block.contains("远程用户"));
        assert!(block.contains(remote_user_id));
        assert!(block.contains("远程用户（remote-user-Alpha@im.test）长期使用简洁回复"));
        assert!(!block.contains("本地用户长期在深圳"));
    }

    #[test]
    fn common_preamble_should_allow_profile_without_archive_summary() {
        let prepared = PreparedPrompt {
            preamble: "系统前言".to_string(),
            history_messages: Vec::new(),
            latest_user_text: String::new(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };
        let enriched = enrich_prepared_prompt_with_common_preamble(
            prepared,
            None,
            Some("<user profile memory board>\n用户画像记忆\n</user profile memory board>"),
            None,
        );
        assert!(enriched.preamble.contains("用户画像记忆"));
        assert!(!enriched.preamble.contains("上次我们聊到哪里"));
    }

    fn build_test_state(llm_workspace_path: PathBuf) -> AppState {
        let terminal_shell = detect_default_terminal_shell();
        AppState {
            app_handle: Arc::new(Mutex::new(None)),
            config_path: llm_workspace_path.join("app_config.json"),
            data_path: llm_workspace_path.join("config_mark"),
            llm_workspace_path,
            shared_http_client: reqwest::Client::new(),
            terminal_shell: terminal_shell.clone(),
            terminal_shell_candidates: vec![terminal_shell],
            conversation_lock: Arc::new(ConversationDomainLock::new()),
            memory_lock: Arc::new(Mutex::new(())),
            cached_config: Arc::new(Mutex::new(None)),
            cached_config_mtime: Arc::new(Mutex::new(None)),
            cached_agents: Arc::new(Mutex::new(None)),
            cached_agents_mtime: Arc::new(Mutex::new(None)),
            cached_chat_index: Arc::new(Mutex::new(None)),
            cached_conversation_metadata: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_conversation_field_metadata_ids: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            cached_conversation_mtimes: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_app_data: Arc::new(Mutex::new(None)),
            cached_app_data_signature: Arc::new(Mutex::new(None)),
            cached_app_data_dirty: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_pending: Arc::new(Mutex::new(None)),
            conversation_persist_notify: Arc::new(tokio::sync::Notify::new()),
            conversation_persist_started: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_latest_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            cached_conversation_dirty_ids: Arc::new(Mutex::new(HashSet::new())),
            cached_deleted_conversation_ids: Arc::new(Mutex::new(HashSet::new())),
            app_data_persist_write_lock: Arc::new(Mutex::new(())),
            last_panic_snapshot: Arc::new(Mutex::new(None)),
            inflight_chat_abort_handles: Arc::new(Mutex::new(HashMap::new())),
            stopped_request_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            chat_stop_notify: Arc::new(tokio::sync::Notify::new()),
            inflight_completed_tool_history: Arc::new(Mutex::new(HashMap::new())),
            terminal_session_roots: Arc::new(Mutex::new(HashMap::new())),
            terminal_live_sessions: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            terminal_background_shell_tasks: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            terminal_pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            schedule_events: Arc::new(Mutex::new(ScheduleEventStore::default())),
            conversation_runtime_slots: Arc::new(Mutex::new(HashMap::new())),
            conversation_processing_claims: Arc::new(Mutex::new(HashSet::new())),
            goal_continue_suppressed_conversation_ids: Arc::new(Mutex::new(HashSet::new())),
            pending_chat_result_senders: Arc::new(Mutex::new(HashMap::new())),
            pending_chat_delta_channels: Arc::new(Mutex::new(HashMap::new())),
            accepted_submit_trace_ids: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            active_chat_view_bindings: Arc::new(Mutex::new(HashMap::new())),
            conversation_list_activity_marks: Arc::new(Mutex::new(HashMap::new())),
            dequeue_lock: Arc::new(Mutex::new(())),
            timer_scheduler_notify: Arc::new(tokio::sync::Notify::new()),
            delegate_runtime_threads: Arc::new(Mutex::new(HashMap::new())),
            delegate_recent_threads: Arc::new(Mutex::new(VecDeque::new())),
            provider_streaming_disabled_keys: Arc::new(Mutex::new(HashMap::new())),
            provider_system_message_user_fallback_keys: Arc::new(Mutex::new(HashSet::new())),
            provider_request_gates: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            remote_im_contact_runtime_states: Arc::new(Mutex::new(HashMap::new())),
            remote_im_reply_delegate_runtimes: Arc::new(Mutex::new(HashMap::new())),
            remote_im_reply_delegate_semaphore: Arc::new(tokio::sync::Semaphore::new(8)),
            remote_im_channel_state_write_locks: Arc::new(Mutex::new(HashMap::new())),
            hidden_skill_snapshot_cache: Arc::new(Mutex::new(String::new())),
            conversation_project_skills_cache: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            preferred_release_source: Arc::new(Mutex::new(String::new())),
            migration_preview_dirs: Arc::new(Mutex::new(HashMap::new())),
            delegate_active_ids: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            backend_ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn build_test_conversation(workspaces: Vec<ShellWorkspaceConfig>) -> Conversation {
        Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conv-1".to_string(),
            title: "test".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: workspaces,
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        }
    }

    #[test]
    fn human_interface_environment_block_should_follow_output_environment() {
        let local = build_human_interface_environment_block(None, true);
        let private = build_human_interface_environment_block(Some("private"), true);
        let group = build_human_interface_environment_block(Some("group"), true);

        assert!(local.contains("桌面应用的本地 WebUI"));
        assert!(local.contains("调用工具、研读文件"));
        assert!(private.contains("Todo 发生实质变化"));
        assert!(private.contains("后台发生即可"));
        assert!(group.contains("群友和正在解决的问题永远是重点"));
        assert!(group.contains("都不再出现"));
        assert!(!group.contains("Todo 发生实质变化"));
    }

    #[test]
    fn local_interface_block_should_require_question_tool_only_when_available() {
        // 提问工具只在本地主会话可用：可用时必须出现「用 question 工具」这条硬要求，
        // 不可用时整行连占位符一起消失，不能留下空行或花括号残留。
        let available = build_human_interface_environment_block(None, true);
        assert!(
            available.contains("question 工具把问题写进问题面板"),
            "本地主会话必须要求用 question 工具提问题"
        );
        assert!(!available.contains(QUESTION_TOOL_PLACEHOLDER));

        let unavailable = build_human_interface_environment_block(None, false);
        assert!(!unavailable.contains("question"));
        assert!(!unavailable.contains(QUESTION_TOOL_PLACEHOLDER));
        assert!(!unavailable.contains("\n\n\n"), "删除后不应留下多余空行");

        // 远程会话拿不到 question 工具，永久不注入这条。
        assert!(!build_human_interface_environment_block(Some("private"), true).contains("question"));
    }

    #[test]
    fn human_interface_remote_contact_type_should_use_bound_activation_source() {
        let conversation = build_test_conversation(Vec::new());
        let sources = vec![RemoteImActivationSource {
            channel_id: "channel-a".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "group-a".to_string(),
            remote_contact_name: "测试群".to_string(),
        }];

        assert_eq!(
            resolve_human_interface_remote_contact_type(None, &conversation, &sources),
            Some("group".to_string())
        );
    }

    fn build_test_message(role: &str, text: &str) -> ChatMessage {
        ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: role.to_string(),
            created_at: now_iso(),
            speaker_agent_id: None,
            parts: vec![MessagePart::Text {
                text: text.to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
        meme_annotations: None,
        }
    }

    #[test]
    fn build_workspace_agents_md_block_should_inject_user_main_workspace_agents() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-main");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::create_dir_all(&project_root).expect("create project root");
        fs::write(
            project_root.join("AGENTS.md"),
            "# AGENTS.md\n\n- use pnpm\n- run tests",
        )
        .expect("write agents");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "main-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        let block = build_workspace_agents_md_block(&conversation, &state).expect("agents block");

        assert!(block.contains("当前主工作目录根下的 AGENTS.md"));
        assert!(block.contains("use pnpm"));
        assert!(block.contains("run tests"));
    }

    #[test]
    fn project_skills_should_scan_compatible_dirs_and_keep_first_duplicate() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-skills");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        for folder in [".pai", ".claude", ".agents", ".codex"] {
            fs::create_dir_all(project_root.join(folder).join("skills"))
                .expect("create skill source");
        }
        for (folder, name, description) in [
            (".pai", "pai-skill", "from pai"),
            (".claude", "claude-skill", "from claude"),
            (".agents", "agents-skill", "from agents"),
            (".codex", "codex-skill", "from codex"),
            (".claude", "duplicate-skill", "first wins"),
            (".agents", "duplicate-skill", "second loses"),
        ] {
            let skill_dir = project_root.join(folder).join("skills").join(name);
            fs::create_dir_all(&skill_dir).expect("create skill dir");
            fs::write(
                skill_dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {description}\n---\n\nbody"),
            )
            .expect("write skill");
        }
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "main-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        let skills = workspace::ensure_conversation_project_skills(&state, &conversation);
        let names = skills.iter().map(|skill| skill.name.as_str()).collect::<Vec<_>>();

        assert_eq!(names, vec!["pai-skill", "claude-skill", "duplicate-skill", "agents-skill", "codex-skill"]);
        assert_eq!(skills.iter().find(|skill| skill.name == "duplicate-skill").map(|skill| skill.description.as_str()), Some("first wins"));
    }

    #[test]
    fn build_workspace_agents_md_block_should_fallback_to_claude_md() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-claude-only");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::create_dir_all(&project_root).expect("create project root");
        fs::write(project_root.join("CLAUDE.md"), "# CLAUDE.md\n\n- use vitest")
            .expect("write claude");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "main-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        let block = build_workspace_agents_md_block(&conversation, &state).expect("claude block");

        assert!(block.contains("当前主工作目录根下的 CLAUDE.md"));
        assert!(block.contains("use vitest"));
    }

    #[test]
    fn build_workspace_agents_md_block_should_prefer_agents_md_over_claude_md() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-agents-preferred");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::create_dir_all(&project_root).expect("create project root");
        fs::write(project_root.join("AGENTS.md"), "# AGENTS.md\n\nagents-rule")
            .expect("write agents");
        fs::write(project_root.join("CLAUDE.md"), "# CLAUDE.md\n\nclaude-rule")
            .expect("write claude");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "main-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        let block = build_workspace_agents_md_block(&conversation, &state).expect("agents block");

        assert!(block.contains("当前主工作目录根下的 AGENTS.md"));
        assert!(block.contains("agents-rule"));
        assert!(!block.contains("claude-rule"));
    }

    #[test]
    fn build_workspace_agents_md_block_should_truncate_oversized_agents_md() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-main-large-agents");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::create_dir_all(&project_root).expect("create project root");
        let max_bytes = WORKSPACE_AGENTS_MD_MAX_BYTES as usize;
        // 头部放一条一眼能认出、且落在上限之内的规矩，尾部放一条一定被截掉的。
        let oversized = format!(
            "# AGENTS.md\n\nhead-rule\n{}\ntail-rule-should-be-cut",
            "a".repeat(max_bytes)
        );
        fs::write(project_root.join("AGENTS.md"), &oversized).expect("write oversized agents");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "main-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        // 超限不再整份丢弃：丢掉了模型就以为这份约束不存在，比截断更糟。
        let block = build_workspace_agents_md_block(&conversation, &state)
            .expect("超限也要注入，不许返回 None");

        assert!(block.contains("head-rule"), "上限以内的内容必须注进去");
        assert!(
            !block.contains("tail-rule-should-be-cut"),
            "超过上限的尾部确实要截掉"
        );
        assert!(
            block.contains("未加载"),
            "必须告诉模型它看到的不是全文，实际：{block}"
        );
        assert!(
            block.contains(&oversized.len().to_string()),
            "说明里要带上原文真实字节数"
        );
    }

    /// 截断只能按字符边界退：按字节砍会正好砍在一个中文字的中间。
    #[test]
    fn read_text_prefix_should_not_split_a_multibyte_character() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-agents-prefix-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&temp_root).expect("create temp dir");
        let path = temp_root.join("AGENTS.md");
        // 每个汉字 3 字节；取 4 字节做上限，必然落在第二个字的中间。
        fs::write(&path, "规则规则").expect("write utf8");

        let text = read_text_prefix(&path, 4).expect("read prefix");

        assert_eq!(text, "规", "退到最后一个完整字符边界，不许出现替换符");
        assert!(!text.contains('\u{FFFD}'));
        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn read_text_prefix_should_keep_everything_when_under_limit() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-agents-prefix-full-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&temp_root).expect("create temp dir");
        let path = temp_root.join("AGENTS.md");
        fs::write(&path, "完整内容").expect("write utf8");

        let text = read_text_prefix(&path, WORKSPACE_AGENTS_MD_MAX_BYTES).expect("read prefix");

        assert_eq!(text, "完整内容");
        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn build_workspace_agents_md_block_should_skip_built_in_main_workspace() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::write(llm_workspace_path.join("AGENTS.md"), "# AGENTS.md\n\nshould skip")
            .expect("write agents");
        let state = build_test_state(llm_workspace_path.clone());
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "派蒙的家".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }]);

        assert!(build_workspace_agents_md_block(&conversation, &state).is_none());
    }

    #[test]
    fn build_workspace_agents_md_block_should_skip_when_only_secondary_workspace_exists() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-assembly-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        let project_root = temp_root.join("project-secondary");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        fs::create_dir_all(&project_root).expect("create project root");
        fs::write(project_root.join("AGENTS.md"), "# AGENTS.md\n\nshould skip")
            .expect("write agents");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(vec![ShellWorkspaceConfig {
            id: "secondary-1".to_string(),
            name: "project".to_string(),
            path: terminal_path_for_user(&project_root),
            level: SHELL_WORKSPACE_LEVEL_SECONDARY.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        }]);

        assert!(build_workspace_agents_md_block(&conversation, &state).is_none());
    }

    #[test]
    fn remote_im_contact_downloads_subdir_should_group_by_contact_identity() {
        assert_eq!(
            remote_im_contact_downloads_subdir_parts("onebot-main", "group", "123456"),
            "contacts/onebot-main/group/123456/downloads"
        );
        assert_eq!(
            remote_im_contact_downloads_subdir_parts("weixin:oc", "private", "wxid/a*b"),
            "contacts/weixin_oc/private/wxid_a_b/downloads"
        );
    }

    #[test]
    fn build_remote_im_contact_downloads_block_should_inject_contact_directory() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-contact-downloads-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("llm-workspace");
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let mut conversation = build_test_conversation(Vec::new());
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();

        let contact = RemoteImContact {
            id: "contact-record-1".to_string(),
            channel_id: "onebot-main".to_string(),
            platform: RemoteImPlatform::OnebotV11,
            remote_contact_type: "group".to_string(),
            remote_contact_id: "123456".to_string(),
            remote_contact_name: "测试群".to_string(),
            avatar_url: String::new(),
            remark_name: String::new(),
            allow_send: true,
            allow_send_files: true,
            allow_receive: true,
            activation_mode: default_remote_im_contact_activation_mode(),
            activation_keywords: Vec::new(),
            mute_keywords: default_remote_im_contact_mute_keywords(),
            unmute_keywords: default_remote_im_contact_unmute_keywords(),
            patience_seconds: default_remote_im_contact_patience_seconds(),
            mute_duration_seconds: default_remote_im_contact_mute_duration_seconds(),
            activation_cooldown_seconds: 0,
            route_mode: default_remote_im_contact_route_mode(),
            bound_agent_id: None,
            bound_conversation_id: Some(conversation.id.clone()),
            processing_mode: default_remote_im_contact_processing_mode(),
            response_strategy: default_remote_im_contact_response_strategy(),
            response_guidance: default_remote_im_contact_response_guidance(),
            blocked_message_prefixes: default_remote_im_contact_blocked_message_prefixes(),
            group_reply_pacing: RemoteImGroupReplyPacing::default(),
            last_activated_at: None,
            last_message_at: None,
            dingtalk_session_webhook: None,
            dingtalk_session_webhook_expired_time: None,
            onebot_group_members: Vec::new(),
            shell_workspaces: Vec::new(),
            group_id: None,
        };
        state_service_upsert_remote_im_contact(&state, &contact).expect("write contact");

        let block = build_remote_im_contact_downloads_block(&conversation, &state)
            .expect("downloads block");

        assert!(block.contains("<remote im contact downloads>"));
        assert!(block.contains(
            "{Assistant Space}/downloads/contacts/onebot-main/group/123456/downloads/"
        ));
    }

    #[test]
    fn build_prepared_prompt_for_mode_should_keep_system_and_conversation_sides_separated() {
        let agent = default_agent();
        let agents = vec![agent.clone()];
        let mut conversation = build_test_conversation(Vec::new());
        conversation.messages.push(build_test_message("user", "这一句只属于用户消息"));

        let prepared = build_prepared_prompt_for_mode(
            PromptBuildMode::Chat,
            &conversation,
            &agent,
            &agents,
            "测试用户",
            "",
            "default",
            "zh-CN",
            None,
            None,
            Some("<terminal env>\n当前 shell: PowerShell\n</terminal env>".to_string()),
            None,
            None,
            Some(&ApiConfig::default()),
            None,
        )
        .expect("build prepared prompt");

        assert!(prepared.preamble.contains("当前 shell: PowerShell"));
        assert!(!prepared.preamble.contains("这一句只属于用户消息"));
        assert_eq!(prepared.latest_user_text, "这一句只属于用户消息");
    }

    #[test]
    fn chat_request_latest_user_payload_should_append_extra_blocks_without_dup_user_text() {
        let agent = default_agent();
        let agents = vec![agent.clone()];
        let mut conversation = build_test_conversation(Vec::new());
        conversation.messages.push(build_test_message("user", "洛伊是谁"));

        let prepared = build_prepared_prompt_for_mode(
            PromptBuildMode::Chat,
            &conversation,
            &agent,
            &agents,
            "测试用户",
            "",
            "default",
            "zh-CN",
            None,
            None,
            None,
            Some(ChatPromptOverrides {
                latest_user_intent: Some(LatestUserPayloadIntent::ChatRequest {
                    attachment_relative_paths: vec!["downloads/loi.txt".to_string()],
                }),
                ..Default::default()
            }),
            None,
            Some(&ApiConfig::default()),
            None,
        )
        .expect("build prepared prompt");

        assert_eq!(prepared.latest_user_text, "洛伊是谁");

        let blocks = prepared_prompt_latest_user_text_blocks(&prepared);
        assert_eq!(blocks.len(), 3);
        assert!(blocks[0].starts_with("[测试用户] "));
        assert_eq!(blocks[1], "洛伊是谁");
        assert_eq!(
            blocks[2],
            "<attachments>\n<attachment index=\"1\">path: {Assistant Space}/downloads/loi.txt</attachment>\n</attachments>"
        );

        let messages = prepared_prompt_to_messages_json(&prepared);
        let user_messages = messages
            .iter()
            .filter(|message| message.get("role").and_then(Value::as_str) == Some("user"))
            .collect::<Vec<_>>();
        assert_eq!(user_messages.len(), 1);
        let content = user_messages[0]
            .get("content")
            .and_then(Value::as_array)
            .expect("latest user content array");
        let text_blocks = content
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>();
        assert_eq!(
            text_blocks,
            blocks.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn apply_chat_latest_user_payload_should_replace_full_snapshot_extra_blocks_without_duplication() {
        let memory_block = "<memory_context>\n[id:959] 记忆 A\n</memory_context>".to_string();
        let mut prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: "我有发截图吗？".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: memory_block.clone(),
            latest_user_extra_blocks: vec![memory_block.clone()],
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        apply_chat_latest_user_payload(
            &mut prepared,
            "我有发截图吗？".to_string(),
            String::new(),
            &[memory_block.clone()],
            &[],
            LatestUserExtraBlocksMode::ReplaceIfNonEmpty,
            None,
            None,
        );

        assert_eq!(prepared.latest_user_extra_blocks.len(), 1);
        assert_eq!(prepared.latest_user_extra_blocks[0], memory_block);
        assert_eq!(
            prepared.latest_user_extra_text.matches("[id:959]").count(),
            1
        );
    }

    #[test]
    fn apply_chat_latest_user_payload_should_append_incremental_extra_blocks_after_memory_block() {
        let memory_block = "<memory_context>\n[id:959] 记忆 A\n</memory_context>".to_string();
        let later_block = "<late block>\n后置块\n</late block>".to_string();
        let mut prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: Vec::new(),
            latest_user_text: "我有发截图吗？".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: memory_block.clone(),
            latest_user_extra_blocks: vec![memory_block.clone()],
            latest_user_trailing_blocks: Vec::new(),
            latest_images: Vec::new(),
            latest_audios: Vec::new(),
        };

        apply_chat_latest_user_payload(
            &mut prepared,
            "我有发截图吗？".to_string(),
            String::new(),
            &[later_block.clone()],
            &["<attachments>\n<attachment index=\"1\">path: {Assistant Space}/downloads/a.png</attachment>\n</attachments>".to_string()],
            LatestUserExtraBlocksMode::Append,
            None,
            None,
        );

        assert_eq!(prepared.latest_user_extra_blocks.len(), 2);
        assert_eq!(prepared.latest_user_extra_blocks[0], memory_block);
        assert_eq!(prepared.latest_user_extra_blocks[1], later_block);
        assert_eq!(prepared.latest_user_trailing_blocks.len(), 1);
        assert_eq!(
            prepared.latest_user_extra_text.matches("[id:959]").count(),
            1
        );

        let blocks = prepared_prompt_latest_user_text_blocks(&prepared);
        assert_eq!(blocks.len(), 3);
        assert!(blocks[0].starts_with("<system-reminder>"));
        assert!(blocks[0].contains(&memory_block));
        assert!(blocks[0].contains(&later_block));
        assert!(blocks[0].ends_with("</system-reminder>"));
        assert_eq!(blocks[1], "我有发截图吗？");
        assert!(blocks[2].starts_with("<attachments>"));
    }

    #[test]
    fn finalize_system_prompt_with_manager_should_reuse_cached_core_prompt_blocks() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-manager-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let conversation = build_test_conversation(Vec::new());
        let system_blocks = vec!["<runtime block>\n测试块\n</runtime block>".to_string()];
        let cache_key = build_agent_system_prompt_cache_key(
            Some(&state),
            &agent,
            "zh-CN",
        );
        {
            let mut cache = cache_lock_recover(
                "agent_system_prompt_cache",
                agent_system_prompt_cache(),
            );
            cache.remove(&cache_key);
        }

        let first = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&ApiConfig::default()),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "核心 system prompt",
            None,
            Some("<terminal env>\n当前 shell: PowerShell\n</terminal env>"),
            &system_blocks,
            None,
        );
        let second = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&ApiConfig::default()),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "核心 system prompt",
            None,
            Some("<terminal env>\n当前 shell: PowerShell\n</terminal env>"),
            &system_blocks,
            None,
        );

        assert_eq!(first, second);
        assert!(first.contains("核心 system prompt"));
        assert!(first.contains("当前 shell: PowerShell"));
        let cache = cache_lock_recover(
            "agent_system_prompt_cache",
            agent_system_prompt_cache(),
        );
        assert!(cache.contains_key(&cache_key));
    }

    #[test]
    fn conversation_environment_prompt_snapshot_should_hit_cache_for_same_signature() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-environment-cache-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(Vec::new());
        let terminal_block = "<shell workspace>\n运行环境块\n</shell workspace>";
        let runtime_blocks = vec!["<workspace agents>\n项目约束块\n</workspace agents>".to_string()];
        let im_blocks = vec!["<remote im runtime activation>\nIM 激活块\n</remote im runtime activation>".to_string()];

        let cache_key = build_conversation_environment_prompt_cache_key(
            Some(&state),
            &conversation,
            "chat",
        );
        {
            let mut cache = cache_lock_recover(
                "conversation_environment_prompt_cache",
                conversation_environment_prompt_cache(),
            );
            cache.remove(&cache_key);
        }

        let first = get_or_build_conversation_environment_prompt_snapshot(
            Some(&state),
            &conversation,
            "chat",
            Some(terminal_block),
            &runtime_blocks,
            &im_blocks,
        );
        let second = get_or_build_conversation_environment_prompt_snapshot(
            Some(&state),
            &conversation,
            "chat",
            Some(terminal_block),
            &runtime_blocks,
            &im_blocks,
        );

        assert_eq!(first.runtime_blocks, second.runtime_blocks);
        assert_eq!(first.im_rule_blocks, second.im_rule_blocks);
        let cache = cache_lock_recover(
            "conversation_environment_prompt_cache",
            conversation_environment_prompt_cache(),
        );
        assert!(cache.contains_key(&cache_key));
    }

    #[test]
    fn conversation_environment_prompt_snapshot_should_rebuild_after_environment_invalidation() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-environment-rebuild-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let conversation = build_test_conversation(Vec::new());
        let mut remote_im_conversation = conversation.clone();
        remote_im_conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        let terminal_block = "<shell workspace>\n运行环境块\n</shell workspace>";
        let flatten_snapshot = |snapshot: &ConversationEnvironmentPromptSnapshot| {
            snapshot
                .runtime_blocks
                .iter()
                .chain(snapshot.im_rule_blocks.iter())
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };

        let normal = get_or_build_conversation_environment_prompt_snapshot(
            Some(&state),
            &conversation,
            "chat",
            Some(terminal_block),
            &[],
            &[],
        );
        mark_prompt_cache_rebuild_for_system_environment_by_conversation(
            &state,
            &conversation.id,
        );
        let remote = get_or_build_conversation_environment_prompt_snapshot(
            Some(&state),
            &remote_im_conversation,
            "chat",
            Some(terminal_block),
            &[],
            &[],
        );

        let normal_text = flatten_snapshot(&normal);
        let remote_text = flatten_snapshot(&remote);
        assert_ne!(normal_text, remote_text);
        assert!(!normal_text.contains("联系人是特殊用户"));
        assert!(remote_text.contains("联系人是特殊用户"));
    }

    #[test]
    fn system_source_invalidation_should_not_dirty_conversation_environment_cache() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-system-source-dirty-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let conversation = build_test_conversation(Vec::new());
        let cache_key = build_conversation_environment_prompt_cache_key(
            Some(&state),
            &conversation,
            "chat",
        );
        let _ = get_or_build_conversation_environment_prompt_snapshot(
            Some(&state),
            &conversation,
            "chat",
            Some("<shell workspace>\n运行环境块\n</shell workspace>"),
            &[],
            &[],
        );

        mark_prompt_cache_rebuild_for_system_sources_by_agents(&state, &[agent.id.clone()]);

        let cache = cache_lock_recover(
            "conversation_environment_prompt_cache",
            conversation_environment_prompt_cache(),
        );
        let entry = cache.get(&cache_key).expect("environment cache entry");
        assert!(entry.dirty_reason.is_none());
    }

    #[test]
    fn system_environment_invalidation_should_not_dirty_core_prompt_cache() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-system-environment-dirty-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let conversation = build_test_conversation(Vec::new());
        let cache_key = build_agent_system_prompt_cache_key(
            Some(&state),
            &agent,
            "zh-CN",
        );
        let _ = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&ApiConfig::default()),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "核心 system prompt",
            None,
            Some("<terminal env>\n当前 shell: PowerShell\n</terminal env>"),
            &[],
            None,
        );

        mark_prompt_cache_rebuild_for_system_environment_by_conversation(
            &state,
            &conversation.id,
        );

        let cache = cache_lock_recover(
            "agent_system_prompt_cache",
            agent_system_prompt_cache(),
        );
        let entry = cache.get(&cache_key).expect("core prompt cache entry");
        assert!(entry.dirty_reason.is_none());
    }

    #[test]
    fn finalize_system_prompt_with_manager_should_keep_tool_runtime_and_im_order() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-order-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let mut conversation = build_test_conversation(Vec::new());
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        let system_blocks = vec![
            "<skill usage>\n技能索引块\n</skill usage>".to_string(),
            "<workspace agents>\n项目约束块\n</workspace agents>".to_string(),
            "<todo guide>\nTodo 说明块\n</todo guide>".to_string(),
            "<remote im runtime activation>\nIM 激活块\n</remote im runtime activation>".to_string(),
        ];

        let prompt = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&ApiConfig::default()),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "固定系统块",
            None,
            Some("<shell workspace>\n运行环境块\n</shell workspace>"),
            &system_blocks,
            None,
        );

        let fixed_index = prompt.find("固定系统块").expect("fixed block");
        let tools_index = prompt.find("<tools>").expect("tools container");
        let task_index = prompt.find("用户给出明确的延后执行").expect("task rule line");
        let clarify_index = prompt
            .find("在需要用户做出关键决策时")
            .expect("question rule line");
        let todo_index = prompt.find("这一轮要动手").expect("todo rule line");
        let runtime_index = prompt.find("运行环境块").expect("runtime block");
        let remote_contact_index = prompt
            .find("联系人是特殊用户")
            .expect("remote im contact rules");

        assert!(fixed_index < tools_index);
        assert!(tools_index < task_index);
        assert!(task_index < clarify_index);
        assert!(clarify_index < todo_index);
        assert!(todo_index < runtime_index);
        assert!(runtime_index < remote_contact_index);
        assert!(!prompt.contains("技能索引块"));
        assert!(!prompt.contains("Todo 说明块"));
        assert!(!prompt.contains("项目约束块"));
        assert!(!prompt.contains("IM 激活块"));
    }

    #[test]
    fn finalize_system_prompt_with_manager_should_skip_remote_contact_rules_for_normal_chat() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-im-skip-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let conversation = build_test_conversation(Vec::new());
        let system_blocks = vec![
            "<remote im runtime activation>\nIM 激活块\n</remote im runtime activation>".to_string(),
        ];

        let prompt = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&ApiConfig::default()),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "固定系统块",
            None,
            Some("<shell workspace>\n运行环境块\n</shell workspace>"),
            &system_blocks,
            None,
        );

        assert!(!prompt.contains("联系人是特殊用户"));
        assert!(!prompt.contains("IM 激活块"));
    }

    #[test]
    fn finalize_system_prompt_with_manager_should_skip_disabled_builtin_tool_rules() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-tool-filter-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let mut agent = default_agent();
        agent.permission_control = AgentPermissionControl {
            enabled: true,
            mode: "blacklist".to_string(),
            builtin_tool_names: vec!["write".to_string()],
            skill_names: Vec::new(),
            mcp_tool_names: Vec::new(),
        };
        let conversation = build_test_conversation(Vec::new());
        let api = ApiConfig::default();

        let prompt = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&api),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "固定系统块",
            None,
            None,
            &[],
            None,
        );

        assert!(prompt.contains("这一轮要动手"));
        assert!(prompt.contains("<tools>"));
        assert!(!prompt.contains("<apply_patch>"));
    }

    #[test]
    fn finalize_system_prompt_with_manager_should_ignore_api_tool_switches() {
        let llm_workspace_path = std::env::temp_dir().join(format!(
            "easy-call-ai-prompt-api-independent-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path);
        let agent = default_agent();
        let conversation = build_test_conversation(Vec::new());

        let mut api_enabled = ApiConfig::default();
        api_enabled.enable_tools = true;
        let mut api_disabled = api_enabled.clone();
        api_disabled.id = "api-2".to_string();
        api_disabled.enable_tools = false;

        let prompt_enabled = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&api_enabled),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "固定系统块",
            None,
            None,
            &[],
            None,
        );
        let prompt_disabled = finalize_system_prompt_with_manager(
            Some(&state),
            "chat",
            &conversation,
            &agent,
                &[agent.clone()],
            Some(&api_disabled),
            Some(("测试用户", "")),
            "default",
            "zh-CN",
            "固定系统块",
            None,
            None,
            &[],
            None,
        );

        assert_eq!(prompt_enabled, prompt_disabled);
    }
}