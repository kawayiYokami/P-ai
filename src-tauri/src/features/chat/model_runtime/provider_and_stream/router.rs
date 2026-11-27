fn replace_disabled_multimodal_with_text(
    prepared: &mut PreparedPrompt,
    enable_image: bool,
    enable_audio: bool,
) -> (usize, usize, usize, usize) {
    let mut history_images = 0usize;
    let mut history_audios = 0usize;
    let mut latest_images = 0usize;
    let mut latest_audios = 0usize;

    for hm in &mut prepared.history_messages {
        if hm.role != "user" {
            continue;
        }
        if !enable_image && !hm.images.is_empty() {
            let count = hm.images.len();
            history_images += count;
            hm.images.clear();
        }
        if !enable_audio && !hm.audios.is_empty() {
            let count = hm.audios.len();
            history_audios += count;
            hm.audios.clear();
        }
    }

    if !enable_image && !prepared.latest_images.is_empty() {
        latest_images = prepared.latest_images.len();
        prepared.latest_images.clear();
    }
    if !enable_audio && !prepared.latest_audios.is_empty() {
        latest_audios = prepared.latest_audios.len();
        prepared.latest_audios.clear();
    }

    (history_images, history_audios, latest_images, latest_audios)
}

#[cfg(test)]
mod router_multimodal_filter_tests {
    use super::*;

    #[test]
    fn replace_disabled_multimodal_with_text_should_only_drop_disabled_binaries() {
        let mut prepared = PreparedPrompt {
            preamble: String::new(),
            history_messages: vec![PreparedHistoryMessage {
                role: "user".to_string(),
                text: "历史消息".to_string(),
                extra_text_blocks: Vec::new(),
                user_time_text: None,
                images: vec![PreparedBinaryPayload {
                    label: "图片#1".to_string(),
                    mime: "image/png".to_string(),
                    content: "history-base64".to_string(),
                    saved_path: Some("downloads/history.png".to_string()),
                    source_dimensions: None,
                    prepared_dimensions: None,
                }],
                audios: Vec::new(),
                tool_calls: None,
                tool_call_id: None,
                reasoning_content: None,
            }],
            latest_user_text: "最新消息".to_string(),
            latest_user_meta_text: String::new(),
            latest_user_extra_text: String::new(),
            latest_user_extra_blocks: Vec::new(),
            latest_user_trailing_blocks: Vec::new(),
            latest_images: vec![PreparedBinaryPayload {
                label: "图片#1".to_string(),
                mime: "image/png".to_string(),
                content: "latest-base64".to_string(),
                saved_path: Some("downloads/latest.png".to_string()),
                source_dimensions: None,
                prepared_dimensions: None,
            }],
            latest_audios: Vec::new(),
        };

        let counts = replace_disabled_multimodal_with_text(&mut prepared, false, true);

        assert_eq!(counts, (1, 0, 1, 0));
        assert!(prepared.history_messages[0].images.is_empty());
        assert!(prepared.latest_images.is_empty());
        assert!(prepared.history_messages[0].extra_text_blocks.is_empty());
        assert!(prepared_prompt_latest_user_extra_blocks(&prepared).is_empty());
    }
}

fn prepared_has_any_history_image(prepared: &PreparedPrompt) -> bool {
    prepared
        .history_messages
        .iter()
        .any(|hm| hm.role == "user" && !hm.images.is_empty())
}

fn append_unavailable_tool_notices_to_prepared(
    prepared: &mut PreparedPrompt,
    notices: &[String],
) {
    let merged = notices
        .iter()
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>();
    if merged.is_empty() {
        return;
    }
    let block = prompt_xml_block(
        "unavailable tool notices",
        merged.iter().map(|item| item.to_string()).collect::<Vec<_>>().join("\n"),
    );
    prepared_prompt_append_latest_user_extra_block(prepared, block);
}

