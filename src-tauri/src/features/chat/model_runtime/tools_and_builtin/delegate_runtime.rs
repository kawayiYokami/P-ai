fn delegate_parse_session_parts(session_id: &str) -> (String, String, Option<String>) {
    let parts = session_id
        .split("::")
        .map(str::trim)
        .collect::<Vec<_>>();
    match parts.as_slice() {
        [agent_id, conversation_id] => (
            String::new(),
            if agent_id.is_empty() {
                DEFAULT_AGENT_ID.to_string()
            } else {
                (*agent_id).to_string()
            },
            if conversation_id.is_empty() {
                None
            } else {
                Some((*conversation_id).to_string())
            },
        ),
        [agent_id, conversation_id, runtime_tag]
            if runtime_tag.starts_with("remote_reply_delegate:") => (
            String::new(),
            if agent_id.is_empty() {
                DEFAULT_AGENT_ID.to_string()
            } else {
                (*agent_id).to_string()
            },
            if conversation_id.is_empty() {
                None
            } else {
                Some((*conversation_id).to_string())
            },
        ),
        [agent_id] => (
            String::new(),
            if agent_id.is_empty() {
                DEFAULT_AGENT_ID.to_string()
            } else {
                (*agent_id).to_string()
            },
            None,
        ),
        _ => (String::new(), String::new(), None),
    }
}

fn delegate_session_conversation_id(session_id: &str) -> Option<String> {
    let (_, _, conversation_id) = delegate_parse_session_parts(session_id);
    conversation_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn delegate_session_agent_id(session_id: &str) -> String {
    let (_, agent_id, _) = delegate_parse_session_parts(session_id);
    agent_id
}

fn delegate_session_is_remote_reply_delegate(session_id: &str) -> bool {
    let normalized = session_id.trim();
    normalized
        .split("::")
        .nth(2)
        .is_some_and(|tag| tag.trim().starts_with("remote_reply_delegate:"))
}

/// 子会话的任务书：只有正文一段，不再按 why / goal / todo 分流。
///
/// 正文统一取 `prompt`（store 读层已把旧行的 `goal` 回填进来），
/// 所以旧行与仍写三字段的入口到这里时，`why` 与 `todo` 不会出现在任务书里。
fn delegate_build_task_prompt_block(title: &str, prompt: &str) -> String {
    let title_line = format!("子智能体咨询：{}", title.trim());
    let mut lines = vec![title_line];
    lines.push(format!("[任务]\n{}", prompt.trim()));
    // 系统提醒：压住子智能体的发散行为。
    lines.push(String::from(
        "[系统提醒]\n你是子智能体，你的唯一职责是达成目标。目标就是你唯一要做的事，覆盖所有其他信息。直接执行，禁止发问，禁止发散，禁止自我发挥。能做到就直接给出结果，做不到就直接说做不到。不要解释为什么，不要建议替代方案，不要关心上下文中的调度细节。",
    ));
    prompt_xml_block("delegate goal", lines.join("\n\n"))
}

fn delegate_build_trigger_provider_meta(
    delegate: &DelegateEntry,
    root_conversation_id: &str,
) -> Value {
    serde_json::json!({
        "messageKind": "delegate_trigger",
        "delegateId": delegate.delegate_id,
        "delegateKind": delegate.kind,
        "rootConversationId": root_conversation_id,
        "sourceAgentId": delegate.source_agent_id,
        "targetAgentId": delegate.target_agent_id,
        "notifyAssistantWhenDone": delegate.notify_assistant_when_done,
        "callStack": delegate.call_stack,
    })
}

async fn delegate_enqueue_result_message(
    app_state: &AppState,
    root_conversation_id: &str,
    speaker_agent_id: &str,
    text: &str,
    provider_meta: Value,
    notify_assistant: bool,
) -> Result<(), String> {
    // 优先回发原始会话；若原会话已归档/消失，则回退到系统通知会话。
    let resolved_target = conversation_service_v2()
        .resolve_delegate_result_target_conversation(app_state, root_conversation_id)?;
    let target_conversation_id = resolved_target.target_conversation_id;

    // 构造委托结果消息
    let mut delegate_message = ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now_iso(),
        speaker_agent_id: Some(speaker_agent_id.to_string()),
        parts: vec![MessagePart::Text {
            text: text.to_string(),
                reasoning_content: None,
            }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(provider_meta),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    };
    delegate_message.meme_annotations = populate_assistant_meme_annotations(
        app_state,
        speaker_agent_id,
        text,
    )?;
    if notify_assistant {
        // 需要激活主助理的回执走系统引导通道：排队还是插话由 ingress 判定，
        // 消息落库与激活都由调度器负责，投递方不再直接写库后自己起一轮。
        return conversation_service_v2().enqueue_delegate_result_guided(
            app_state,
            root_conversation_id,
            &delegate_message,
            text,
            "delegate_tool_background_failure",
        );
    }
    append_delegate_result_message(app_state, &target_conversation_id, &delegate_message).await
}

const AGENT_WORK_EVENT_START: &str = "easy-call:agent-work-start";
const AGENT_WORK_EVENT_STOP: &str = "easy-call:agent-work-stop";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentWorkSignalPayload {
    conversation_id: String,
    agent_id: String,
    delegate_id: String,
}

fn emit_agent_work_signal(
    app_state: &AppState,
    event_name: &str,
    conversation_id: &str,
    agent_id: &str,
    delegate_id: &str,
) -> Result<(), String> {
    let app_handle = {
        let guard = app_state
            .app_handle
            .lock()
            .map_err(|_| "Failed to lock app handle".to_string())?;
        guard
            .as_ref()
            .cloned()
            .ok_or_else(|| "App handle is not ready".to_string())?
    };
    // 只被对话页消费，定向投递避免唤醒隐藏窗口
    let outcome = window_event_routing::emit_to_audience(
        &app_handle,
        event_name,
        AgentWorkSignalPayload {
            conversation_id: conversation_id.to_string(),
            agent_id: agent_id.to_string(),
            delegate_id: delegate_id.to_string(),
        },
    );
    match outcome {
        window_event_routing::RouteOutcome::Delivered => Ok(()),
        window_event_routing::RouteOutcome::Undelivered => {
            Err("Emit agent work signal failed: no chat window delivered".to_string())
        }
    }
}

/// 委托线程进入时将 conversation_id 插入全局活跃表，离开时自动移除。
/// 工具审批链路通过查表判断当前是否应跳过弹窗（表非空 → 不弹窗，默认拒绝）。
struct NoApprovalDialogGuard<'a> {
    state: &'a AppState,
    conversation_id: String,
}

