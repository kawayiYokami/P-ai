// ==================== 工具循环运行时 ====================

/// 工具循环的跨状态运行时。
///
/// 它把原来 `run_genai_tool_loop` 一个函数里的「构造 → 多轮请求/工具 → 收口」拆成
/// 「构造一次 + 每轮两个可重入步骤」，由状态机在状态 5（发起流式）与状态 6（工具执行）
/// 之间驱动。外部可观察行为（判据、日志、消息追加顺序、错误路径）与原 for 循环逐条相同。
///
/// 构造只在进入工具循环时做一次：构建 cost 包含 `client` / `options` / 工具定义与
/// `messages`，重复构造会把会话历史冲掉，所以状态 5 只读它、不重建。
///
/// 只看不读的分工：core 层只持有它、整块传进来，不许读它的任何字段——一旦 core 里
/// 出现 `exec.tool_loop.某字段`，就是 core 在指导 provider 的行为，该拦。
struct ToolLoopRuntime {
    // ---- 只读上下文：构造时备好，整批复用 ----
    app_config: AppConfig,
    agent: AgentProfile,
    api_config: ResolvedApiConfig,
    model_name: String,
    adapter_kind: genai::adapter::AdapterKind,
    selected_api: ApiConfig,
    resolved_api: ResolvedApiConfig,
    auto_compaction_context: Option<ToolLoopAutoCompactionContext>,
    round_send_target: Option<RemoteImRoundSendTarget>,
    on_delta: tauri::ipc::Channel<AssistantDeltaEvent>,
    app_state: Option<AppState>,
    chat_session_key: String,
    usage_conversation_id: Option<String>,
    // 与流式选项共用同一个调度标识，降级为非流式时不从用量会话推导。
    provider_session_id: String,
    request_max_attempts: u32,
    client: genai::Client,
    options: genai::chat::ChatOptions,

    // ---- 跨轮状态 ----
    state: ToolLoopState,
    /// 下一轮的轮次号：进入状态 5 时取用并自增。等价原 `for round_index in ..` 的循环变量。
    next_round_index: usize,

    // ---- 跨状态交接：请求段产出、工具段消费 ----
    /// 上一轮请求的产出摘要。只在「有工具调用」路径上有值，工具段跑完即清空。
    pending_round: Option<PendingToolRound>,

    // ---- 收口产物 ----
    finished: Option<ModelReply>,
    restart_after_compaction: bool,
}

/// 请求段算完、工具段要用的一轮产出。
///
/// 这几样原来都是 for 循环体里的局部量；拆成两个状态之后它们必须跨状态活着，
/// 否则工具段拿不到本轮正文与工具调用。
struct PendingToolRound {
    turn_text: String,
    turn_reasoning: String,
    turn_tool_calls: Vec<genai::chat::ToolCall>,
    /// 本轮请求自身的用量（不取 latest_usage，避免本轮无用量时误用上一轮）。
    round_usage: Option<Value>,
    reasoning_delta_emitted: bool,
}

/// 状态 5 一步的结果。
enum ToolLoopRequestStep {
    /// 本轮没有正文（上下文耗尽），已插入提示：回状态 5 再来一轮，等价原 `continue`。
    Retry,
    /// 本轮产出了工具调用，交给状态 6。
    NeedTools,
    /// 已收口，`finished` 里有最终回复。
    Finished,
    /// 续调前命中上下文压缩：本次调度闭口，交还状态机重开一轮。
    RestartAfterCompaction,
}

/// 状态 6 一步的结果。
enum ToolLoopToolStep {
    /// 工具跑完，回状态 5 再请求一轮。
    Continue,
    /// 工具段直接产出了最终回复。
    Finished,
    /// 工具中途压缩：本次调度闭口，外层重开新调度。
    RestartAfterCompaction,
}