fn apply_cached_system_message_user_fallback_to_prepared(
    prepared: &mut PreparedPrompt,
    base_url: &str,
    app_state: Option<&AppState>,
) {
    if provider_system_message_user_fallback(app_state, base_url)
        && move_system_preamble_to_user_prompt(prepared)
    {
        runtime_log_warn(format!(
            "[聊天] 地址={} 已在本次运行内启用 system->user 降级，当前回合直接改写提示词",
            base_url
        ));
    }
}

async fn retry_openai_responses_with_system_message_user_fallback(
    api_config: &ResolvedApiConfig,
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    model_name: &str,
    err: String,
    prepared: PreparedPrompt,
    app_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    chat_session_key: &str,
    tool_manifest_for_log: &mut Option<Value>,
    allow_tools: bool,
    usage_conversation_id: Option<&str>,
    request_max_attempts: u32,
    // 本轮调度：发起流式与工具执行归它的状态 5/6。
    round: &mut DispatchRound,
) -> Result<ModelReply, String> {
    if let Err(mark_err) =
        provider_mark_system_message_user_fallback(app_state, &api_config.base_url)
    {
        runtime_log_warn(format!(
            "[聊天] 标记本次运行内 system->user 降级失败 地址={} 原因={}",
            api_config.base_url, mark_err
        ));
    }
    let mut fallback = prepared;
    if !move_system_preamble_to_user_prompt(&mut fallback) {
        return Err(err);
    }
    runtime_log_warn(format!(
        "[聊天] 检测到上游不支持 system message，已在本次运行内切换 system->user 降级重试 地址={} 模型={} 原因={}",
        api_config.base_url, model_name, err
    ));
    if allow_tools {
        let tool_assembly = prepare_openai_style_tool_assembly(
            app_config,
            selected_api,
            agent,
            &mut fallback,
            app_state,
            chat_session_key,
            tool_manifest_for_log,
        )
        .await?;
        execute_openai_style_request(
            app_config,
            agent,
            api_config,
            selected_api,
            model_name,
            fallback,
            tool_assembly,
            false,
            on_delta,
            max_tool_iterations,
            app_state,
            auto_compaction_context,
            round_send_target,
            chat_session_key,
            usage_conversation_id,
            request_max_attempts,
            round,
        )
        .await
    } else {
        call_model_openai_responses(
            api_config,
            model_name,
            fallback,
            Some(on_delta),
            app_state,
            usage_conversation_id,
            request_max_attempts,
        )
        .await
    }
}

// ==================== 工具循环适配器解析 ====================

/// 按本轮请求格式解析 genai 适配器族。
///
/// 这是「流式工具循环」的唯一判定来源：调用点与状态 5 都用它，不再各自判定。
/// 非流式分支不在此列——它覆盖 `is_genai_chat()` 全族，口径与这里不同。
fn resolve_round_adapter_kind(
    api_config: &ResolvedApiConfig,
    selected_api: &ApiConfig,
    model_name: &str,
) -> genai::adapter::AdapterKind {
    use genai::adapter::AdapterKind;
    if matches!(
        selected_api.request_format,
        RequestFormat::DeepSeek | RequestFormat::DeepSeekKimi
    ) {
        resolve_provider_genai_adapter_kind(
            api_config,
            model_name,
            openai_style_adapter_kind_for_deepseek_kimi(api_config, model_name),
        )
    } else if selected_api.request_format.is_openai_responses_family() {
        resolve_provider_genai_adapter_kind(api_config, model_name, AdapterKind::OpenAIResp)
    } else if selected_api.request_format.is_gemini() {
        resolve_provider_genai_adapter_kind(api_config, model_name, AdapterKind::Gemini)
    } else if selected_api.request_format.is_anthropic() {
        resolve_provider_genai_adapter_kind(api_config, model_name, AdapterKind::Anthropic)
    } else {
        resolve_provider_genai_adapter_kind(api_config, model_name, AdapterKind::OpenAI)
    }
}

