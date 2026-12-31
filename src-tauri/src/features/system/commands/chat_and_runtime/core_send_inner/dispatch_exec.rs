// ==================== 调度执行器（状态 3~6） ====================
//
// 这一段只做一件事：把原来长在 `send_chat_message_inner` 函数体里的执行上下文
// 收进 `DispatchExec`，让状态机钩子能按状态调进来。
//
// 搬家口径：判据、顺序、日志字段一律原样，不做顺手重构。

/// 读请求快照（只读）。
///
/// 原 `build_prepare_snapshot_read_only` 闭包，逐行照搬；闭包捕获的两个
/// 「运行时会话」参数改成显式入参，因为预加载段与状态 3 都调它。
fn read_prepare_snapshot_read_only(
    state: &AppState,
    data: &AppData,
    runtime_agents: &[AgentProfile],
    selected_api: &ApiConfig,
    effective_agent_id: &str,
    runtime_conversation_id_for_prepare: Option<&str>,
    runtime_conversation_for_prepare: &Conversation,
    requested_conversation_id_for_build: Option<&str>,
) -> Result<Option<ConversationPrepareSnapshot>, String> {
    let Some(resolved) = conversation_service_v2().resolve_prompt_prepare_conversation_read_only(
        state,
        data,
        &state.data_path,
        runtime_conversation_id_for_prepare,
        runtime_conversation_for_prepare,
        selected_api,
        effective_agent_id,
        requested_conversation_id_for_build,
    )?
    else {
        return Ok(None);
    };
    Ok(Some(ConversationPrepareSnapshot {
        agents: runtime_agents.to_vec(),
        user_name: resolved.user_name,
        user_intro: resolved.user_intro,
        storage_conversation_before: resolved.conversation_before.clone(),
        prompt_conversation_before: trim_conversation_for_prompt_request(
            &resolved.conversation_before,
        ),
        is_remote_im_contact_conversation: resolved.is_remote_im_contact_conversation,
        remote_im_contact_processing_mode: resolved.remote_im_contact_processing_mode,
        is_runtime_conversation: resolved.is_runtime_conversation,
        runtime_conversation_id: runtime_conversation_id_for_prepare.map(ToOwned::to_owned),
    }))
}

/// 读指定会话的快照（只读）；side_chat 的目录与权限从父会话实时读。
///
/// 原 `build_prepare_snapshot_for_requested_conversation_read_only` 闭包。
#[allow(clippy::too_many_arguments)]
fn read_prepare_snapshot_for_requested_conversation(
    state: &AppState,
    requested_conversation_id: &str,
    runtime_agents: &[AgentProfile],
    selected_api: &ApiConfig,
    effective_agent_id: &str,
    runtime_conversation_id_for_prepare: Option<&str>,
    runtime_conversation_for_prepare: &Conversation,
    requested_conversation_id_for_build: Option<&str>,
) -> Result<Option<ConversationPrepareSnapshot>, String> {
    if runtime_conversation_id_for_prepare == Some(requested_conversation_id) {
        let mut data = AppData::default();
        data.agents = runtime_agents.to_vec();
        return read_prepare_snapshot_read_only(
            state,
            &data,
            runtime_agents,
            selected_api,
            effective_agent_id,
            runtime_conversation_id_for_prepare,
            runtime_conversation_for_prepare,
            requested_conversation_id_for_build,
        );
    }
    let mut requested_conversation = conversation_service_v2()
        .get_conversation_prompt_context(state, requested_conversation_id)?;
    if conversation_is_archived(&requested_conversation) {
        return Ok(None);
    }
    if requested_conversation.conversation_kind.trim() == CONVERSATION_KIND_SIDE_CHAT {
        if let Some(parent_conversation_id) = requested_conversation
            .parent_conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let parent = conversation_service_v2()
                .get_conversation_metadata_record(state, parent_conversation_id)?;
            // side_chat 的模型固化在自身元数据；目录与权限属于父会话能力，发送时实时读取。
            requested_conversation.shell_workspace_path = parent.shell_workspace_path;
            requested_conversation.shell_workspaces = parent.shell_workspaces;
            requested_conversation.shell_autonomous_mode = parent.shell_autonomous_mode;
            requested_conversation.shell_work_mode = parent.shell_work_mode.clone();
            requested_conversation.shell_work_branch =
                normalize_shell_work_branch_text(&parent.shell_work_branch);
        }
    }
    let mut data = AppData::default();
    data.agents = runtime_agents.to_vec();
    data.conversations.push(requested_conversation);
    read_prepare_snapshot_read_only(
        state,
        &data,
        runtime_agents,
        selected_api,
        effective_agent_id,
        runtime_conversation_id_for_prepare,
        runtime_conversation_for_prepare,
        requested_conversation_id_for_build,
    )
}

/// 读主会话快照（只读）；委托与远程联系人会话不构建。
///
/// 原 `build_prepare_snapshot_for_main_conversation_read_only` 闭包。
#[allow(clippy::too_many_arguments)]
fn read_prepare_snapshot_for_main_conversation(
    state: &AppState,
    main_conversation_id: &str,
    runtime_agents: &[AgentProfile],
    selected_api: &ApiConfig,
    effective_agent_id: &str,
    runtime_conversation_id_for_prepare: Option<&str>,
    runtime_conversation_for_prepare: &Conversation,
    requested_conversation_id_for_build: Option<&str>,
) -> Result<Option<ConversationPrepareSnapshot>, String> {
    let main_conversation_meta =
        conversation_service_v2().get_conversation_meta(state, main_conversation_id)?;
    if main_conversation_meta.status.trim() == "archived"
        || main_conversation_meta
            .archived_at
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some()
        || main_conversation_meta.conversation_kind.trim() == CONVERSATION_KIND_DELEGATE
        || main_conversation_meta.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT
    {
        return Ok(None);
    }
    read_prepare_snapshot_for_requested_conversation(
        state,
        main_conversation_id,
        runtime_agents,
        selected_api,
        effective_agent_id,
        runtime_conversation_id_for_prepare,
        runtime_conversation_for_prepare,
        requested_conversation_id_for_build,
    )
}

/// 阶段日志与工作状态广播。
///
/// 原 `send_chat_message_inner` 里那组闭包（`should_record_chat_stage` /
/// `describe_chat_stage` / `emit_conversation_work_status` / `log_chat_stage` /
/// `flush_chat_timeline`），逐行照搬；闭包捕获的 `chat_started_at`、`stage_timeline`
/// 以及两个广播用 id 变成字段。
#[expect(dead_code)]
impl DispatchExec {
    fn should_record_chat_stage(&self, stage: &str) -> bool {
        matches!(
            stage,
            "send_chat_message_inner.start"
                | "runtime_and_session_ready"
                | "run.begin"
                | "attachments_processed"
                | "prepare_context.begin"
                | "prepare_context.conversation_lock_wait_done"
                | "prepare_context.skill_snapshot_ready"
                | "prepare_context.workspace_agents_ready"
                | "prepare_context.todo_guide_ready"
                | "prepare_context.im_runtime_ready"
                | "prepare_context.attachment_hints_ready"
                | "prepare_context.overrides_built"
                | "prepare_context.terminal_block_ready"
                | "prepare_context.prompt_build_begin"
                | "prepare_context.prompt_fixed_system_ready"
                | "prepare_context.prompt_conversation_payload_ready"
                | "prepare_context.prompt_system_cache_hit"
                | "prepare_context.prompt_system_cache_rebuilt"
                | "prepare_context.prompt_system_finalize_ready"
                | "prepare_context.prompt_built"
                | "prepare_context.prompt_tokens_estimated"
                | "prepare_context.done"
                | "pre_send_compaction_checked"
                | "prompt_ready"
                | "model_reply_ready"
                | "assistant_final_append.start"
                | "assistant_final_append.finish"
                | "assistant_message_persist_scheduled"
                | "send_chat_message_inner.finish"
        ) || stage.starts_with("model_request.start[")
            || stage.starts_with("model_request.finish[")
    }