impl ToolLoopRuntime {
    /// 构造运行时。整批工具循环只做一次。
    #[allow(clippy::too_many_arguments)]
    async fn build(
        app_config: &AppConfig,
        agent: &AgentProfile,
        api_config: &ResolvedApiConfig,
        model_name: &str,
        mut prepared: PreparedPrompt,
        tool_assembly: RuntimeToolAssembly,
        adapter_kind: genai::adapter::AdapterKind,
        selected_api: &ApiConfig,
        resolved_api: &ResolvedApiConfig,
        auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
        round_send_target: Option<&RemoteImRoundSendTarget>,
        on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
        max_tool_iterations: usize,
        tool_abort_state: Option<&AppState>,
        chat_session_key: &str,
        usage_conversation_id: Option<&str>,
        provider_session_id: &str,
        request_max_attempts: u32,
    ) -> Result<Self, String> {
        // 停止判据按本轮会话现取：取到的是「此刻在这条会话上跑着的那一轮」用过的号。
        // 不逐层透传，各等待点自己取——新增等待点时不用改一圈签名。
        let round_stop_ids = match (tool_abort_state, usage_conversation_id) {
            (Some(state), Some(conversation_id)) => {
                inflight_round_request_ids_by_conversation(state, conversation_id)
            }
            _ => Vec::new(),
        };
        let api_config = resolve_request_api_config(api_config).await?;
        // 降级能力：按 provider 能力把本轮不可用的图片/音频换成文本占位；
        // 再按运行内缓存决定是否把 system 前导并入 user（只有 responses 族会命中）。
        // 两条都幂等，放在运行时构造处只做一次，等价于旧实现每次尝试重算。
        let _ = replace_disabled_multimodal_with_text(
            &mut prepared,
            selected_api.enable_image,
            selected_api.enable_audio,
        );
        if selected_api.request_format.is_openai_responses_family() {
            apply_cached_system_message_user_fallback_to_prepared(
                &mut prepared,
                &api_config.base_url,
                tool_abort_state,
            );
        }
        let request_api_key = consume_api_key_for_request(&api_config);
        let service_target = build_provider_genai_service_target(
            &api_config,
            adapter_kind,
            model_name,
            request_api_key.clone(),
        );
        // 运行级 model_spec 已不再直接使用：每次尝试用当次 key 重建（见请求段）。
        // client 本身不带 key，全轮次共用。
        let (client, _model_spec) = build_provider_genai_client_and_model_spec_from_target(
            &api_config,
            model_name,
            request_api_key,
            service_target,
        )?;
        let options = build_provider_genai_chat_options(
            &api_config,
            adapter_kind,
            true,
            Some(provider_session_id),
            true,
        );

        let genai_tools =
            runtime_tool_definitions_for_genai(&tool_assembly.tool_definitions, adapter_kind)
                .await?;
        let (system_prompt, messages) = build_genai_message_state(&prepared)?;
        let context_chars =
            genai_request_context_chars(system_prompt.as_deref(), &genai_tools, &messages);
        let tool_round_limit = if max_tool_iterations == 0 {
            INTERNAL_MAX_TOOL_LOOP_ROUNDS
        } else {
            max_tool_iterations.min(INTERNAL_MAX_TOOL_LOOP_ROUNDS)
        };

        Ok(Self {
            app_config: app_config.clone(),
            agent: agent.clone(),
            api_config,
            model_name: model_name.to_string(),
            adapter_kind,
            selected_api: selected_api.clone(),
            resolved_api: resolved_api.clone(),
            auto_compaction_context: auto_compaction_context.cloned(),
            round_send_target: round_send_target.cloned(),
            on_delta: on_delta.clone(),
            app_state: tool_abort_state.cloned(),
            chat_session_key: chat_session_key.to_string(),
            usage_conversation_id: usage_conversation_id.map(str::to_string),
            provider_session_id: provider_session_id.to_owned(),
            request_max_attempts,
            client,
            options,
            state: ToolLoopState {
                messages,
                genai_tools,
                tool_assembly,
                // get_tool 记录了新工具后置位：下一轮重新装配，把新工具的参数定义带进请求。
                tool_assembly_stale: false,
                auto_compaction_applied: false,
                tools_disabled_for_context_exhaustion: false,
                system_prompt,
                context_chars,
                round_stop_ids,
                full_assistant_text: String::new(),
                full_activity_reasoning_text: String::new(),
                tool_history_events: Vec::<Value>::new(),
                pending_tool_group_result_persists:
                    Vec::<tauri::async_runtime::JoinHandle<Result<(), String>>>::new(),
                trusted_input_tokens: None,
                latest_usage: None,
                final_assistant_provider_meta_override: None,
                tool_repeat_guard: ToolRepeatGuard::default(),
                tool_round_limit,
                desktop_notice_sent: false,
                todo_reminder: TodoReminderGuard {
                    counted_tool_calls: 0,
                    update_todo_called: false,
                    reminded_once: false,
                },
            },
            next_round_index: 0,
            pending_round: None,
            finished: None,
            restart_after_compaction: false,
        })
    }