impl<'a> NoApprovalDialogGuard<'a> {
    fn enter(state: &'a AppState, conversation_id: String) -> Self {
        let mut ids = state
            .delegate_active_ids
            .lock()
            .expect("delegate_active_ids poisoned");
        ids.insert(conversation_id.clone());
        Self {
            state,
            conversation_id,
        }
    }
}

impl<'a> Drop for NoApprovalDialogGuard<'a> {
    fn drop(&mut self) {
        let mut ids = self
            .state
            .delegate_active_ids
            .lock()
            .expect("delegate_active_ids poisoned");
        ids.remove(&self.conversation_id);
    }
}

/// 这一次委托由谁执行：内置候选模型，还是人格指定的外部 CLI。
///
/// 在委托开始时判定一次（见 `delegate_run_thread_to_completion`），之后一路带到真正的
/// 执行点（`send_chat_message_inner` / `run_external_turn`）与正文装配点。中途不再回读
/// 人格配置：同一轮里配置被改，会让「线程按外部建、执行按内置跑」。
enum DelegateExecutionTarget<'a> {
    /// 内置：PAI 自己的调度，模型按候选列表逐个试。
    ///
    /// 模型 id 用 owned：轮椅追问那条路径在 `spawn` 出来的 'static future 里构造它，
    /// 借用会活不过 spawn 边界。
    Builtin { api_config_id: String },
    /// 外部：交给 CLI 跑一次，绑定里带着 backend / program / cwd。
    External { binding: &'a ExternalAgentBinding },
}