    fn describe_chat_stage(&self, stage: &str) -> String {
        let title = if stage == "send_chat_message_inner.start" {
            "开始发送消息".to_string()
        } else if stage == "runtime_and_session_ready" {
            "运行时与会话准备完成".to_string()
        } else if stage == "run.begin" {
            "进入执行阶段".to_string()
        } else if stage == "attachments_processed" {
            "附件处理完成".to_string()
        } else if stage == "prepare_context.begin" {
            "开始准备请求上下文".to_string()
        } else if stage == "prepare_context.conversation_lock_wait_done" {
            "会话锁等待完成".to_string()
        } else if stage == "prepare_context.skill_snapshot_ready" {
            "技能快照准备完成".to_string()
        } else if stage == "prepare_context.workspace_agents_ready" {
            "AGENTS 注入准备完成".to_string()
        } else if stage == "prepare_context.todo_guide_ready" {
            "Todo 指南准备完成".to_string()
        } else if stage == "prepare_context.im_runtime_ready" {
            "IM 运行块准备完成".to_string()
        } else if stage == "prepare_context.attachment_hints_ready" {
            "附件提示块准备完成".to_string()
        } else if stage == "prepare_context.overrides_built" {
            "提示词附加块准备完成".to_string()
        } else if stage == "prepare_context.terminal_block_ready" {
            "终端环境块准备完成".to_string()
        } else if stage == "prepare_context.prompt_build_begin" {
            "开始生成提示词主结构".to_string()
        } else if stage == "prepare_context.prompt_fixed_system_ready" {
            "主结构前置整理完成".to_string()
        } else if stage == "prepare_context.prompt_conversation_payload_ready" {
            "对话侧提示词生成完成".to_string()
        } else if stage == "prepare_context.prompt_system_cache_hit" {
            "系统提示词缓存命中".to_string()
        } else if stage == "prepare_context.prompt_system_cache_rebuilt" {
            "系统提示词缓存重建完成".to_string()
        } else if stage == "prepare_context.prompt_system_finalize_ready" {
            "系统提示词收口完成".to_string()
        } else if stage == "prepare_context.prompt_built" {
            "提示词主结构生成完成".to_string()
        } else if stage == "prepare_context.prompt_tokens_estimated" {
            "提示词 token 估算完成".to_string()
        } else if stage == "prepare_context.done" {
            "请求上下文准备完成".to_string()
        } else if stage == "pre_send_compaction_checked" {
            "发送前压缩检查完成".to_string()
        } else if stage == "prompt_ready" {
            "提示词准备完成".to_string()
        } else if stage.starts_with("model_request.start[") {
            "模型请求开始".to_string()
        } else if stage.starts_with("model_request.finish[") {
            "模型请求完成".to_string()
        } else if stage == "model_reply_ready" {
            "模型回复已就绪".to_string()
        } else if stage == "assistant_final_append.start" {
            "final assistant 写入开始".to_string()
        } else if stage == "assistant_final_append.finish" {
            "final assistant 写入完成".to_string()
        } else if stage == "assistant_message_persist_scheduled" {
            "助理消息持久化已调度".to_string()
        } else if stage == "send_chat_message_inner.finish" {
            "发送消息结束".to_string()
        } else {
            "未命名阶段".to_string()
        };
        title
    }

    fn emit_conversation_work_status(&self, status: &str) {
        let conversation_id = self.conversation_id_for_work_status.trim();
        if conversation_id.is_empty() {
            return;
        }
        if let Some(app_handle) = self
            .state
            .app_handle
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
        {
            // 表头运行态徽标三个窗口都显示，三个常驻窗口都要收
            window_event_routing::emit_to_audience(&app_handle, "conversation_work_status", serde_json::json!({
                "conversationId": conversation_id,
                "requestId": self.request_id_for_work_status,
                "status": status
            }));
        }
    }

    /// `run` 段用的阶段日志：与 `log_chat_stage` 是同一个时间线上的同一份写入逻辑。
    ///
    /// 原来函数体里有两个闭包（`log_chat_stage` / `log_run_stage`），各自 clone 了一份
    /// 时间线句柄但写的是同一个 `Arc`；这里保留两个方法名，写入目标仍是同一个字段。
    fn log_run_stage(&self, stage: &str) {
        if !self.should_record_chat_stage(stage) {
            return;
        }
        let elapsed_ms = self
            .chat_started_at
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        if let Ok(mut timeline) = self.stage_timeline.lock() {
            let since_prev_ms = timeline
                .last()
                .map(|last| elapsed_ms.saturating_sub(last.elapsed_ms))
                .unwrap_or(elapsed_ms);
            timeline.push(LlmRoundLogStage {
                stage: stage.to_string(),
                elapsed_ms,
                since_prev_ms,
                detail: None,
            });
        }
    }

    fn log_chat_stage(&self, stage: &str) {
        if !self.should_record_chat_stage(stage) {
            return;
        }
        let elapsed_ms = self
            .chat_started_at
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        if let Ok(mut timeline) = self.stage_timeline.lock() {
            let since_prev_ms = timeline
                .last()
                .map(|last| elapsed_ms.saturating_sub(last.elapsed_ms))
                .unwrap_or(elapsed_ms);
            timeline.push(LlmRoundLogStage {
                stage: stage.to_string(),
                elapsed_ms,
                since_prev_ms,
                detail: None,
            });
        }
    }

    fn flush_chat_timeline(&self, reason: &str) {
        let Ok(timeline) = self.stage_timeline.lock() else {
            return;
        };
        if timeline.is_empty() {
            return;
        }
        let summary = timeline
            .iter()
            .map(|item| {
                format!(
                    "{}:{}ms（较上阶段 +{}ms）",
                    self.describe_chat_stage(&item.stage),
                    item.elapsed_ms,
                    item.since_prev_ms
                )
            })
            .collect::<Vec<_>>()
            .join(" | ");
        runtime_log_info(format!("[聊天] 汇总 原因={} 阶段={}", reason, summary));
    }
}

fn is_qq_guild_activation(source: &RemoteImActivationSource) -> bool {
    source.platform == RemoteImPlatform::QqOfficial && source.remote_contact_type.trim() == "guild"
}