    /// 收口：把跨轮累积量搬进 ModelReply。
    ///
    /// 用 `mem::take` 而不是 clone：收口之后这些累积量不再使用（等价原函数返回时丢弃局部量）。
    fn take_finished_reply(&mut self, final_response_text: String, suppress: bool) -> ModelReply {
        ModelReply {
            assistant_text: std::mem::take(&mut self.state.full_assistant_text),
            final_response_text,
            activity_reasoning_text: std::mem::take(&mut self.state.full_activity_reasoning_text),
            assistant_provider_meta: self.state.final_assistant_provider_meta_override.take(),
            tool_history_events: std::mem::take(&mut self.state.tool_history_events),
            suppress_assistant_message: suppress,
            trusted_input_tokens: self.state.trusted_input_tokens,
            usage: self.state.latest_usage.take(),
        }
    }

    /// 把当前请求上下文摊开成 `request_round` 要的只读视图。
    fn request_ctx(&self) -> ToolLoopRequestCtx<'_> {
        ToolLoopRequestCtx {
            api_config: &self.api_config,
            adapter_kind: self.adapter_kind,
            model_name: &self.model_name,
            selected_api: &self.selected_api,
            tool_abort_state: self.app_state.as_ref(),
            usage_conversation_id: self.usage_conversation_id.as_deref(),
            provider_session_id: &self.provider_session_id,
            remote_forward: self.round_send_target.is_some()
                || delegate_session_is_remote_reply_delegate(&self.chat_session_key),
            chat_session_key: &self.chat_session_key,
            on_delta: &self.on_delta,
            request_max_attempts: self.request_max_attempts,
            client: &self.client,
            options: &self.options,
        }
    }

    /// 状态 5：跑一轮模型请求，并判断这一轮是收口、重来还是要执行工具。
    ///
    /// 轮次上限判断放在这里而不是各条回边：所有会回到状态 5 的路径（工具跑完、
    /// 上下文耗尽重来）都要经过它，所以「跑满上限仍未收口」的兜底只此一处。
    async fn step_request(&mut self) -> Result<ToolLoopRequestStep, String> {
        if self.next_round_index >= self.state.tool_round_limit {
            send_tool_status_event(
                &self.on_delta,
                "tools",
                "failed",
                None,
                None,
                "工具循环触发内部安全上限，停止继续调用并立刻汇报。",
            );
            let mut reply = self.take_finished_reply(String::new(), false);
            // 这里没有发新请求，latest_usage 仍是上一轮的；该轮用量已随工具事件落盘（u），正文再写会重复。
            reply.usage = None;
            self.finished = Some(reply);
            return Ok(ToolLoopRequestStep::Finished);
        }
        let round_index = self.next_round_index;
        self.next_round_index += 1;

        if self.state.tool_assembly_stale {
            self.state.tool_assembly = assemble_runtime_tools(
                &self.app_config,
                &self.selected_api,
                &self.agent,
                self.app_state.as_ref(),
                &self.chat_session_key,
            )
            .await;
            let rebuilt_tools = runtime_tool_definitions_for_genai(
                &self.state.tool_assembly.tool_definitions,
                self.adapter_kind,
            )
            .await?;
            self.state.genai_tools = rebuilt_tools;
            self.state.tool_assembly_stale = false;
        }
        let round_started_at = std::time::Instant::now();
        // 每轮是否需要在首个文本块前补边界换行：只读一次传入，避免可变借用逃逸。
        let prefix_text_boundary = !self.state.full_assistant_text.trim().is_empty();
        if round_index > 0 && !self.state.auto_compaction_applied {
            let gate = maybe_apply_auto_compaction_before_tool_continue_genai(
                self.app_state.as_ref(),
                self.auto_compaction_context.as_ref(),
                &self.selected_api,
                &self.resolved_api,
                &self.on_delta,
                &self.state.tool_history_events,
                &self.state.full_assistant_text,
                &self.state.full_activity_reasoning_text,
                &self.chat_session_key,
                &mut self.state.pending_tool_group_result_persists,
            )
            .await?;
            match gate {
                ToolContinueCompactionGate::Continue => {
                    self.state.auto_compaction_applied = false;
                }
                // 压缩已把历史换成摘要并写库：这一轮不能再用旧 prepared 发请求，
                // 闭口交还状态机重开，由新一轮从库里重建上下文。
                ToolContinueCompactionGate::RestartAfterCompaction => {
                    return Ok(ToolLoopRequestStep::RestartAfterCompaction);
                }
            }
        }

        let outcome = {
            let ctx = self.request_ctx();
            request_round(
                &ctx,
                &self.state,
                round_index,
                round_started_at,
                prefix_text_boundary,
            )
            .await?
        };
        let round_output = match outcome {
            RequestRoundOutcome::Completed(output) => output,
            RequestRoundOutcome::Stopped => {
                // 结束信号命中：这一轮按正常完结收束，不产生错误、不进候选判定。
                let reply = self.take_finished_reply(String::new(), true);
                self.finished = Some(reply);
                return Ok(ToolLoopRequestStep::Finished);
            }
        };
        let GenaiToolLoopRoundOutput {
            turn_text,
            turn_reasoning,
            reasoning_delta_emitted,
            turn_tool_calls,
            trusted_input_tokens: round_trusted_input_tokens,
            usage: round_usage,
            assistant_provider_meta: round_assistant_provider_meta,
        } = round_output;
        // 推理累积改在整轮成功后一次性合入：失败尝试的内容不污染跨轮累积。
        self.state.full_activity_reasoning_text.push_str(&turn_reasoning);
        let round_elapsed_ms = round_started_at
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        self.state.trusted_input_tokens = round_trusted_input_tokens;
        // 正文行只回显本轮自己的用量：本轮没返回就清空，不沿用上一轮（否则与工具事件重复计数）。
        self.state.latest_usage = round_usage.clone();
        merge_assistant_provider_meta_patch(
            &mut self.state.final_assistant_provider_meta_override,
            round_assistant_provider_meta,
        );
        if let Some(prompt_tokens) = self.state.trusted_input_tokens {
            merge_assistant_provider_meta_patch(
                &mut self.state.final_assistant_provider_meta_override,
                genai_request_context_breakdown_patch(
                    self.state.context_chars.0,
                    self.state.context_chars.1,
                    self.state.context_chars.2,
                    prompt_tokens,
                ),
            );
        }
        push_tool_loop_round_log(
            self.app_state.as_ref(),
            &self.chat_session_key,
            &self.model_name,
            tool_loop_round_response_value(
                &turn_text,
                &turn_reasoning,
                &turn_tool_calls,
                round_usage.as_ref(),
            ),
            round_elapsed_ms,
        );

        if let Some(context) = self.auto_compaction_context.as_ref() {
            runtime_log_info(format!(
                "[聊天] 工具循环刷新缓存 输入={} 上下文窗口={}",
                round_trusted_input_tokens
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "无".to_string()),
                self.selected_api.context_window_tokens,
            ));
            conversation_prompt_service().refresh_shared_trusted_prompt_usage(
                &context.trusted_prompt_usage,
                round_trusted_input_tokens,
                &self.selected_api,
            );
        }

        let turn_tool_calls = reorder_turn_tool_calls_for_contact_tail(turn_tool_calls);
        let turn_tool_calls = clean_turn_tool_calls(turn_tool_calls);

        if self.state.tools_disabled_for_context_exhaustion {
            match decide_context_exhausted_round(&turn_text) {
                ContextExhaustedRoundAction::RequestReport => {
                    runtime_log_info(format!(
                        "[聊天] 上下文耗尽收口没有正文，退回模型 调用数={}",
                        turn_tool_calls.len()
                    ));
                    insert_before_trailing_user_messages(
                        &mut self.state.messages,
                        genai::chat::ChatMessage::user(CONTEXT_EXHAUSTED_NO_REPORT_PROMPT),
                    );
                    return Ok(ToolLoopRequestStep::Retry);
                }
                ContextExhaustedRoundAction::FinishWithReport => {
                    if !self.state.full_assistant_text.trim().is_empty() {
                        self.state.full_assistant_text.push_str("\n\n");
                    }
                    self.state.full_assistant_text.push_str(&turn_text);
                    let reply = self.take_finished_reply(turn_text, false);
                    self.finished = Some(reply);
                    return Ok(ToolLoopRequestStep::Finished);
                }
            }
        }

        if turn_tool_calls.is_empty() {
            if !turn_text.is_empty() {
                if !self.state.full_assistant_text.trim().is_empty() {
                    self.state.full_assistant_text.push_str("\n\n");
                }
                self.state.full_assistant_text.push_str(&turn_text);
            }
            // 正文产出即发：最后一轮走的是和中间轮同一个发送点，收口处不再补发。
            if let (Some(send_state), Some(send_target)) =
                (self.app_state.as_ref(), self.round_send_target.as_ref())
            {
                maybe_spawn_remote_im_round_intermediate_send(send_state, send_target, &turn_text);
            }
            let reply = self.take_finished_reply(turn_text, false);
            self.finished = Some(reply);
            return Ok(ToolLoopRequestStep::Finished);
        }

        if let (Some(send_state), Some(send_target)) =
            (self.app_state.as_ref(), self.round_send_target.as_ref())
        {
            maybe_spawn_remote_im_round_intermediate_send(send_state, send_target, &turn_text);
        }
        let assistant_message =
            tool_loop_assistant_message(&turn_text, &turn_tool_calls, &turn_reasoning);
        self.state.messages.push(assistant_message);
        self.pending_round = Some(PendingToolRound {
            turn_text,
            turn_reasoning,
            turn_tool_calls,
            round_usage,
            reasoning_delta_emitted,
        });
        Ok(ToolLoopRequestStep::NeedTools)
    }

    /// 状态 6：跑一轮工具执行。
    async fn step_tools(&mut self) -> Result<ToolLoopToolStep, String> {
        let Some(pending) = self.pending_round.take() else {
            return Err("工具执行段缺少上一轮请求产出".to_string());
        };
        let PendingToolRound {
            turn_text,
            turn_reasoning,
            turn_tool_calls,
            round_usage,
            reasoning_delta_emitted,
        } = pending;
        match run_tool_execution_round(
            self.app_state.as_ref(),
            self.auto_compaction_context.as_ref(),
            &self.selected_api,
            &self.resolved_api,
            &self.on_delta,
            &self.chat_session_key,
            self.usage_conversation_id.as_deref(),
            &self.state.tool_assembly,
            &mut self.state.tool_repeat_guard,
            &mut self.state.desktop_notice_sent,
            &mut self.state.todo_reminder,
            &mut self.state.tool_assembly_stale,
            &mut self.state.tools_disabled_for_context_exhaustion,
            &mut self.state.messages,
            &mut self.state.tool_history_events,
            &mut self.state.pending_tool_group_result_persists,
            &turn_text,
            turn_tool_calls,
            &turn_reasoning,
            round_usage.as_ref(),
            reasoning_delta_emitted,
            &mut self.state.full_assistant_text,
            &mut self.state.full_activity_reasoning_text,
            &mut self.state.final_assistant_provider_meta_override,
            self.state.trusted_input_tokens,
            true,
        )
        .await?
        {
            ToolExecutionRoundOutcome::Continue => Ok(ToolLoopToolStep::Continue),
            ToolExecutionRoundOutcome::Finished(reply) => {
                self.finished = Some(reply);
                Ok(ToolLoopToolStep::Finished)
            }
            ToolExecutionRoundOutcome::RestartAfterCompaction => {
                self.restart_after_compaction = true;
                Ok(ToolLoopToolStep::RestartAfterCompaction)
            }
        }
    }
}