/// 状态 5 自建工具循环运行时所需的装配产物。
pub(crate) struct RoundToolLoopAssembly {
    pub(crate) tool_assembly: RuntimeToolAssembly,
    pub(crate) adapter_kind: genai::adapter::AdapterKind,
}

/// 一次性装配「轮次工具循环输入」：工具定义 + 适配器族。
///
/// 状态 5 的钩子拿到它就能直接 `attach_genai_tool_loop_runtime`，
/// 不必再穿过 provider 薄壳那一层。判定口径与流式薄壳完全一致（同一个
/// `resolve_round_adapter_kind`、同一个 `assemble_runtime_tools`）。
pub(crate) async fn assemble_round_tool_loop_inputs(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    api_config: &ResolvedApiConfig,
    agent: &AgentProfile,
    model_name: &str,
    app_state: Option<&AppState>,
    chat_session_key: &str,
) -> RoundToolLoopAssembly {
    let tool_assembly =
        assemble_runtime_tools(app_config, selected_api, agent, app_state, chat_session_key).await;
    let adapter_kind = resolve_round_adapter_kind(api_config, selected_api, model_name);
    RoundToolLoopAssembly {
        tool_assembly,
        adapter_kind,
    }
}

async fn dispatch_openai_style_call(
    app_config: &AppConfig,
    agent: &AgentProfile,
    api_config: &ResolvedApiConfig,
    selected_api: &ApiConfig,
    model_name: &str,
    prepared: PreparedPrompt,
    tool_assembly: RuntimeToolAssembly,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    app_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    request_max_attempts: u32,
    // 本轮调度：工具循环的状态 5/6 在这个实例上跑完。
    round: &mut DispatchRound,
) -> Result<ModelReply, String> {
    if matches!(selected_api.request_format, RequestFormat::DeepSeek | RequestFormat::DeepSeekKimi) {
        call_model_deepseek_kimi_with_tools(
            app_config,
            agent,
            api_config,
            selected_api,
            model_name,
            prepared,
            tool_assembly,
            on_delta,
            max_tool_iterations,
            app_state,
            auto_compaction_context,
            round_send_target,
            chat_session_key,
            usage_conversation_id,
            request_max_attempts,
            round,
        )
        .await
    } else if selected_api.request_format.is_openai_responses_family() {
        call_model_openai_responses_with_tools(
            app_config,
            agent,
            api_config,
            selected_api,
            model_name,
            prepared,
            tool_assembly,
            on_delta,
            max_tool_iterations,
            app_state,
            auto_compaction_context,
            round_send_target,
            chat_session_key,
            usage_conversation_id,
            request_max_attempts,
            round,
        )
        .await
    } else {
        call_model_openai_with_tools(
            app_config,
            agent,
            api_config,
            selected_api,
            model_name,
            prepared,
            tool_assembly,
            on_delta,
            max_tool_iterations,
            app_state,
            auto_compaction_context,
            round_send_target,
            chat_session_key,
            usage_conversation_id,
            request_max_attempts,
            round,
        )
        .await
    }
}

async fn prepare_openai_style_tool_assembly(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    prepared: &mut PreparedPrompt,
    app_state: Option<&AppState>,
    chat_session_key: &str,
    tool_manifest_for_log: &mut Option<Value>,
) -> Result<Option<RuntimeToolAssembly>, String> {
    if !selected_api.enable_tools {
        return Ok(None);
    }
    let tool_assembly = assemble_runtime_tools(
        app_config,
        selected_api,
        agent,
        app_state,
        chat_session_key,
    )
    .await;
    append_unavailable_tool_notices_to_prepared(
        prepared,
        &tool_assembly.unavailable_tool_notices,
    );
    *tool_manifest_for_log = runtime_tool_names_for_log(&tool_assembly);
    Ok(Some(tool_assembly))
}