// 只传展示名称、简介和本频道有效职责。人格的私有系统指令、常驻技能和本机资料不公开。
fn qq_guild_public_preamble(
    agent: &AgentProfile,
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
) -> String {
    let identity = format!("你是{}。{}", agent.name.trim(), agent.summary.trim());
    [
        prompt_xml_block("identity", identity),
        prompt_xml_block("guild_guidance", qq_scene_guidance(channel, contact)),
        build_human_interface_environment_block(Some("guild"), false),
    ]
    .into_iter()
    .filter(|block| !block.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n")
}

// 顶层频道共用会话，但存量历史、摘要、画像、工具结果和工作区没有板块归属。
// 不走通用提示拼装或其缓存，连最新消息也只取调度器本轮获准事件中的文字。
fn qq_guild_round_prompt(
    conversation_id: &str,
    events: &[ChatPendingEvent],
    sources: &[RemoteImActivationSource],
) -> Result<Option<PreparedPrompt>, String> {
    if !sources.iter().any(is_qq_guild_activation) {
        // 本机管理指令没有远端来源，即使会话里有频道历史，也沿用本机上下文。
        return Ok(None);
    }
    let [source] = sources else {
        return Err("本轮 QQ 频道消息来源不唯一，无法分板块回答。".to_string());
    };
    let board = source.qq_board_id.as_deref().filter(|id| !id.is_empty())
        .ok_or("本轮 QQ 频道消息缺少来源板块。")?;
    let mut lines = Vec::new();
    let mut last_message_id = None;
    for event in events.iter().filter(|event| event.activate_assistant) {
        let sender = qq_queue_sender(event).ok_or("QQ 频道消息与其他来源混在了同一轮。")?;
        if event.conversation_id != conversation_id
            || sender.channel_id != source.channel_id
            || sender.remote_contact_id != source.remote_contact_id
            || qq_guild_event_board(event) != Some(board)
        {
            return Err("本轮 QQ 频道消息与来源板块不一致。".to_string());
        }
        let message_id = sender.platform_message_id.as_deref().map(str::trim)
            .filter(|id| !id.is_empty()).ok_or("本轮 QQ 频道消息缺少消息 ID。")?;
        for message in &event.messages {
            if message.role != "user"
                || message_origin_string(message, "kind") != Some("remote_im")
                || message_origin_string(message, "platform") != Some("qq_official")
                || message_origin_string(message, "channel_id") != Some(source.channel_id.as_str())
                || message_origin_string(message, "contact_type") != Some("guild")
                || message_origin_string(message, "contact_id") != Some(source.remote_contact_id.as_str())
                || message_origin_string(message, "sender_id") != Some(sender.sender_id.as_str())
                || message_origin_string(message, "platform_message_id") != Some(message_id)
            {
                return Err("无法确认本轮 QQ 频道消息的来源。".to_string());
            }
            let text = message.parts.iter().filter_map(|part| match part {
                MessagePart::Text { text, .. } if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            }).collect::<Vec<_>>().join("\n");
            if !text.is_empty() {
                lines.push(format!("{}：{text}", sender.sender_name));
                last_message_id = Some(message_id);
            }
        }
    }
    if lines.is_empty() || last_message_id != source.qq_message_id.as_deref() {
        return Err("没有与本轮 QQ 频道来源匹配的文字消息。".to_string());
    }
    Ok(Some(PreparedPrompt {
        preamble: build_human_interface_environment_block(Some("guild"), false),
        history_messages: Vec::new(),
        latest_user_text: lines.join("\n"),
        latest_user_meta_text: format!("guild: {} · channel: {board}", source.remote_contact_id),
        latest_user_extra_text: String::new(),
        latest_user_extra_blocks: Vec::new(),
        latest_user_trailing_blocks: Vec::new(),
        latest_images: Vec::new(),
        latest_audios: Vec::new(),
    }))
}

/// 状态 3：准备上下文。
///
/// 原 `send_chat_message_inner` 里长度 468 行的 `prepare_request_context` 闭包，
/// 逐行照搬；闭包捕获的外层变量改为从 `self` 读。
///
/// 与原来的一处结构性差异：原闭包把待写库的用户消息写进 loop 内的
/// `pending_user_message_append`，由调用方在闭包返回后取走并 await 落库；
/// 这里写进 `self.pending_user_message_append`，调用方同样在方法返回后取走落库。
/// 写入时机、内容、以及「先准备后落库」的顺序都没有变。
impl DispatchExec {
    async fn prepare_context(
        &mut self,
        persist_user_message: bool,
        events: &[ChatPendingEvent],
    ) -> Result<(), String> {
        self.log_run_stage("prepare_context.begin");
        let mut normalized_storage_media_for_prompt: Option<(
            Vec<PreparedBinaryPayload>,
            Vec<PreparedBinaryPayload>,
        )> = None;
        let mut snapshot = if let Some(snapshot) = self.preloaded_prepare_snapshot.take() {
            self.log_run_stage("prepare_context.foreground_conversation_ready");
            snapshot
        } else if let Some(requested_conversation_id) = self
            .requested_conversation_id
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            let snapshot = read_prepare_snapshot_for_requested_conversation(
                &self.state,
                requested_conversation_id,
                &self.runtime_agents,
                &self.selected_api,
                &self.effective_agent_id,
                self.runtime_conversation_id_for_prepare.as_deref(),
                &self.runtime_conversation_for_prepare,
                self.requested_conversation_id.as_deref(),
            )?
            .ok_or_else(|| format!("指定会话不存在或不可用：{requested_conversation_id}"))?;
            self.log_run_stage("prepare_context.foreground_conversation_ready");
            snapshot
        } else if let Some(main_conversation_id) = self
            .runtime_main_conversation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let snapshot = read_prepare_snapshot_for_main_conversation(
                &self.state,
                main_conversation_id,
                &self.runtime_agents,
                &self.selected_api,
                &self.effective_agent_id,
                self.runtime_conversation_id_for_prepare.as_deref(),
                &self.runtime_conversation_for_prepare,
                self.requested_conversation_id.as_deref(),
            )?
            .ok_or_else(|| format!("系统通知会话不存在或不可用：{main_conversation_id}"))?;
            self.log_run_stage("prepare_context.foreground_conversation_ready");
            snapshot
        } else {
            runtime_log_warn(format!(
                "[聊天] 缺少 conversation_id 且未找到系统通知会话，拒绝构建请求上下文"
            ));
            return Err("缺少 conversation_id".to_string());
        };
        self.log_run_stage("prepare_context.conversation_snapshot_ready");
        if !self.trigger_only
            && conversation_is_system_notification(&snapshot.prompt_conversation_before)
        {
            runtime_log_warn(format!("[聊天] 拒绝 原因=系统通知会话不支持发言"));
            return Err("系统通知会话不支持发言。".to_string());
        }
        self.log_run_stage("prepare_context.archive_summary_ready");
        self.log_run_stage("prepare_context.prompt_conversation_ready");
        self.log_run_stage("prepare_context.base_context_ready");
        let current_agent = snapshot
            .agents
            .iter()
            .find(|agent| agent.id == self.effective_agent_id.as_str() && !agent.is_built_in_user)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "执行人格解析出的人格不可用：agent_id={}",
                    self.effective_agent_id
                )
            })?;
        let mut guild_prompt = qq_guild_round_prompt(
            &snapshot.storage_conversation_before.id,
            events,
            &self.remote_im_activation_sources,
        )?;
        if let Some(prompt) = guild_prompt.as_mut() {
            if !self.trigger_only {
                return Err("QQ 频道远端轮只接受本轮入队消息。".to_string());
            }
            let id = &snapshot.storage_conversation_before.id;
            // 按会话当前绑定拿频道覆盖项，不从入站正文、会话历史或人格系统指令中提取。
            let contact = remote_im_contact_bound_to_conversation(&self.state, id)?
                .ok_or("当前会话已解除 QQ 频道绑定。")?;
            let channel = remote_im_channel_by_id(&self.app_config, &contact.channel_id)
                .ok_or("当前 QQ 频道的机器人不存在。")?;
            qq_check_remote_source(channel, &contact, id, &self.remote_im_activation_sources[0])?;
            prompt.preamble = qq_guild_public_preamble(&current_agent, channel, &contact);
            // 不让发送前压缩、工具续调或候选切换从共享会话重建提示。
            self.runtime_context.remote_im_dynamic_boundary = true;
            let mut isolated = build_conversation_record(
                &self.selected_api.id,
                &current_agent.id,
                "",
                CONVERSATION_KIND_REMOTE_IM_CONTACT,
                None,
                None,
            );
            isolated.id = snapshot.storage_conversation_before.id.clone();
            snapshot.storage_conversation_before = isolated;
        }
        let is_delegate_conversation = snapshot.prompt_conversation_before.conversation_kind.trim()
            == CONVERSATION_KIND_DELEGATE;
        let requested_plan_mode_enabled = guild_prompt.is_none() &&
            get_conversation_plan_mode_enabled(
                &self.state,
                &snapshot.prompt_conversation_before.id,
            )
            .unwrap_or(false);
        let mut storage_conversation = if self.trigger_only {
            snapshot.storage_conversation_before.clone()
        } else if !persist_user_message {
            snapshot.storage_conversation_before.clone()
        } else {
            let mut storage_api = self.selected_api.clone();
            storage_api.enable_image = true;
            storage_api.enable_audio = true;
            let mut storage_payload = self.input.payload.clone();
            if let Some(display_text) = self.input.payload.display_text.as_deref() {
                storage_payload.text = Some(display_text.trim().to_string());
            }
            let user_parts = build_user_parts(&self.state, &storage_payload, &storage_api)?;
            let storage_image_saved_paths = storage_payload
                .images
                .as_ref()
                .map(|items| {
                    items
                        .iter()
                        .map(|item| item.saved_path.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let storage_audio_saved_paths = storage_payload
                .audios
                .as_ref()
                .map(|items| {
                    items
                        .iter()
                        .map(|item| item.saved_path.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            // 附件二进制准备含同步文件读取与图片编码，用 block_in_place 执行，
            // 将当前 worker 标记为 blocking，其他任务可调度到别的线程，避免卡死 executor。
            normalized_storage_media_for_prompt = Some(tokio::task::block_in_place(|| {
                build_prepared_binary_payloads_from_message_parts(
                    &user_parts,
                    &storage_image_saved_paths,
                    &storage_audio_saved_paths,
                )
            }));
            let mut user_provider_meta =
                provider_meta_without_legacy_attachments(self.input.payload.provider_meta.clone());
            if let Some(request_id) = self
                .runtime_context
                .request_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let mut meta = user_provider_meta.unwrap_or_else(|| serde_json::json!({}));
                if !meta.is_object() {
                    meta = serde_json::json!({});
                }
                if let Some(obj) = meta.as_object_mut() {
                    obj.insert("requestId".to_string(), Value::String(request_id.to_string()));
                }
                user_provider_meta = Some(meta);
            }
            let recall_payload = if is_delegate_conversation {
                UserMessageRecallPayload::default()
            } else {
                let draft_message = ChatMessage {
                    id: String::new(),
                    role: "user".to_string(),
                    created_at: String::new(),
                    speaker_agent_id: None,
                    parts: user_parts.clone(),
                    extra_text_blocks: self
                        .input
                        .payload
                        .extra_text_blocks
                        .clone()
                        .unwrap_or_default(),
                    provider_meta: None,
                    tool_call: None,
                    mcp_call: None,
                    meme_annotations: None,
                };
                with_memory_lock(&self.state, "prepare_context_user_message_recall", || {
                    collect_recall_payload_for_user_message(
                        &self.state.data_path,
                        &snapshot.agents,
                        &current_agent.id,
                        &draft_message,
                    )
                })?
            };
            if !recall_payload.stored_ids.is_empty() {
                write_retrieved_memory_ids_into_provider_meta(
                    &mut user_provider_meta,
                    &recall_payload.stored_ids,
                );
            }
            self.log_run_stage("prepare_context.memory_recall_done");
            let now = now_iso();
            // 会话草稿转正：草稿发出第一句话即清除标记转为普通会话。
            // is_draft=false 的存储写回与备用草稿创建统一收敛在 append_user_message
            // （任何用户消息写入都立刻转正），此处只更新内存快照供后续流程使用。
            if !snapshot.is_runtime_conversation && snapshot.storage_conversation_before.is_draft {
                snapshot.storage_conversation_before.is_draft = false;
            }
            let user_message_id = Uuid::new_v4().to_string();
            let git_ghost_snapshot_record = if snapshot.is_runtime_conversation {
                None
            } else {
                tauri::async_runtime::block_on(
                    git_ghost_snapshot::create_main_workspace_git_ghost_snapshot_record(
                        &self.state,
                        &snapshot.storage_conversation_before,
                        &user_message_id,
                    ),
                )
            };
            if let Some(record) = git_ghost_snapshot_record {
                if let Err(err) = git_ghost_snapshot::write_git_snapshot_record_into_provider_meta(
                    &mut user_provider_meta,
                    &record,
                ) {
                    runtime_log_error(format!(
                        "[系统] 失败 阶段=write_provider_meta 错误={}",
                        err
                    ));
                }
            }
            let user_message = ChatMessage {
                id: user_message_id,
                role: "user".to_string(),
                created_at: now.clone(),
                speaker_agent_id: Some(
                    self.input
                        .speaker_agent_id
                        .clone()
                        .unwrap_or_else(|| USER_PERSONA_ID.to_string()),
                ),
                parts: user_parts,
                extra_text_blocks: self
                    .input
                    .payload
                    .extra_text_blocks
                    .clone()
                    .unwrap_or_default(),
                provider_meta: user_provider_meta,
                tool_call: None,
                mcp_call: None,
                meme_annotations: None,
            };
            let updated_conversation = append_user_message_to_conversation(
                &self.state,
                snapshot.storage_conversation_before.clone(),
                user_message.clone(),
                &now,
            );
            self.log_run_stage("prepare_context.user_message_composed");
            if snapshot.is_runtime_conversation {
                delegate_runtime_thread_conversation_update(
                    &self.state,
                    snapshot.runtime_conversation_id.as_deref().unwrap_or_default(),
                    updated_conversation.clone(),
                )?;
                self.log_run_stage("prepare_context.user_message_committed");
                updated_conversation
            } else {
                let mut updated_conversation = updated_conversation;
                for memory_id in &recall_payload.raw_ids {
                    updated_conversation.memory_recall_table.push(memory_id.clone());
                }
                self.pending_user_message_append = Some(UserMessageAppendInput {
                    conversation_id: snapshot.storage_conversation_before.id.clone(),
                    message: user_message.clone(),
                    memory_recall_ids: recall_payload.raw_ids.clone(),
                });
                self.log_run_stage("prepare_context.user_message_committed");
                self.log_run_stage("prepare_context.state_persist_scheduled");
                updated_conversation
            }
        };
        let latest_user_message_for_title =
            conversation_real_user_message_texts(&storage_conversation)
                .into_iter()
                .last()
                .unwrap_or_default();
        if conversation_kind_is_local_main_chat(&storage_conversation.conversation_kind)
            && !conversation_is_remote_im_contact(&storage_conversation)
            && !latest_user_message_for_title.trim().is_empty()
        {
            let chapters_empty = conversation_service_v2()
                .get_conversation_meta(&self.state, &storage_conversation.id)
                .map(|meta| meta.chapters.is_empty())
                .unwrap_or(false);
            if chapters_empty {
                if let Some(seed_message) = storage_conversation.messages.iter().find(|message| {
                    summary_context_message_kind(message)
                        .map(is_summary_context_message_kind)
                        .unwrap_or(false)
                }) {
                    let seed_title = summary_context_message_title(seed_message)
                        .unwrap_or_else(|| latest_user_message_for_title.clone());
                    let mark = build_first_summary_chapter_mark(
                        seed_message,
                        &seed_title,
                        Some(latest_user_message_for_title.as_str()),
                    );
                    if let Err(err) = conversation_service_v2().append_conversation_chapter_mark(
                        &self.state,
                        &storage_conversation.id,
                        mark,
                    ) {
                        runtime_log_warn(format!(
                            "[聊天] 写入首条摘要章节标记失败 conversation_id={} 错误={}",
                            storage_conversation.id, err
                        ));
                    }
                }
            }
        }
        if should_schedule_conversation_auto_title_generation(
            &storage_conversation,
            &latest_user_message_for_title,
        ) {
            spawn_conversation_auto_title_generation(
                self.state.clone(),
                storage_conversation.id.clone(),
                latest_user_message_for_title,
            );
        }
        let mut conversation = trim_conversation_for_prompt_request(&storage_conversation);
        conversation.agent_id = self.effective_agent_id.clone();
        // 计划模式只看当前块最后一条状态标记与会话目标状态：不一致才追加内部消息。
        let plan_mode_transition_messages = build_plan_mode_transition_messages(
            &current_agent.id,
            &conversation.messages,
            requested_plan_mode_enabled,
            &now_iso(),
        );
        if !plan_mode_transition_messages.is_empty() {
            let insert_at = conversation
                .messages
                .iter()
                .rposition(|message| {
                    message.role.trim() == "user" && !is_internal_plan_mode_message(message)
                })
                .unwrap_or(conversation.messages.len());
            conversation
                .messages
                .splice(insert_at..insert_at, plan_mode_transition_messages.clone());
            if snapshot.is_runtime_conversation {
                let mut updated = storage_conversation.clone();
                updated.messages.extend(plan_mode_transition_messages);
                delegate_runtime_thread_conversation_update(
                    &self.state,
                    snapshot.runtime_conversation_id.as_deref().unwrap_or_default(),
                    updated,
                )?;
            } else {
                conversation_service_v2()
                    .append_messages(
                        &self.state,
                        &storage_conversation.id,
                        &plan_mode_transition_messages,
                    )
                    .await?;
            }
        }
        let (mut latest_user_text, effective_images, effective_audios) = if self.trigger_only {
            (
                conversation
                    .messages
                    .iter()
                    .rev()
                    .find(|message| {
                        prompt_role_for_message(message, &current_agent.id).as_deref()
                            == Some("user")
                    })
                    .map(render_prompt_user_text_only)
                    .unwrap_or_default(),
                Vec::new(),
                Vec::new(),
            )
        } else {
            let (prepared_images, prepared_audios) =
                if let Some(prepared_media) = normalized_storage_media_for_prompt.take() {
                    prepared_media
                } else {
                    let latest_user_message = storage_conversation
                        .messages
                        .iter()
                        .rev()
                        .find(|message| {
                            prompt_role_for_message(message, &current_agent.id).as_deref()
                                == Some("user")
                        })
                        .ok_or_else(|| "当前对话没有可供发送的用户消息。".to_string())?;
                    // 历史消息附件读取是同步 IO，用 block_in_place 执行，
                    // 将当前 worker 标记为 blocking，其他任务可调度到别的线程。
                    tokio::task::block_in_place(|| {
                        collect_prompt_media_parts(
                            latest_user_message,
                            Some(&self.state.data_path),
                        )
                    })
                };
            build_effective_prompt_media_from_prepared(
                &self.input.payload,
                &self.selected_api,
                &prepared_images,
                &prepared_audios,
            )?
        };
        let canonical_latest_user_text =
            latest_canonical_user_prompt_text(&storage_conversation, &current_agent.id);
        let used_canonical_latest_user_text = canonical_latest_user_text.is_some();
        if let Some(canonical_latest_user_text) = canonical_latest_user_text {
            latest_user_text = canonical_latest_user_text;
        }
        let todo_enabled = self.selected_api.enable_tools
            && builtin_tool_prompt_rule_allowed_in_origin(
                "update_todo",
                RuntimeToolOriginScope::Unknown,
            );
        let attachment_relative_paths = legacy_attachment_relative_paths_for_prompt(
            &self.input.payload,
            used_canonical_latest_user_text,
        );
        let has_chat_request_extra_blocks = !self.trigger_only
            && (!is_delegate_conversation
                || attachment_relative_paths
                    .iter()
                    .any(|path| !path.trim().is_empty()));
        let chat_overrides = ChatPromptOverrides {
            latest_user_intent: has_chat_request_extra_blocks.then_some(
                LatestUserPayloadIntent::ChatRequest {
                    attachment_relative_paths,
                },
            ),
            todo_tool_enabled: todo_enabled,
            remote_im_activation_sources: self.remote_im_activation_sources.clone(),
            latest_images: (!self.trigger_only).then_some(effective_images.clone()),
            latest_audios: (!self.trigger_only).then_some(effective_audios.clone()),
            ..Default::default()
        };
        self.log_run_stage("prepare_context.overrides_built");
        let prompt_mode = if is_delegate_conversation {
            PromptBuildMode::Delegate
        } else {
            PromptBuildMode::Chat
        };
        let chat_overrides = Some(chat_overrides);
        self.log_run_stage("prepare_context.prompt_build_begin");
        let prepared_prompt = if let Some(prompt) = guild_prompt {
            latest_user_text = prompt.latest_user_text.clone();
            prompt
        } else {
            let mut prompt = build_prepared_prompt_for_mode_with_stage_logger(
                prompt_mode,
                &conversation,
                &current_agent,
                &snapshot.agents,
                &snapshot.user_name,
                &snapshot.user_intro,
                &self.app_config.ui_language,
                Some(&self.state.data_path),
                None,
                None,
                chat_overrides.clone(),
                Some(&self.state),
                Some(&|stage: &str| self.log_run_stage(stage)),
                Some(&self.selected_api),
                Some(&self.resolved_api),
            )?;
            prompt.latest_user_meta_text = append_remote_im_reply_length_to_meta_text(
                &prompt.latest_user_meta_text,
                self.runtime_context.remote_im_reply_length_constraint,
                &self.app_config.ui_language,
            );
            prompt
        };
        self.log_run_stage("prepare_context.prompt_built");
        let remote_im_auto_send_source = resolve_remote_im_auto_send_source(
            &self.state,
            &conversation.id,
            snapshot.is_remote_im_contact_conversation,
        )?;
        // 正文产出即发：无论群聊应答委托还是联系人绑定会话，有激活来源就有发送目标。
        // 单独构造、不挂压缩上下文：动态边界下压缩被禁用，正文仍要每轮发出。
        let remote_im_round_send_target = remote_im_auto_send_source
            .clone()
            .map(|activation_source| RemoteImRoundSendTarget { activation_source });
        let tool_loop_auto_compaction_context = if snapshot.is_runtime_conversation
            || self.runtime_context.remote_im_dynamic_boundary
        {
            None
        } else {
            Some(ToolLoopAutoCompactionContext {
                conversation_id: conversation.id.clone(),
                request_id: self
                    .runtime_context
                    .request_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned),
                assistant_message_id: Some(self.dispatch_assistant_message_id.clone()),
                prompt_mode,
                agent: current_agent.clone(),
                agents: snapshot.agents.clone(),
                user_name: snapshot.user_name.clone(),
                user_intro: snapshot.user_intro.clone(),
                ui_language: self.app_config.ui_language.clone(),
                chat_overrides: chat_overrides.clone(),
                trusted_prompt_usage: std::sync::Arc::new(std::sync::Mutex::new(None)),
                round_after_context_compaction: round_started_by_context_compaction(
                    self.runtime_context.dispatch_reason.as_deref(),
                ),
                compaction_preserved_messages: std::sync::Arc::new(std::sync::Mutex::new(None)),
            })
        };

        // Use persisted API config as the source of truth to avoid stale
        // frontend model overrides after editing/saving config.
        let model_name = self.selected_api.model.trim().to_string();
        let model_name = if model_name.trim().is_empty() {
            self.resolved_api.model.clone()
        } else {
            model_name
        };
        let conversation_id = conversation.id.clone();
        if let Ok(mut guard) = self.failure_persist_target_for_run.lock() {
            *guard = Some((conversation_id.clone(), current_agent.id.clone()));
        }
        let usage_resolution = conversation_prompt_service().resolve_prompt_usage(
            &prepared_prompt,
            &self.selected_api,
            &resolve_estimate_tool_definitions(
                &self.selected_api,
                &current_agent,
                Some(&self.state),
                &self.chat_session_key,
            ),
            &conversation,
        );
        if usage_resolution.estimated_prompt_tokens.is_some() {
            self.log_run_stage("prepare_context.prompt_tokens_estimated");
        }
        self.log_run_stage("prepare_context.done");
        let mut bundle: PreparedPromptBundle = (
            model_name,
            prepared_prompt,
            conversation_id,
            latest_user_text,
            current_agent,
            usage_resolution.estimated_prompt_tokens,
            snapshot.is_remote_im_contact_conversation,
            snapshot.remote_im_contact_processing_mode,
            tool_loop_auto_compaction_context,
            conversation,
            snapshot.is_runtime_conversation,
            remote_im_round_send_target,
        );
        // 原代码在闭包返回之后、压缩判定之前做的两步，顺序原样保留：
        // 先把待写库的用户消息落库，再做提示词媒体回退。
        if let Some(append_input) = self.pending_user_message_append.take() {
            conversation_service_v2()
                .append_user_message(&self.state, &append_input)
                .await?;
        }
        let prompt_media_changed = apply_prompt_image_fallbacks_to_prepared(
            &self.state,
            &bundle.2,
            &self.app_config,
            &self.selected_api,
            &mut bundle.1,
        )
        .await?
            | drop_unsupported_prepared_audios(&self.selected_api, &mut bundle.1);
        if prompt_media_changed && bundle.5.is_some() {
            bundle.5 = Some(
                conversation_prompt_service().estimate_prepared_prompt_tokens(
                    &bundle.1,
                    &self.selected_api,
                    &resolve_estimate_tool_definitions(
                        &self.selected_api,
                        &bundle.4,
                        Some(&self.state),
                        &self.chat_session_key,
                    ),
                ),
            );
        }
        self.prepared_context = Some(bundle);
        Ok(())
    }

    /// 状态 4：压缩。
    ///
    /// 原 `send_chat_message_inner` 里 `'dispatch: loop` 中「远程联系人空闲整理 + 发送前
    /// 用量整理」那一段，逐行照搬。两条成功路径原来都是 `continue 'dispatch` 重开本轮，
    /// 这里返回 `CompactOutcome::Restarted` 交给调用方重开状态 3。
    async fn compact_before_send(&mut self) -> Result<CompactOutcome, String> {
        let ctx = self
            .prepared_context
            .take()
            .ok_or_else(|| "压缩前没有准备好的上下文".to_string())?;
        let conversation_for_compaction = ctx.9.clone();
        let current_agent_id_for_compaction = ctx.4.id.clone();
        let estimated_prompt_tokens_before_send = ctx.5;
        let is_runtime_conversation = ctx.10;
        if is_runtime_conversation {
            if let Some(_conversation_id) = self.requested_conversation_id.as_deref() {
                runtime_log_debug(
                    "[存储] 发送前检查 跳过 原因=delegate_runtime_thread".to_string(),
                );
            }
        } else {
            if self.runtime_context.remote_im_dynamic_boundary {
                runtime_log_warn(
                    "[远程IM] 跳过 任务=发送前自动整理 原因=dynamic_boundary".to_string(),
                );
            } else {
                let usage_resolution =
                    conversation_prompt_service().prime_runtime_trusted_prompt_usage(
                        &mut self.runtime_context,
                        &conversation_for_compaction,
                        &ctx.1,
                        &self.selected_api,
                        &resolve_estimate_tool_definitions(
                            &self.selected_api,
                            &ctx.4,
                            Some(&self.state),
                            &self.chat_session_key,
                        ),
                    );
                // 播种共享槽必须赶在第一次压缩闸门之前：状态 4 自己不用它，
                // 但状态 5（续调前）与状态 6（即时）读的就是这份值。
                if let Some(context) = ctx.8.as_ref() {
                    conversation_prompt_service().seed_shared_trusted_prompt_usage(
                        &context.trusted_prompt_usage,
                        &self.runtime_context,
                    );
                }
                let latest_real_usage = self
                    .runtime_context
                    .trusted_prompt_usage
                    .as_ref()
                    .copied()
                    .filter(|usage| !usage.estimated);
                let (decision, decision_source) = decide_compaction_before_send_from_usage(
                    &usage_resolution,
                    archive_pipeline_has_assistant_reply(&conversation_for_compaction),
                    round_started_by_context_compaction(
                        self.runtime_context.dispatch_reason.as_deref(),
                    ),
                );
                runtime_log_info(format!(
                    "[存储] 发送前压缩检查 需压缩={} 强制={} 原因={} 占用比={:.4} 来源={} 真实输入={} 真实占用比={} 估算输入={} 窗口={}",
                    decision.should_compact,
                    decision.forced,
                    decision.reason,
                    decision.usage_ratio,
                    decision_source,
                    latest_real_usage.map(|usage| usage.effective_prompt_tokens.to_string()).unwrap_or_else(|| "无".to_string()),
                    latest_real_usage.map(|usage| format!("{:.4}", usage.context_usage_ratio)).unwrap_or_else(|| "无".to_string()),
                    usage_resolution
                        .estimated_prompt_tokens
                        .or(estimated_prompt_tokens_before_send)
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "无".to_string()),
                    self.selected_api.context_window_tokens
                ));
                if decision.should_compact {
                    let _ = self.on_delta.send(round_completed_delta_event(
                        &conversation_for_compaction.id,
                        self.runtime_context.request_id.as_deref(),
                        "",
                        None,
                    ));
                    if let Err(err) = clear_conversation_stream_runtime_cache(
                        &self.state,
                        &conversation_for_compaction.id,
                    ) {
                        runtime_log_warn(format!(
                            "[聊天] 发送前压缩清理失败 原因={} 错误={}",
                            decision.reason, err
                        ));
                    }

                    let archive_res = run_context_compaction_pipeline(
                        &self.state,
                        &self.selected_api,
                        &self.resolved_api,
                        &conversation_for_compaction,
                        &current_agent_id_for_compaction,
                        &decision.reason,
                        "COMPACTION-AUTO",
                        &[],
                        false,
                    )
                    .await;

                    match archive_res {
                        Ok(result) => {
                            self.archived_before_send_any =
                                self.archived_before_send_any || result.archived;
                            if decision.forced {
                                let done_message =
                                    if result.warning.as_deref().unwrap_or("").trim().is_empty() {
                                        "整理完成，正在重新开始当前调度...".to_string()
                                    } else {
                                        format!(
                                            "整理完成（降级摘要），正在重新开始当前调度：{}",
                                            result.warning.unwrap_or_default()
                                        )
                                    };
                                runtime_log_info(format!(
                                    "[聊天] 发送前压缩完成 原因={} 消息={}",
                                    decision.reason, done_message
                                ));
                            }
                            runtime_log_info(format!(
                                "[聊天] 发送前整理命中，当前调度闭口并准备重开 原因={}",
                                decision.reason
                            ));
                            self.dispatch_assistant_message_id =
                                restart_dispatch_round_after_context_compaction(
                                    &self.state,
                                    &mut self.runtime_context,
                                    &conversation_for_compaction.id,
                                    &current_agent_id_for_compaction,
                                    "after_auto_compaction",
                                    &self.chat_session_key,
                                )?;
                            self.preloaded_prepare_snapshot = None;
                            self.persist_user_message_on_next_prepare = false;
                            return Ok(CompactOutcome::Restarted);
                        }
                        Err(err) => {
                            return Err(format!("整理失败：{err}"));
                        }
                    }
                }
            }
        }
        self.prepared_context = Some(ctx);
        self.log_run_stage("pre_send_compaction_checked");
        Ok(CompactOutcome::Proceed)
    }
}

// ==================== 状态 3 / 4 的钩子 ====================
//
// 这两条是核心执行器的内置流程（优先级见状态机钩子表）。它们只在
// `round.core` 有值时生效；chat 外壳那一侧的准备上下文是另一条钩子。

/// 状态 3：准备上下文。
pub(crate) fn dispatch_hook_core_prepare_context<'a>(
    round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let Some(exec) = round.core.as_mut() else {
            // 批次入口路径：准备上下文由核心执行器负责，这条钩子让位。
            return Ok(HookOutcome::Continue);
        };
        let persist_user_message = exec.persist_user_message_on_next_prepare;
        exec.prepare_context(persist_user_message, &round.events).await?;
        Ok(HookOutcome::Next(DispatchState::CompactContext))
    })
}