/// 外部委托这一轮的停止登记。
///
/// 停止链路是既有那一套：停止方按委托线程键（`delegate_thread_chat_key`）查 inflight
/// 登记，拿到本轮请求号写进待停列表，`run_external_turn` 的 stop_watch 每 200ms 读一次，
/// 命中就取消并杀进程树。委托这边缺的只是「把号登记上去」——不登记，停止方在那个键上
/// 找不到任何号（`request_stop_inflight_chat_round` 在空键上返回 `false`），点停止不会
/// 命中任何东西。
///
/// **只负责登记与摘除，不在这里补停止记号。** 摘登记会顺带 `clear_round_stop_requested`
/// （`core_helpers.rs:99`），在同一个 Drop 里先标后摘等于没标。「父 future 被中途丢弃」
/// 那条路径的取消由执行器自己的令牌兜住（`run_external_turn` 的
/// `CancellationToken::drop_guard`，见本轮交接说明），两条路径各用一种机制，不重叠。
struct ExternalDelegateStopRegistration<'a> {
    state: &'a AppState,
    chat_key: String,
    request_id: String,
}

impl<'a> ExternalDelegateStopRegistration<'a> {
    /// 登记本轮请求号。`Ok(None)` 表示提交期就已经要求停止，这一轮不该开始。
    fn enter(
        state: &'a AppState,
        agent_id: &str,
        conversation_id: &str,
        request_id: &str,
    ) -> Result<Option<Self>, String> {
        let chat_key = inflight_chat_key(agent_id, Some(conversation_id));
        if register_inflight_chat_abort_handle(state, &chat_key, request_id, "")? {
            return Ok(None);
        }
        Ok(Some(Self {
            state,
            chat_key,
            request_id: request_id.to_string(),
        }))
    }
}

impl Drop for ExternalDelegateStopRegistration<'_> {
    fn drop(&mut self) {
        unregister_inflight_chat_round(
            self.state,
            &self.chat_key,
            std::slice::from_ref(&self.request_id),
        );
    }
}

async fn delegate_execute_agent_prompt_limited(
    app_state: &AppState,
    delegate: &DelegateEntry,
    target: DelegateExecutionTarget<'_>,
    root_conversation_id: &str,
    delegate_conversation_id: &str,
    prompt_text: String,
    display_text: Option<String>,
    provider_meta: Value,
    speaker_agent_id: String,
    event_source: &str,
    dispatch_reason: &str,
    request_id: String,
    tool_round_limit: Option<usize>,
) -> Result<SendChatResult, String> {
    // 外部执行没有 PAI 模型：留 `None`，不写空串——空串会被下游当成一个模型 id。
    let model_config_id = match &target {
        DelegateExecutionTarget::Builtin { api_config_id } => Some(api_config_id.clone()),
        DelegateExecutionTarget::External { .. } => None,
    };
    let request = SendChatRequest {
        payload: ChatInputPayload {
            text: Some(prompt_text),
            display_text,
            parts: None,
            images: None,
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: Some(provider_meta),
        },
        session: Some(SessionSelector {
            api_config_id: model_config_id.clone(),
            agent_id: delegate.target_agent_id.clone(),
            conversation_id: Some(delegate_conversation_id.to_string()),
        }),
        speaker_agent_id: Some(speaker_agent_id),
        trace_id: Some(request_id.clone()),
        assistant_message_id: None,
        oldest_queue_created_at: None,
        remote_im_activation_sources: Vec::new(),
        runtime_context: Some(RuntimeContext {
            request_id: Some(request_id.clone()),
            dispatch_id: Some(format!("delegate-dispatch-{}", delegate.delegate_id)),
            origin_conversation_id: Some(root_conversation_id.to_string()),
            target_conversation_id: Some(delegate_conversation_id.to_string()),
            root_conversation_id: Some(root_conversation_id.to_string()),
            executor_agent_id: Some(delegate.target_agent_id.clone()),
            model_config_id,
            event_source: runtime_context_trimmed(Some(event_source)),
            dispatch_reason: runtime_context_trimmed(Some(dispatch_reason)),
            tool_round_limit,
            ..RuntimeContext::default()
        }),
        trigger_only: false,
    };
    let noop_channel = tauri::ipc::Channel::new(|_| Ok(()));
    let _guard = NoApprovalDialogGuard::enter(app_state, delegate_conversation_id.to_string());
    // 外部智能体：执行那一步交给 CLI，不经过内置调度的模型解析与工具循环。
    // 线程创建、归档、状态与根回写仍在 `delegate_run_thread_to_completion` 里统一收口。
    match target {
        DelegateExecutionTarget::External { binding } => {
            // 停止登记只有运行器一个所有者（`delegate_run_thread_to_completion`）：它必须在
            // 「开工」通知之前登记，否则级联停止按线程键取不到号。这里只管执行，不登记不摘除。
            // 委托请求只有文本 prompt，没有用户消息 parts 可提附件。
            run_external_turn(&request, &[], binding, app_state, &noop_channel).await
        }
        DelegateExecutionTarget::Builtin { .. } => {
            send_chat_message_inner(request, app_state, &noop_channel, None).await
        }
    }
}