async fn execute_openai_style_request(
    app_config: &AppConfig,
    agent: &AgentProfile,
    api_config: &ResolvedApiConfig,
    selected_api: &ApiConfig,
    model_name: &str,
    prepared: PreparedPrompt,
    tool_assembly: Option<RuntimeToolAssembly>,
    prefer_non_stream: bool,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    app_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    request_max_attempts: u32,
    // 本轮调度：走流式工具循环时由它的状态 5/6 驱动；非流式分支不碰它。
    round: &mut DispatchRound,
) -> Result<ModelReply, String> {
    match tool_assembly {
        Some(tool_assembly) if !tool_assembly.tools.is_empty() => {
            if prefer_non_stream {
                match selected_api.request_format {
                    RequestFormat::DeepSeek | RequestFormat::DeepSeekKimi => {
                        call_model_deepseek_kimi_non_stream_with_tools(
                            app_config,
                            agent,
                            api_config,
                            selected_api,
                            model_name,
                            prepared,
                            tool_assembly,
                            on_delta,
                            max_tool_iterations,
                            app_state,
                            auto_compaction_context,
                            round_send_target,
                            chat_session_key,
                            usage_conversation_id,
                            request_max_attempts,
                        )
                        .await
                    }
                    format if format.is_genai_chat() || format.is_auto() => {
                        call_model_openai_non_stream_with_tools(
                            app_config,
                            agent,
                            api_config,
                            selected_api,
                            model_name,
                            prepared,
                            tool_assembly,
                            on_delta,
                            max_tool_iterations,
                            app_state,
                            auto_compaction_context,
                            round_send_target,
                            chat_session_key,
                            usage_conversation_id,
                            request_max_attempts,
                        )
                        .await
                    }
                    _ => Err(format!(
                        "Request format '{}' does not support non-stream fallback.",
                        selected_api.request_format
                    )),
                }
            } else {
                dispatch_openai_style_call(
                    app_config,
                    agent,
                    api_config,
                    selected_api,
                    model_name,
                    prepared,
                    tool_assembly,
                    on_delta,
                    max_tool_iterations,
                    app_state,
                    auto_compaction_context,
                    round_send_target,
                    chat_session_key,
                    usage_conversation_id,
                    request_max_attempts,
                    round,
                )
                .await
            }
        }
        _ => {
            if selected_api.request_format.is_openai_responses_family() {
                call_model_openai_responses(
                    api_config,
                    model_name,
                    prepared,
                    Some(on_delta),
                    app_state,
                    usage_conversation_id,
                    request_max_attempts,
                )
                .await
            } else if prefer_non_stream {
                call_model_genai_non_stream(
                    api_config,
                    model_name,
                    prepared,
                    app_state,
                    usage_conversation_id,
                    request_max_attempts,
                )
                .await
            } else {
                call_model_genai_stream(
                    api_config,
                    model_name,
                    prepared,
                    app_state,
                    usage_conversation_id,
                    request_max_attempts,
                )
                .await
            }
        }
    }
}

async fn call_openai_style_non_stream_fallback(
    api_config: &ResolvedApiConfig,
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    model_name: &str,
    mut prepared: PreparedPrompt,
    app_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    chat_session_key: &str,
    tool_manifest_for_log: &mut Option<Value>,
    usage_conversation_id: Option<&str>,
    request_max_attempts: u32,
    // 本轮调度：非流式分支不用它，只在内部回退到流式时继续往下传。
    round: &mut DispatchRound,
) -> Result<ModelReply, String> {
    let tool_assembly = prepare_openai_style_tool_assembly(
        app_config,
        selected_api,
        agent,
        &mut prepared,
        app_state,
        chat_session_key,
        tool_manifest_for_log,
    )
    .await?;
    execute_openai_style_request(
        app_config,
        agent,
        api_config,
        selected_api,
        model_name,
        prepared,
        tool_assembly,
        true,
        on_delta,
        max_tool_iterations,
        app_state,
        auto_compaction_context,
        round_send_target,
        chat_session_key,
        usage_conversation_id,
        request_max_attempts,
        round,
    )
    .await
}