/// 状态 4：压缩。
pub(crate) fn dispatch_hook_core_compact_context<'a>(
    round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let Some(exec) = round.core.as_mut() else {
            return Ok(HookOutcome::Continue);
        };
        match exec.compact_before_send().await? {
            // 整理了就闭口重开：回到状态 3 重新准备。
            CompactOutcome::Restarted => Ok(HookOutcome::Next(DispatchState::PrepareContext)),
            // 不整理就去发起流式。
            CompactOutcome::Proceed => Ok(HookOutcome::Next(DispatchState::StartStream)),
        }
    })
}

/// 状态 5：发起流式（工具循环的一轮请求）。
///
/// 与状态 3/4 不同，这条钩子的错误走 `Fail`：请求失败必须原样回到调用方的
/// 候选模型循环去重试或切换，中间夹一层续调度收尾会把候选切换吃掉。
/// 把工具循环运行时的收口结果写进执行器。
///
/// 状态 5（没有工具调用直接收口）与状态 6（工具跑完）都走这里落结果，
/// 归属只有一处：运行时在这里被取出，回复与 usage 写进 `exec`。
fn take_tool_loop_reply(exec: &mut DispatchExec) -> Result<(), String> {
    let Some(runtime) = exec.tool_loop.take() else {
        return Ok(());
    };
    if let Some(reply) = runtime.finished {
        exec.last_model_usage = reply
            .usage
            .clone()
            .or_else(|| exec.last_model_usage.clone());
        exec.model_reply = Some(reply);
    }
    Ok(())
}