async fn delegate_execute_agent_prompt(
    app_state: &AppState,
    delegate: &DelegateEntry,
    target: DelegateExecutionTarget<'_>,
    root_conversation_id: &str,
    delegate_conversation_id: &str,
    prompt_text: String,
    display_text: Option<String>,
    provider_meta: Value,
    speaker_agent_id: String,
    event_source: &str,
    dispatch_reason: &str,
    request_id: String,
) -> Result<SendChatResult, String> {
    delegate_execute_agent_prompt_limited(
        app_state,
        delegate,
        target,
        root_conversation_id,
        delegate_conversation_id,
        prompt_text,
        display_text,
        provider_meta,
        speaker_agent_id,
        event_source,
        dispatch_reason,
        request_id,
        None,
    )
    .await
}

async fn delegate_execute_agent_initial_run(
    app_state: &AppState,
    delegate: &DelegateEntry,
    target: DelegateExecutionTarget<'_>,
    root_conversation_id: &str,
    delegate_conversation_id: &str,
) -> Result<SendChatResult, String> {
    // 外部执行只送用户原话：任务书里的 [系统提醒] 段是写给内置子智能体的，
    // 外部 CLI 自带系统提示，再塞一段等于二次注入。`work_type` 同理：它是内置子智能体的
    // 类型提示词，外部执行者拿不到，也不会被本函数补上。
    let prompt_text = match &target {
        DelegateExecutionTarget::External { .. } => delegate.prompt.clone(),
        DelegateExecutionTarget::Builtin { .. } => {
            delegate_build_task_prompt_block(&delegate.title, &delegate.prompt)
        }
    };
    delegate_execute_agent_prompt(
        app_state,
        delegate,
        target,
        root_conversation_id,
        delegate_conversation_id,
        prompt_text,
        None,
        delegate_build_trigger_provider_meta(delegate, root_conversation_id),
        delegate.source_agent_id.clone(),
        "delegate_trigger",
        "delegate_send",
        format!("delegate-request-{}", delegate.delegate_id),
    )
    .await
}

fn delegate_runtime_thread_touch(
    app_state: &AppState,
    delegate_id: &str,
) -> Result<(), String> {
    delegate_runtime_thread_modify(app_state, delegate_id, |thread| {
        thread.conversation.updated_at = now_iso();
        Ok(())
    })
}

/// 目标智能体的外部执行配置：`Some` 表示执行那一步交给外部 CLI。
///
/// 判据取自人格本身，不看会话元数据：委托会话不在正式会话库里，从会话侧读绑定
/// 只会永远读到 `None`。空 backend 已被 `normalize_agent` 归一成 `None`，
/// 所以 `Some` 就是「这是外部智能体」，不需要在这里再判一次 backend。
fn delegate_external_spec(state: &AppState, agent_id: &str) -> Option<ExternalAgentSpec> {
    state_read_agents_cached(state)
        .ok()?
        .iter()
        .find(|agent| agent.id == agent_id)
        .and_then(|agent| agent.external.clone())
}