async fn call_model_dispatch(
    api_config: &ResolvedApiConfig,
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    model_name: &str,
    prepared: PreparedPrompt,
    app_state: Option<&AppState>,
    auto_compaction_context: Option<&ToolLoopAutoCompactionContext>,
    round_send_target: Option<&RemoteImRoundSendTarget>,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    max_tool_iterations: usize,
    chat_session_key: &str,
    usage_conversation_id: Option<&str>,
    request_max_attempts: u32,
    // 本轮调度：工具循环的状态 5/6 在这个实例上跑完。
    round: &mut DispatchRound,
) -> ModelCallExecutionResult {
    let mut prepared = prepared;
    let _ = replace_disabled_multimodal_with_text(
        &mut prepared,
        selected_api.enable_image,
        selected_api.enable_audio,
    );
    let started_at = std::time::Instant::now();
    // 模型健康度：一次 `call_model_dispatch` 就是一次真实请求尝试（外层 candidate / attempt
    // 循环每转一圈都会进来一次）。入口计数与出口记结果必须在这一个函数作用域里配对——
    // 拆到调用方就成了「入口在这儿、出口在那儿」，漏记一次很难查。
    let health_provider_key = usage_provider_key_from_api_config(api_config);
    if selected_api.request_format.is_openai_responses_family() {
        apply_cached_system_message_user_fallback_to_prepared(
            &mut prepared,
            &api_config.base_url,
            app_state,
        );
    }
    let headers = masked_auth_headers(&api_config.api_key);
    let mut tool_manifest_for_log: Option<Value> = None;
    let supports_non_stream_fallback =
        request_format_supports_non_stream_fallback(selected_api.request_format);
    let prefer_non_stream = supports_non_stream_fallback
        && provider_streaming_disabled(
            app_state,
            selected_api.request_format,
            &api_config.base_url,
            model_name,
        );
    let result: Result<ModelReply, String> = async {
    if selected_api.request_format.is_gemini() {
        if selected_api.enable_tools
            && prepared.latest_images.is_empty()
            && prepared.latest_audios.is_empty()
        {
            let RoundToolLoopAssembly {
                tool_assembly,
                adapter_kind,
            } = assemble_round_tool_loop_inputs(
                app_config,
                selected_api,
                api_config,
                agent,
                model_name,
                app_state,
                chat_session_key,
            )
            .await;
            append_unavailable_tool_notices_to_prepared(
                &mut prepared,
                &tool_assembly.unavailable_tool_notices,
            );
            if tool_assembly.tools.is_empty() {
                call_model_gemini(
                    api_config,
                    model_name,
                    prepared,
                    app_state,
                    usage_conversation_id,
                    request_max_attempts,
                )
                .await
            } else {
                tool_manifest_for_log = runtime_tool_names_for_log(&tool_assembly);
                call_model_gemini_with_tools(
                    app_config,
                    agent,
                    api_config,
                    selected_api,
                    model_name,
                    prepared,
                    tool_assembly,
                    adapter_kind,
                    on_delta,
                    max_tool_iterations,
                    app_state,
                    auto_compaction_context,
                    round_send_target,
                    chat_session_key,
                    usage_conversation_id,
                    request_max_attempts,
                    round,
                )
                .await
            }
        } else {
            call_model_gemini(
                api_config,
                model_name,
                prepared,
                app_state,
                usage_conversation_id,
                request_max_attempts,
            )
            .await
        }
    } else if selected_api.request_format.is_anthropic() {
        if selected_api.enable_tools
            && prepared.latest_images.is_empty()
            && prepared.latest_audios.is_empty()
        {
            let tool_assembly = assemble_runtime_tools(
                app_config,
                selected_api,
                agent,
                app_state,
                chat_session_key,
            )
            .await;
            append_unavailable_tool_notices_to_prepared(
                &mut prepared,
                &tool_assembly.unavailable_tool_notices,
            );
            if tool_assembly.tools.is_empty() {
                call_model_anthropic(
                    api_config,
                    model_name,
                    prepared,
                    app_state,
                    usage_conversation_id,
                    request_max_attempts,
                )
                .await
            } else {
                tool_manifest_for_log = runtime_tool_names_for_log(&tool_assembly);
                call_model_anthropic_with_tools(
                    app_config,
                    agent,
                    api_config,
                    selected_api,
                    model_name,
                    prepared,
                    tool_assembly,
                    on_delta,
                    max_tool_iterations,
                    app_state,
                    auto_compaction_context,
                    round_send_target,
                    chat_session_key,
                    usage_conversation_id,
                    request_max_attempts,
                    round,
                )
                .await
            }
        } else {
            call_model_anthropic(
                api_config,
                model_name,
                prepared,
                app_state,
                usage_conversation_id,
                request_max_attempts,
            )
            .await
        }
    } else if selected_api.request_format.is_openai_style() {
        if prefer_non_stream {
            if selected_api.enable_tools {
                runtime_log_info(format!(
                    "[聊天] 地址={} 已在本次运行内禁用流式，当前回合改用非流式请求并尽量保留工具调用",
                    api_config.base_url
                ));
            }
            call_openai_style_non_stream_fallback(
                api_config,
                app_config,
                selected_api,
                agent,
                model_name,
                prepared,
                app_state,
                auto_compaction_context,
                round_send_target,
                on_delta,
                max_tool_iterations,
                chat_session_key,
                &mut tool_manifest_for_log,
                usage_conversation_id,
                request_max_attempts,
                round,
            )
            .await
        } else {
            let tool_assembly = prepare_openai_style_tool_assembly(
                app_config,
                selected_api,
                agent,
                &mut prepared,
                app_state,
                chat_session_key,
                &mut tool_manifest_for_log,
            )
            .await?;
            let stream_result = execute_openai_style_request(
                app_config,
                agent,
                api_config,
                selected_api,
                model_name,
                prepared.clone(),
                tool_assembly,
                false,
                on_delta,
                max_tool_iterations,
                app_state,
                auto_compaction_context,
                round_send_target,
                chat_session_key,
                usage_conversation_id,
                request_max_attempts,
                round,
            )
            .await;
            match stream_result {
                Ok(reply) => {
                    if supports_non_stream_fallback {
                        if let Err(clear_err) = provider_clear_streaming_disabled(
                            app_state,
                            selected_api.request_format,
                            &api_config.base_url,
                            model_name,
                        ) {
                            runtime_log_warn(format!(
                                "[聊天] 清理流式降级缓存失败 地址={} 模型={} 原因={}",
                                api_config.base_url, model_name, clear_err
                            ));
                        }
                    }
                    Ok(reply)
                }
                Err(err)
                    if selected_api.request_format.is_openai_responses_family()
                        && is_system_message_not_allowed_error(&err) =>
                {
                    retry_openai_responses_with_system_message_user_fallback(
                        api_config,
                        app_config,
                        selected_api,
                        agent,
                        model_name,
                        err,
                        prepared,
                        app_state,
                        auto_compaction_context,
                        round_send_target,
                        on_delta,
                        max_tool_iterations,
                        chat_session_key,
                        &mut tool_manifest_for_log,
                        true,
                        usage_conversation_id,
                        request_max_attempts,
                        round,
                    )
                    .await
                }
                Err(err)
                    if supports_non_stream_fallback
                        && !is_image_unsupported_error(&err)
                        && is_streaming_request_payload_format_error(&err) =>
                {
                    if let Err(mark_err) =
                        provider_mark_streaming_disabled(
                            app_state,
                            selected_api.request_format,
                            &api_config.base_url,
                            model_name,
                        )
                    {
                        runtime_log_warn(format!(
                            "[聊天] 标记本次运行内非流式 base_url 失败 地址={} 原因={}",
                            api_config.base_url, mark_err
                        ));
                    }
                    runtime_log_warn(format!(
                        "[聊天] 流式失败，已在本次运行内切换非流式重试 地址={} 模型={} 原因={}",
                        api_config.base_url, model_name, err
                    ));
                    if selected_api.enable_tools {
                        runtime_log_warn(format!(
                            "[聊天] 当前 API 已启用工具，非流式兜底将继续尝试工具调用 地址={}",
                            api_config.base_url
                        ));
                    }
                    call_openai_style_non_stream_fallback(
                        api_config,
                        app_config,
                        selected_api,
                        agent,
                        model_name,
                        prepared,
                        app_state,
                        auto_compaction_context,
                        round_send_target,
                        on_delta,
                        max_tool_iterations,
                        chat_session_key,
                        &mut tool_manifest_for_log,
                        usage_conversation_id,
                        request_max_attempts,
                        round,
                    )
                    .await
                }
                Err(err)
                    if (!prepared.latest_images.is_empty() || prepared_has_any_history_image(&prepared))
                        && is_image_unsupported_error(&err) =>
                {
                    runtime_log_info(format!(
                        "[聊天] 模型不支持图片输入，回退到纯文本请求 原因={}",
                        err
                    ));
                    let mut fallback = prepared;
                    let _ = replace_disabled_multimodal_with_text(&mut fallback, false, true);
                    let tool_assembly = prepare_openai_style_tool_assembly(
                        app_config,
                        selected_api,
                        agent,
                        &mut fallback,
                        app_state,
                        chat_session_key,
                        &mut tool_manifest_for_log,
                    )
                    .await?;
                    execute_openai_style_request(
                        app_config,
                        agent,
                        api_config,
                        selected_api,
                        model_name,
                        fallback,
                        tool_assembly,
                        prefer_non_stream,
                        on_delta,
                        max_tool_iterations,
                        app_state,
                        auto_compaction_context,
                        round_send_target,
                        chat_session_key,
                        usage_conversation_id,
                        request_max_attempts,
                        round,
                    )
                    .await
                }
                Err(err) => Err(err),
            }
        }
    } else {
        Err(format!(
            "Request format '{}' is not implemented in chat router yet.",
            selected_api.request_format
        ))
    }
    }.await;
    // 与入口那一处配对：成功一次、失败按类别记一次。统计是旁路，任何一步失败都不许影响返回值。
    match &result {
        Ok(_) => model_health_record_success(&health_provider_key, model_name),
        Err(err) => model_health_record_failure(&health_provider_key, model_name, err),
    }
    if let Some(app_state) = app_state {
        model_health_maybe_schedule_flush(app_state);
    }
    let elapsed_ms = started_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let round_timeline = Some(vec![LlmRoundLogStage {
        stage: "model_round_total".to_string(),
        elapsed_ms,
        since_prev_ms: elapsed_ms,
        detail: None,
    }]);
    let log_parts = match &result {
        Ok(reply) => ModelCallLogParts {
            scene: "chat",
            request_format: selected_api.request_format,
            provider_name: selected_api.name.clone(),
            model_name: model_name.to_string(),
            base_url: api_config.base_url.clone(),
            headers,
            tools: tool_manifest_for_log.clone(),
            response: Some(model_reply_to_log_value(reply)),
            error: None,
            elapsed_ms,
            timeline: round_timeline.clone(),
        },
        Err(err) => ModelCallLogParts {
            scene: "chat",
            request_format: selected_api.request_format,
            provider_name: selected_api.name.clone(),
            model_name: model_name.to_string(),
            base_url: api_config.base_url.clone(),
            headers,
            tools: tool_manifest_for_log,
            response: None,
            error: Some(err.clone()),
            elapsed_ms,
            timeline: round_timeline,
        },
    };
    ModelCallExecutionResult {
        result,
        log_parts,
        compaction_preserved_messages: auto_compaction_context
            .and_then(|context| context.compaction_preserved_messages.lock().ok())
            .and_then(|mut guard| guard.take()),
    }
}