/// 本轮收口内容的形状不合格时给出原因文案，合格返回 `None`。
///
/// 空回复与「只吐思维链、没有正文」都算不合格：这类回复落盘后用户看到的是
/// 一条空白助手消息，宁可当这一轮请求失败去切下一个候选，也不许按成功收口。
fn unusable_reply_reason(reply: &ModelReply) -> Option<String> {
    match model_reply_content_state(reply) {
        ModelReplyContentState::Visible => None,
        ModelReplyContentState::ReasoningOnly => {
            Some("模型只返回了思维链但没有最终回答".to_string())
        }
        ModelReplyContentState::Empty => Some("模型返回空内容".to_string()),
    }
}

/// 取出运行时收口结果，形状不合格时不落结果，只把原因交回调用方。
fn take_tool_loop_reply_checked(exec: &mut DispatchExec) -> Result<Option<String>, String> {
    let unusable = exec
        .tool_loop
        .as_ref()
        .and_then(|runtime| runtime.finished.as_ref())
        .and_then(unusable_reply_reason);
    if unusable.is_some() {
        // 运行时留着让调用方连候选一起复位（与请求失败同一套处置）。
        return Ok(unusable);
    }
    take_tool_loop_reply(exec)?;
    Ok(None)
}

/// 一次候选请求失败后的统一处置：记原因、丢运行时、切下一个候选；
/// 候选用完就记成致命错误。返回下一站。
fn advance_candidate_after_core_failure(exec: &mut DispatchExec, err: String) -> DispatchState {
    let candidate_id = exec
        .candidate_api_ids
        .get(exec.candidate_index)
        .cloned()
        .unwrap_or_else(|| exec.selected_api.id.clone());
    exec.fallback_errors.push(format!("{candidate_id}: {err}"));
    exec.tool_loop = None;
    exec.candidate_index += 1;
    if exec.candidate_index < exec.candidate_api_ids.len() {
        DispatchState::StartStream
    } else {
        exec.fatal_error = Some(err);
        DispatchState::CheckContinuation
    }
}