async fn delegate_run_thread_to_completion(
    app_state: AppState,
    delegate: DelegateEntry,
    target_api_config_ids: Vec<String>,
    parent_chat_session_key: Option<String>,
    work_type: Option<DelegateWorkType>,
) -> Result<SendChatResult, String> {
    // 执行者在这里判定一次，之后一路带下去：建线程 → 装配正文 → 真正执行。
    // 不在下游再读人格配置，否则同一轮里配置被改会让线程与执行各按一套走。
    let external_binding = delegate_external_spec(&app_state, &delegate.target_agent_id)
        .as_ref()
        .map(binding_from_spec);
    // 外部智能体没有 PAI 模型：线程照建（会话壳、工作区、归档都靠它），模型留空。
    let primary_api_config_id = match (&external_binding, target_api_config_ids.first()) {
        (Some(_), _) => None,
        (None, Some(api_config_id)) => Some(api_config_id.to_string()),
        (None, None) => {
            return Err(format!("人格没有可用模型，agentId={}", delegate.target_agent_id))
        }
    };
    let workspace_snapshot = delegate_capture_workspace_snapshot(
        &app_state,
        &delegate.conversation_id,
        parent_chat_session_key.as_deref(),
    );
    let delegate_thread_id = match delegate_runtime_thread_create(
        &app_state,
        &delegate,
        primary_api_config_id.as_deref(),
        workspace_snapshot,
        parent_chat_session_key,
        work_type,
    ) {
        Ok(value) => value,
        Err(err) => {
            if let Err(status_err) = delegate_store_update_status(
                &app_state.data_path,
                &delegate.delegate_id,
                DELEGATE_STATUS_FAILED,
            ) {
                runtime_log_error(format!(
                    "[工具] 创建失败后更新委托状态失败 状态={} 原因={}",
                    DELEGATE_STATUS_FAILED,
                    status_err
                ));
            }
            remote_im_request_24h_maintenance_for_conversation(
                app_state.clone(),
                &delegate.conversation_id,
            );
            emit_conversation_delegate_status_updated(
                &app_state,
                &delegate.conversation_id,
                &delegate.delegate_id,
                DELEGATE_STATUS_FAILED,
            );
            return Err(err);
        }
    };
    // 外部路径的停止登记必须早于「开工」通知。
    //
    // 判据是观察方：开工信号一发出，前端就把这个委托算成「在跑」；级联停止
    // （`abort_delegate_runtime_descendants_by_parent_context`）按线程库枚举线程，再按
    // `delegate_thread_chat_key` 去 inflight 表取号——这一刻线程已经建好、能被枚举到，
    // 但登记还没做，`request_stop_inflight_chat_round` 在空键上返回 false，停止静默落空。
    // 所以登记提到发出通知之前。窗口只剩「线程还没建」那一小段：那时没有线程可被枚举，
    // 也没有键可登记，不在本次范围内。
    //
    // 登记与摘除**只有这一个所有者**：`DelegateExecutionTarget::External` 只在本函数构造，
    // 会话轮椅等其它入口恒为 `Builtin`，不下沉登记。内置路径不在这里登记，行为保持原样。
    let mut pre_run_failure: Option<String> = None;
    let external_stop_registration = if external_binding.is_some() {
        match ExternalDelegateStopRegistration::enter(
            &app_state,
            &delegate.target_agent_id,
            &delegate_thread_id,
            &format!("delegate-request-{}", delegate.delegate_id),
        ) {
            Ok(Some(registration)) => Some(registration),
            // 提交期就已要求停止：这一轮不该开始，按取消收口。
            Ok(None) => {
                pre_run_failure = Some(CHAT_ABORTED_BY_USER_ERROR.to_string());
                None
            }
            // 停不掉的进程不许启动：登记失败就明确失败，走下面既有的归档与状态收尾。
            Err(err) => {
                runtime_log_error(format!(
                    "[工具] 登记委托停止入口失败 函数=delegate_run_thread_to_completion 执行者=external 原因={}",
                    err
                ));
                pre_run_failure = Some(format!("登记委托停止入口失败：{err}"));
                None
            }
        }
    } else {
        None
    };
    // 不会真的跑起来的这一轮不宣布开工：否则多一对「开工—停工」闪一下。
    if pre_run_failure.is_none() {
        if let Err(err) = emit_agent_work_signal(
            &app_state,
            AGENT_WORK_EVENT_START,
            &delegate.conversation_id,
            &delegate.target_agent_id,
            &delegate.delegate_id,
        ) {
            runtime_log_error(format!(
                "[工具] 推送开工信号失败 函数=delegate_run_thread_to_completion 原因={}",
                err
            ));
        }
    }
    // 两种执行者显式分开：内置按候选模型逐个试，外部交给 CLI 跑且只跑一次
    // （一次委托 = 一条消息 = 一次进程生命周期，失败不换「下一个模型」重跑）。
    // 登记循环里的候选模型只服务内置执行者，外部那条不走它。
    let run_result = if let Some(err) = pre_run_failure {
        Err(err)
    } else if let Some(binding) = external_binding.as_ref() {
        if let Err(err) = delegate_runtime_thread_touch(&app_state, &delegate_thread_id) {
            runtime_log_error(format!(
                "[工具] 更新运行模型失败 函数=delegate_run_thread_to_completion 执行者=external 原因={}",
                err
            ));
        }
        delegate_execute_agent_initial_run(
            &app_state,
            &delegate,
            DelegateExecutionTarget::External { binding },
            &delegate.conversation_id,
            &delegate_thread_id,
        )
        .await
    } else {
        let mut run_result = Err("未尝试任何候选模型".to_string());
        let mut errors = Vec::<String>::new();
        for api_config_id in target_api_config_ids.iter() {
            if let Err(err) = delegate_runtime_thread_touch(&app_state, &delegate_thread_id) {
                runtime_log_error(format!(
                    "[工具] 更新运行模型失败 函数=delegate_run_thread_to_completion 模型配置={} 原因={}",
                    api_config_id,
                    err
                ));
            }
            match delegate_execute_agent_initial_run(
                &app_state,
                &delegate,
                DelegateExecutionTarget::Builtin {
                    api_config_id: api_config_id.clone(),
                },
                &delegate.conversation_id,
                &delegate_thread_id,
            )
            .await
            {
                Ok(result) => {
                    run_result = Ok(result);
                    break;
                }
                Err(err) => {
                    // 用户打断不是模型失败：不累积、不换候选，直接按取消收口，
                    // 否则消息会变成「人格所有候选模型均失败：…CHAT_ABORTED_BY_USER」。
                    if err == CHAT_ABORTED_BY_USER_ERROR {
                        run_result = Err(err);
                        break;
                    }
                    errors.push(err.clone());
                    run_result = Err(format!("人格所有候选模型均失败：{}", errors.join(" | ")));
                }
            }
        }
        run_result
    };
    // 执行结束即摘登记：归档、状态更新、回写都不该再被「停止」打到。
    drop(external_stop_registration);
    match run_result {
        Ok(result) => {
            let completed_at = now_iso();
            if let Err(err) =
                delegate_runtime_thread_archive(&app_state, &delegate_thread_id, &completed_at)
            {
                runtime_log_error(format!(
                    "[工具] 归档运行线程失败 函数=delegate_run_thread_to_completion 状态={} 归档时间={} 原因={}",
                    DELEGATE_STATUS_COMPLETED,
                    completed_at,
                    err
                ));
            }
            if let Err(err) = delegate_store_update_status(
                &app_state.data_path,
                &delegate.delegate_id,
                DELEGATE_STATUS_COMPLETED,
            ) {
                runtime_log_error(format!(
                    "[工具] 更新委托状态失败 函数=delegate_run_thread_to_completion 状态={} 原因={}",
                    DELEGATE_STATUS_COMPLETED,
                    err
                ));
            }
            remote_im_request_24h_maintenance_for_conversation(
                app_state.clone(),
                &delegate.conversation_id,
            );
            emit_conversation_delegate_status_updated(
                &app_state,
                &delegate.conversation_id,
                &delegate.delegate_id,
                DELEGATE_STATUS_COMPLETED,
            );
            if let Err(err) = emit_agent_work_signal(
                &app_state,
                AGENT_WORK_EVENT_STOP,
                &delegate.conversation_id,
                &delegate.target_agent_id,
                &delegate.delegate_id,
            ) {
                runtime_log_error(format!(
                    "[工具] 推送停工信号失败 函数=delegate_run_thread_to_completion 原因={}",
                    err
                ));
            }
            Ok(result)
        }
        Err(err) => {
            let archived_at = now_iso();
            if let Err(remove_err) =
                delegate_runtime_thread_archive(&app_state, &delegate_thread_id, &archived_at)
            {
                runtime_log_error(format!(
                    "[工具] 归档运行线程失败 函数=delegate_run_thread_to_completion 状态={} 归档时间={} 原因={}",
                    DELEGATE_STATUS_FAILED,
                    archived_at,
                    remove_err
                ));
            }
            if let Err(status_err) = delegate_store_update_status(
                &app_state.data_path,
                &delegate.delegate_id,
                DELEGATE_STATUS_FAILED,
            ) {
                runtime_log_error(format!(
                    "[工具] 更新委托状态失败 函数=delegate_run_thread_to_completion 状态={} 原因={}",
                    DELEGATE_STATUS_FAILED,
                    status_err
                ));
            }
            remote_im_request_24h_maintenance_for_conversation(
                app_state.clone(),
                &delegate.conversation_id,
            );
            emit_conversation_delegate_status_updated(
                &app_state,
                &delegate.conversation_id,
                &delegate.delegate_id,
                DELEGATE_STATUS_FAILED,
            );
            if let Err(stop_err) = emit_agent_work_signal(
                &app_state,
                AGENT_WORK_EVENT_STOP,
                &delegate.conversation_id,
                &delegate.target_agent_id,
                &delegate.delegate_id,
            ) {
                runtime_log_error(format!(
                    "[工具] 推送停工信号失败 函数=delegate_run_thread_to_completion 原因={}",
                    stop_err
                ));
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod delegate_session_parse_tests {
    use super::*;

    /// 任务书只吃 `prompt`：旧行的 why / todo 不会渗进来，正文逐字保留。
    #[test]
    fn delegate_task_prompt_block_should_only_carry_prompt() {
        let block = delegate_build_task_prompt_block("看一下这个改动", "要做什么：检查 X\n为什么：因为 Y");
        let text = block.to_string();

        assert!(text.contains("子智能体咨询：看一下这个改动"));
        assert!(text.contains("要做什么：检查 X\n为什么：因为 Y"));
        assert!(text.contains("[任务]"));
        // 分段标签不再出现：任务书里没有 [背景] / [待办] 这类段。
        assert!(!text.contains("[背景]"));
        assert!(!text.contains("[待办]"));
    }

    #[test]
    fn delegate_session_conversation_id_should_extract_conversation_part() {
        assert_eq!(
            delegate_session_conversation_id("agent-1::convo-123"),
            Some("convo-123".to_string())
        );
        assert_eq!(
            delegate_session_conversation_id(" agent-1 :: convo-123 "),
            Some("convo-123".to_string())
        );
        assert_eq!(
            delegate_session_conversation_id("agent-1::convo-123::remote_reply_delegate:tag"),
            Some("convo-123".to_string())
        );
    }

    #[test]
    fn delegate_session_conversation_id_should_be_none_without_conversation_part() {
        assert_eq!(delegate_session_conversation_id("agent-1"), None);
        assert_eq!(delegate_session_conversation_id("agent-1::"), None);
        assert_eq!(delegate_session_conversation_id("agent-1::  "), None);
        assert_eq!(delegate_session_conversation_id(""), None);
    }
}