// 工具和计量归属顶层会话，只有远端频道的供应商会话与缓存按本轮助理消息隔离。
fn dispatch_provider_session_id<'a>(
    sources: &[RemoteImActivationSource],
    conversation_id: &'a str,
    assistant_message_id: &'a str,
) -> &'a str {
    if sources.iter().any(is_qq_guild_activation) {
        assistant_message_id
    } else {
        conversation_id
    }
}

/// 用执行器里的准备上下文给本轮装一份工具循环运行时。
///
/// 构造归状态 5：候选模型与它的解析配置都在这里决定，所以候选切换后重新进状态 5
/// 时会按新的候选重建一份。入参全部从执行器克隆出来，避免与 `round` 的可变借用打架。
async fn attach_core_tool_loop_runtime(round: &mut DispatchRound) -> Result<(), String> {
    let (
        state,
        app_config,
        agent,
        mut prepared,
        on_delta,
        chat_session_key,
        conversation_id,
        provider_session_id,
        auto_compaction_context,
        round_send_target,
        tool_round_limit,
        selected_api,
        mut resolved_api,
        model_name,
        mut conversation_for_request,
        is_runtime_conversation,
    ) = {
        let exec = round
            .core
            .as_ref()
            .ok_or_else(|| "调度状态 5 缺少执行器上下文".to_string())?;
        let bundle = exec
            .prepared_context
            .as_ref()
            .ok_or_else(|| "调度状态 5 缺少准备上下文".to_string())?;
        let candidate_api_id = exec
            .candidate_api_ids
            .get(exec.candidate_index)
            .cloned()
            .ok_or_else(|| "调度状态 5 候选模型下标越界".to_string())?;
        let selected_api = if candidate_api_id == exec.selected_api.id {
            exec.selected_api.clone()
        } else {
            resolve_selected_api_config(&exec.app_config, Some(candidate_api_id.as_str()))
                .ok_or_else(|| format!("{candidate_api_id}: 候选模型不存在"))?
        };
        let mut resolved_api =
            resolve_api_config(&exec.app_config, Some(selected_api.id.as_str()))?;
        let conversation_id = bundle.2.clone();
        let provider_session_id = dispatch_provider_session_id(
            &exec.remote_im_activation_sources,
            &conversation_id,
            &exec.dispatch_assistant_message_id,
        )
        .to_owned();
        sync_codex_conversation_request_key(&mut resolved_api, &provider_session_id);
        let model_name = if selected_api.model.trim().is_empty() {
            resolved_api.model.clone()
        } else {
            selected_api.model.trim().to_string()
        };
        (
            exec.state.clone(),
            exec.app_config.clone(),
            bundle.4.clone(),
            bundle.1.clone(),
            exec.on_delta.clone(),
            exec.chat_session_key.clone(),
            conversation_id,
            provider_session_id,
            bundle.8.clone(),
            bundle.11.clone(),
            exec.tool_round_limit,
            selected_api,
            resolved_api,
            model_name,
            bundle.9.clone(),
            bundle.10,
        )
    };
    // 百炼多模态 URL 预处理必须在这一轮请求真正发出前做完：它把图片 / 音频换成
    // dashscope 的 OSS URL 并补 `X-DashScope-OssResourceResolve` 头，
    // 否则带附件的请求会被上游拒掉。旧链是在每个候选请求前做一次，这里跟着
    // 「候选 → 运行时」的构造顺序挪到同一位置。失败按候选失败处置（与旧链一致）。
    maybe_prepare_aliyun_multimodal_urls_for_candidate(
        &state,
        &selected_api,
        &mut resolved_api,
        &model_name,
        &mut prepared,
        &mut conversation_for_request,
        is_runtime_conversation,
        true,
    )
    .await
    .map_err(|err| format!("百炼多模态 URL 预处理失败: {err}"))?;
    let assembly = assemble_round_tool_loop_inputs(
        &app_config,
        &selected_api,
        &resolved_api,
        &agent,
        &model_name,
        Some(&state),
        &chat_session_key,
    )
    .await;
    let max_attempts = effective_retry_count(selected_api.failure_retry_count);
    attach_genai_tool_loop_runtime(
        round,
        &app_config,
        &agent,
        &resolved_api,
        &model_name,
        prepared,
        assembly.tool_assembly,
        assembly.adapter_kind,
        &selected_api,
        &resolved_api,
        auto_compaction_context.as_ref(),
        round_send_target.as_ref(),
        &on_delta,
        tool_round_limit,
        Some(&state),
        &chat_session_key,
        Some(&conversation_id),
        &provider_session_id,
        max_attempts,
    )
    .await
}

/// 压缩命中后重开一次新调度：状态 5（续调前）与状态 6（工具中途）共用同一套复位。
///
/// 压缩已经把历史换成摘要并写进库，而手上这份 `prepared_context` 还是压缩前的副本。
/// 所以必须：把保留消息交回新一轮、换一个新的助理消息 id、清掉预加载快照与写用户消息
/// 开关、丢掉已装入的运行时，再换实例回 `PrepareContext` 重建上下文。
/// 少任一条就会「拿旧快照再准备一次上下文」——这种错只在长会话里暴露，单测抓不住。
fn restart_dispatch_after_compaction(
    round: &mut DispatchRound,
    reason: &str,
) -> Result<HookOutcome, String> {
    // 压缩命中的保留消息挂在共享的自动压缩上下文上，由压缩一侧写入。
    // 重开的新一轮要靠它恢复被压缩掉的历史，所以先取出来。
    let (state, conversation_id, agent_id, chat_key, preserved) = {
        let Some(exec) = round.core.as_ref() else {
            return Ok(HookOutcome::Continue);
        };
        let Some(bundle) = exec.prepared_context.as_ref() else {
            return Ok(HookOutcome::Continue);
        };
        let preserved = bundle.8.as_ref().and_then(|context| {
            context
                .compaction_preserved_messages
                .lock()
                .ok()
                .and_then(|guard| guard.clone())
        });
        (
            exec.state.clone(),
            bundle.2.clone(),
            bundle.4.id.clone(),
            exec.chat_session_key.clone(),
            preserved,
        )
    };
    {
        let Some(exec) = round.core.as_mut() else {
            return Ok(HookOutcome::Continue);
        };
        exec.runtime_context.compaction_preserved_messages = preserved.clone();
        exec.runtime_context.compaction_preserved_messages_ready = preserved.is_some();
        // 换一个新的助理消息 id 再重开，压缩前那条已经写不下去了。
        // 重开原因是固定的内部取值：它决定新一轮的 `round_after_context_compaction`
        // 为真，从而不再对自己刚做完的压缩再压一次。
        exec.dispatch_assistant_message_id = restart_dispatch_round_after_context_compaction(
            &state,
            &mut exec.runtime_context,
            &conversation_id,
            &agent_id,
            "after_tool_continue_compaction",
            &chat_key,
        )?;
        exec.preloaded_prepare_snapshot = None;
        exec.persist_user_message_on_next_prepare = false;
        exec.tool_loop = None;
    }
    let previous_instance = round.reopen_fsm_instance();
    let next_instance = round.fsm_instance_id.clone();
    log_dispatch_reopen(
        &round.conversation_id,
        previous_instance.as_str(),
        next_instance.as_str(),
        reason,
    );
    Ok(HookOutcome::Next(DispatchState::PrepareContext))
}

pub(crate) fn dispatch_hook_core_start_stream<'a>(
    round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        if round.core.is_none() {
            // 没有执行器的批次入口不会跑到 5/6，这条钩子让位。
            return Ok(HookOutcome::Continue);
        }
        // 运行时由本钩子负责构造：候选切换后重新进状态 5，这里会按新候选再建一份。
        let runtime_absent = round
            .core
            .as_ref()
            .and_then(|exec| exec.tool_loop.as_ref())
            .is_none();
        if runtime_absent {
            // 构造期的失败（候选模型解析失败、百炼多模态 URL 预处理失败）在旧链里
            // 都走「记原因、切下一个候选」，这里保持同一处置；真正没候选了才成致命错误。
            if let Err(err) = attach_core_tool_loop_runtime(round).await {
                let Some(exec) = round.core.as_mut() else {
                    return Ok(HookOutcome::Continue);
                };
                runtime_log_warn(format!("[聊天] 状态 5 构造运行时失败，按候选失败处理 原因={err}"));
                return Ok(HookOutcome::Next(advance_candidate_after_core_failure(
                    &mut *exec,
                    err,
                )));
            }
        }
        // 单步请求：运行时借用只活在这个块里，出来才好写执行器。
        let step = {
            let Some(exec) = round.core.as_mut() else {
                return Ok(HookOutcome::Continue);
            };
            // 走到这里运行时必须在。缺了是接线错，不是「没有工作可做」——
            // 让位会让框架报「状态没有给出下一站」，绕远路还查不出原因。
            let Some(runtime) = exec.tool_loop.as_mut() else {
                return Ok(HookOutcome::Fail(
                    "调度状态 5 缺少工具循环运行时：接线错误".to_string(),
                ));
            };
            runtime.step_request().await
        };
        if round.core.is_none() {
            return Ok(HookOutcome::Continue);
        }
        match step {
            // 上下文耗尽、本轮没有正文：回同一状态再请求一轮（等价原 continue）。
            Ok(ToolLoopRequestStep::Retry) => Ok(HookOutcome::Next(DispatchState::StartStream)),
            Ok(ToolLoopRequestStep::NeedTools) => Ok(HookOutcome::Next(DispatchState::RunTools)),
            // 没有工具调用：本轮请求收口。空回复 / 只有思维链不算成功收口，
            // 与请求失败同一套处置（切下一个候选，没候选就记致命）。
            Ok(ToolLoopRequestStep::Finished) => {
                let Some(exec) = round.core.as_mut() else {
                    return Ok(HookOutcome::Continue);
                };
                match take_tool_loop_reply_checked(&mut *exec)? {
                    None => Ok(HookOutcome::Next(DispatchState::CheckContinuation)),
                    Some(reason) => {
                        runtime_log_warn(format!(
                            "[聊天] 本轮内容形状不合格，按候选失败处理 原因={reason} 候选={}",
                            exec.candidate_api_ids
                                .get(exec.candidate_index)
                                .cloned()
                                .unwrap_or_else(|| exec.selected_api.id.clone())
                        ));
                        Ok(HookOutcome::Next(advance_candidate_after_core_failure(
                            &mut *exec,
                            reason,
                        )))
                    }
                }
            }
            // 续调前命中压缩：压缩已把历史换成摘要并写库，而执行器里那份 prepared
            // 还是压缩前的副本。这一轮不能再用旧上下文发请求，与状态 6 走同一套
            // 重开复位（换助理消息 id、清快照与运行时、换实例回准备上下文）。
            Ok(ToolLoopRequestStep::RestartAfterCompaction) => {
                restart_dispatch_after_compaction(round, "工具续调前压缩")
            }
            // 请求失败：还有候选就换下一个（回状态 5，钩子按新候选重建运行时）；
            // 没有候选就记成致命错误，交给续调度收口。
            Err(err) => {
                let Some(exec) = round.core.as_mut() else {
                    return Ok(HookOutcome::Continue);
                };
                Ok(HookOutcome::Next(advance_candidate_after_core_failure(
                    &mut *exec,
                    err,
                )))
            }
        }
    })
}

/// 状态 6：工具执行（工具循环的一轮工具）。
pub(crate) fn dispatch_hook_core_run_tools<'a>(
    round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let step = {
            let Some(exec) = round.core.as_mut() else {
                return Ok(HookOutcome::Continue);
            };
            // 同上：跑到状态 6 一定已经有运行时，缺了是接线错，不让位。
            let Some(runtime) = exec.tool_loop.as_mut() else {
                return Ok(HookOutcome::Fail(
                    "调度状态 6 缺少工具循环运行时：接线错误".to_string(),
                ));
            };
            runtime.step_tools().await
        };
        match step {
            Ok(ToolLoopToolStep::Continue) => Ok(HookOutcome::Next(DispatchState::StartStream)),
            // 工具跑完：本轮收口。内容形状不合格时与状态 5 同样按候选失败处置。
            Ok(ToolLoopToolStep::Finished) => {
                let Some(exec) = round.core.as_mut() else {
                    return Ok(HookOutcome::Continue);
                };
                match take_tool_loop_reply_checked(&mut *exec)? {
                    None => Ok(HookOutcome::Next(DispatchState::CheckContinuation)),
                    Some(reason) => {
                        runtime_log_warn(format!(
                            "[聊天] 工具往返后内容形状不合格，按候选失败处理 原因={reason} 候选={}",
                            exec.candidate_api_ids
                                .get(exec.candidate_index)
                                .cloned()
                                .unwrap_or_else(|| exec.selected_api.id.clone())
                        ));
                        Ok(HookOutcome::Next(advance_candidate_after_core_failure(
                            &mut *exec,
                            reason,
                        )))
                    }
                }
            }
            // 工具中途压缩：本次调度闭口，用新实例回状态 3 重开。
            Ok(ToolLoopToolStep::RestartAfterCompaction) => {
                restart_dispatch_after_compaction(round, "工具中途压缩")
            }
            Err(err) => Ok(HookOutcome::Fail(err)),
        }
    })
}
