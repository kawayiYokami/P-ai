fn ide_chat_load_config_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(load_config_inner(state)?)
}

fn ide_chat_load_app_bootstrap_snapshot_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(read_app_bootstrap_snapshot(state)?)
}

fn ide_chat_get_app_runtime_info_for_web_settings(state: &AppState) -> Result<Value, String> {
    let data_path = state.data_path.clone();
    let config_path = state.config_path.clone();
    let app_root = app_root_from_data_path(&data_path);
    let is_portable = detect_portable_runtime_root().is_some();
    ide_chat_serialize(AppRuntimeInfo {
        app_root: app_root.to_string_lossy().to_string(),
        data_path: data_path.to_string_lossy().to_string(),
        config_path: config_path.to_string_lossy().to_string(),
        is_portable,
    })
}

fn ide_chat_save_config_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    ide_context_runtime: &IdeContextRuntime,
    params: Value,
) -> Result<Value, String> {
    let config = ide_chat_parse_param_field::<AppConfig>(params, "config")?;
    ide_chat_serialize(save_config_inner(config, app, state, ide_context_runtime)?)
}

fn ide_chat_load_agents_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(load_agents_inner(state)?)
}

async fn ide_chat_stt_transcribe_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_params::<SttTranscribeInput>(params)?;
    ide_chat_serialize(stt_transcribe_inner(input, state).await?)
}

async fn ide_chat_list_unarchived_conversations_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    let app_state = state.clone();
    let summaries = tokio::task::spawn_blocking(move || list_unarchived_conversations_blocking(&app_state))
        .await
        .map_err(|err| format!("读取未归档会话列表任务异常：{err}"))??;
    ide_chat_serialize(summaries)
}

fn ide_chat_remote_im_list_contact_conversations_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(conversation_service_v2().list_remote_im_contact_conversations(state)?)
}

fn ide_chat_list_delegate_conversations_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(list_delegate_conversations_inner(state)?)
}

async fn ide_chat_get_prompt_preview_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SessionSelector>(params.clone(), "input")?;
    let preview_mode = ide_chat_parse_optional_param_field::<String>(params, "previewMode")?;
    ide_chat_serialize(get_prompt_preview_inner(input, preview_mode, state).await?)
}

async fn ide_chat_get_system_prompt_preview_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SessionSelector>(params, "input")?;
    ide_chat_serialize(get_prompt_preview_inner(input, None, state).await.map(|preview| {
        SystemPromptPreview {
            system_prompt: preview.preamble,
        }
    })?)
}

fn ide_chat_save_agents_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SaveAgentsInput>(params, "input")?;
    ide_chat_serialize(save_agents_inner(input, state)?)
}

/// 外部智能体的启停：Web 端与桌面端同一条实现。
///
/// JSON-RPC 传输层的错误统一是 `String`，结构化错误在这里落成 Display 文案；
/// 桌面端走 Tauri 命令，那边拿到的仍是带字段的结构化错误。
fn ide_chat_set_external_agent_enabled_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SetExternalAgentEnabledInput>(params, "input")?;
    let outcome = set_external_agent_enabled_inner(
        state,
        &input.backend,
        &input.program,
        &input.display_name,
        input.model.as_deref(),
        input.thinking_level.as_deref(),
        input.enabled,
    )
    .map_err(|err| err.to_string())?;
    ide_chat_serialize(outcome)
}

/// 扫描本机已安装的外部智能体：Web 端与桌面端同一条实现。
///
/// 与桌面命令一样要卸载：每个候选都把 PATH 逐目录 read_dir 找可执行文件，
/// 留在 tokio worker 上会堵住同一批调度。
async fn ide_chat_scan_external_agents_for_web_settings(state: &AppState) -> Result<Value, String> {
    let app_state = state.clone();
    let found = offload_blocking("scan_external_agents", move || {
        Ok(scan_external_agents_inner(&app_state))
    })
    .await?;
    ide_chat_serialize(found)
}

/// 模型清单发现：Web 端与桌面端同一条实现。
///
/// 这条命令本身不抛错（拿不到就 `supported=false`），所以这里没有错误映射，
/// 结构化的「不支持」原样透给前端。
async fn ide_chat_list_external_agent_models_for_web_settings(
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ListExternalAgentModelsInput>(params, "input")?;
    ide_chat_serialize(
        list_external_agent_models_inner(
            input.backend,
            input.program,
            &DiscoveryCliExecutor,
            &HttpLatestSource,
        )
        .await,
    )
}

/// 重新发现一次模型并写回配置：Web 端与桌面端同一条实现。
///
/// 外部页的「重新检查」走这条。缺了它，网页与 VS Code 侧边栏会拿到
/// `method not found`，界面上就是「读取模型失败」——模型选择器整条用不了。
async fn ide_chat_refresh_external_agent_models_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ListExternalAgentModelsInput>(params, "input")?;
    let discovery = refresh_external_agent_models_inner(state, &input.backend, &input.program).await;
    ide_chat_serialize(discovery)
}

/// 改某个外部智能体用的模型与思考档位：Web 端与桌面端同一条实现。
fn ide_chat_set_external_agent_model_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SetExternalAgentModelInput>(params, "input")?;
    set_external_agent_model_inner(
        state,
        &input.agent_id,
        input.model.as_deref(),
        input.thinking_level.as_deref(),
    )
    .map_err(|err| err.to_string())?;
    ide_chat_serialize(())
}

/// 改某条会话用的模型与思考档位：Web 端与桌面端同一条实现。
///
/// 外部智能体的模型属于会话，这条命令只动这一条会话的记录；智能体上那份是默认值。
async fn ide_chat_set_conversation_external_model_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SetConversationExternalModelInput>(params, "input")?;
    set_conversation_external_model_inner(
        state,
        &input.conversation_id,
        input.model.as_deref(),
        input.thinking_level.as_deref(),
        input.update_thinking_level,
    )
    .await
    .map_err(|err| err.to_string())?;
    ide_chat_serialize(())
}

/// 清空外部会话上下文：Web 端与桌面走同一条业务逻辑（摘续接 id、插空摘要边界、广播用量归零）。
///
/// 错误在 Web 通道上直接取 `Display` 文案、不序列化结构：前端把这段文字原样弹给用户
/// （`use-external-context-clear.ts` 取 `message ?? error`），序列化后用户会看到一段 JSON。
async fn ide_chat_clear_external_agent_context_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let conversation_id = ide_chat_parse_param_field::<String>(params, "conversationId")?;
    // 与桌面端同一条顺序：先清对端会话，再摘本地续接 id。
    delete_bound_external_session(state, &conversation_id).await;
    clear_external_agent_context_inner(state, &conversation_id).map_err(|err| err.to_string())?;
    ide_chat_serialize(())
}

fn ide_chat_load_chat_settings_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(load_chat_settings_inner(state)?)
}

fn ide_chat_save_chat_settings_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ChatSettings>(params, "input")?;
    let patch = ChatSettingsPatch {
        assistant_agent_id: Some(input.assistant_agent_id),
        user_alias: Some(input.user_alias),
        pdf_read_mode: Some(input.pdf_read_mode),
        background_voice_screenshot_keywords: Some(input.background_voice_screenshot_keywords),
        background_voice_screenshot_mode: Some(input.background_voice_screenshot_mode),
    };
    ide_chat_serialize(patch_chat_settings_inner(patch, app, state)?)
}

fn ide_chat_patch_chat_settings_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ChatSettingsPatch>(params, "input")?;
    ide_chat_serialize(patch_chat_settings_inner(input, app, state)?)
}

fn ide_chat_patch_conversation_api_settings_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ConversationApiSettingsPatch>(params, "input")?;
    ide_chat_serialize(patch_conversation_api_settings_inner(input, app, state)?)
}

fn ide_chat_save_conversation_api_settings_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ConversationApiSettings>(params, "input")?;
    let patch = ConversationApiSettingsPatch {
        expert_api_config_id: Some(input.expert_api_config_id),
        vision_api_config_id: Some(input.vision_api_config_id),
        tool_review_api_config_id: Some(input.tool_review_api_config_id),
        stt_api_config_id: Some(input.stt_api_config_id),
        stt_auto_send: Some(input.stt_auto_send),
    };
    ide_chat_serialize(patch_conversation_api_settings_inner(patch, app, state)?)
}

async fn ide_chat_refresh_models_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RefreshModelsInput>(params, "input")?;
    ide_chat_serialize(refresh_models_inner(state, input).await?)
}

async fn ide_chat_quick_genai_chat_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<QuickGenaiChatInput>(params, "input")?;
    ide_chat_serialize(quick_genai_chat_inner(state, input).await?)
}

async fn ide_chat_fetch_model_metadata_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<FetchModelMetadataInput>(params, "input")?;
    ide_chat_serialize(fetch_model_metadata_inner(state, input).await?)
}

async fn ide_chat_test_embedding_connection_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TestEmbeddingConnectionInput>(params, "input")?;
    ide_chat_serialize(test_embedding_connection_inner(input).await?)
}

async fn ide_chat_test_rerank_connection_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TestRerankConnectionInput>(params, "input")?;
    ide_chat_serialize(test_rerank_connection_inner(input).await?)
}

async fn ide_chat_test_voice_connection_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TestVoiceConnectionInput>(params, "input")?;
    ide_chat_serialize(test_voice_connection_inner(input).await?)
}

fn ide_chat_resolve_model_adapter_kind_for_web_settings(params: Value) -> Result<Value, String> {
    let (model_name, base_url, request_format) = match params {
        Value::Object(mut map) => {
            let model_name = map
                .remove("modelName")
                .or_else(|| map.remove("model_name"))
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
                .unwrap_or_default();
            let base_url = map
                .remove("baseUrl")
                .or_else(|| map.remove("base_url"))
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
                .unwrap_or_default();
            let request_format = map
                .remove("requestFormat")
                .or_else(|| map.remove("request_format"))
                .and_then(|value| value.as_str().and_then(RequestFormat::from_str))
                .unwrap_or(RequestFormat::Auto);
            (model_name, base_url, request_format)
        }
        _ => (String::new(), String::new(), RequestFormat::Auto),
    };
    ide_chat_serialize(resolve_model_adapter_kind_label(
        request_format,
        &base_url,
        &model_name,
    ))
}

fn ide_chat_get_image_text_cache_stats_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(get_image_text_cache_stats_inner(state)?)
}

fn ide_chat_clear_image_text_cache_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(clear_image_text_cache_inner(state)?)
}

async fn ide_chat_list_tool_catalog_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(list_tool_catalog_inner(state).await?)
}

async fn ide_chat_list_permission_catalog_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(list_permission_catalog_inner(state).await?)
}

async fn ide_chat_web_access_info_for_web_settings(
    app: &AppHandle,
    state: &AppState,
    ide_context_runtime: &IdeContextRuntime,
) -> Result<Value, String> {
    ide_chat_serialize(get_web_access_info_inner(app, state, ide_context_runtime, false).await?)
}

include!("memory_methods.rs");

fn ide_chat_timer_list_timers_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(timer_list_timers_inner(state, None)?)
}

fn ide_chat_timer_list_active_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(timer_store_list_active_push_entries(&state.data_path)?)
}

fn ide_chat_kanban_get_board_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<kanban::KanbanBoardRequest>(params, "input")?;
    ide_chat_serialize(kanban::kanban_get_board_inner(input, state)?)
}

fn ide_chat_kanban_approve_issue_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<kanban::KanbanApproveIssueRequest>(params, "input")?;
    ide_chat_serialize(kanban::kanban_approve_issue_inner(input, state)?)
}

fn ide_chat_timer_create_timer_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TimerCreateInput>(params, "input")?;
    ide_chat_serialize(timer_create_timer_inner(input, state)?)
}

fn ide_chat_timer_update_timer_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TimerUpdateInput>(params, "input")?;
    ide_chat_serialize(timer_update_timer_inner(input, state)?)
}

fn ide_chat_timer_delete_timer_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<TimerDeleteInput>(params, "input")?;
    ide_chat_serialize(timer_delete_timer_inner(input, state)?)
}

/// 会话问题作答：Web/IDE 与桌面端走同一条命令实现，只按编号删掉已答题，不碰发送与调度。
fn ide_chat_question_answer_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<QuestionAnswerWebParams>(params, "input")?;
    ide_chat_serialize(question_answer_inner(
        state,
        &input.conversation_id,
        input.answers,
    )?)
}

fn ide_chat_question_reject_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<QuestionRejectWebParams>(params, "input")?;
    ide_chat_serialize(question_reject_inner(
        state,
        &input.conversation_id,
        input.number,
    )?)
}

include!("mcp_methods.rs");

include!("catalog_methods.rs");

async fn ide_chat_get_usage_overview_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(start_usage_overview_refresh_if_needed(state.clone(), false).await)
}

async fn ide_chat_refresh_usage_overview_for_web_settings(state: &AppState) -> Result<Value, String> {
    ide_chat_serialize(start_usage_overview_refresh_if_needed(state.clone(), true).await)
}

async fn ide_chat_get_usage_trail_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let (view, year) = match params {
        Value::Object(map) => {
            let view = map
                .get("view")
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
                .unwrap_or_else(|| "today".to_string());
            let year = map
                .get("year")
                .and_then(|value| value.as_str().map(ToOwned::to_owned));
            (view, year)
        }
        _ => ("today".to_string(), None),
    };
    let query = UsageTrailWallQuery { view, year };
    let state = state.clone();
    let result = tauri::async_runtime::spawn_blocking(move || build_usage_trail_wall(&state, &query))
        .await
        .map_err(|err| format!("计算足迹墙失败：{err}"))?
        .map_err(|err| err.to_string())?;
    ide_chat_serialize(result)
}

fn ide_chat_list_recent_llm_round_logs_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(list_recent_llm_round_logs_inner(state)?)
}

fn ide_chat_get_recent_llm_round_log_section_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let (id, section) = match params {
        Value::Object(mut map) => {
            let id = map
                .remove("id")
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
                .unwrap_or_default();
            let section = map
                .remove("section")
                .and_then(|value| value.as_str().map(ToOwned::to_owned))
                .unwrap_or_default();
            (id, section)
        }
        _ => (String::new(), String::new()),
    };
    ide_chat_serialize(get_recent_llm_round_log_section_inner(state, id, section)?)
}

fn ide_chat_clear_recent_llm_round_logs_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(clear_recent_llm_round_logs_inner(state)?)
}

fn ide_chat_set_github_update_method_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let update_method = match params {
        Value::Object(mut map) => map
            .remove("updateMethod")
            .or_else(|| map.remove("update_method"))
            .and_then(|value| value.as_str().map(ToOwned::to_owned))
            .unwrap_or_default(),
        _ => String::new(),
    };
    ide_chat_serialize(set_github_update_method_inner(update_method, app, state)?)
}

fn ide_chat_set_skipped_github_update_version_for_web_settings(
    state: &AppState,
    app: &AppHandle,
    params: Value,
) -> Result<Value, String> {
    let version = match params {
        Value::Object(mut map) => map
            .remove("version")
            .and_then(|value| value.as_str().map(ToOwned::to_owned))
            .unwrap_or_default(),
        _ => String::new(),
    };
    ide_chat_serialize(set_skipped_github_update_version_inner(version, app, state)?)
}

fn ide_chat_set_agent_private_memory_enabled_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SetAgentPrivateMemoryEnabledInput>(params, "input")?;
    ide_chat_serialize(set_agent_private_memory_enabled_inner(input, state)?)
}

fn ide_chat_save_agent_avatar_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<SaveAgentAvatarInput>(params, "input")?;
    ide_chat_serialize(save_agent_avatar_inner(input, state)?)
}

fn ide_chat_clear_agent_avatar_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<ClearAgentAvatarInput>(params, "input")?;
    clear_agent_avatar_inner(input, state)?;
    Ok(Value::Null)
}

fn ide_chat_list_agent_memes_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<AgentMemeListInput>(params, "input")?;
    ide_chat_serialize(list_agent_memes_inner(input, state)?)
}

fn ide_chat_add_agent_meme_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<AgentMemeAddInput>(params, "input")?;
    ide_chat_serialize(add_agent_meme_inner(input, state)?)
}

fn ide_chat_delete_agent_meme_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<AgentMemeDeleteInput>(params, "input")?;
    delete_agent_meme_inner(input, state)?;
    Ok(Value::Null)
}

fn ide_chat_rename_agent_meme_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<AgentMemeRenameInput>(params, "input")?;
    rename_agent_meme_inner(input, state)?;
    Ok(Value::Null)
}

fn ide_chat_check_tools_status_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CheckToolsStatusInput>(params, "input")?;
    ide_chat_serialize(check_tools_status_inner(input, state)?)
}

fn ide_chat_list_terminal_shell_candidates_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    let (preferred_kind, current, options) = terminal_shell_candidates_for_ui(state);
    Ok(serde_json::json!({
        "preferredKind": preferred_kind,
        "currentKind": current.kind,
        "currentPath": current.path,
        "options": options,
    }))
}

async fn ide_chat_generate_image_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let request = ide_chat_parse_param_field::<ImageGenerationRequest>(params, "request")?;
    ide_chat_serialize(generate_images(state, request).await?)
}

async fn ide_chat_test_image_to_video_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let request = ide_chat_parse_param_field::<ImageToVideoTestRequest>(params, "request")?;
    ide_chat_serialize(test_image_to_video_inner(state, request).await?)
    // 返回体带 path 与 absolutePath，Web 端用后者读取字节做播放器地址。
}

async fn ide_chat_get_storage_usage_overview_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(start_storage_overview_refresh_if_needed(state.clone(), false).await)
}

async fn ide_chat_refresh_storage_usage_overview_for_web_settings(
    state: &AppState,
) -> Result<Value, String> {
    ide_chat_serialize(start_storage_overview_refresh_if_needed(state.clone(), true).await)
}

fn ide_chat_cleanup_storage_legacy_items_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CleanupStorageLegacyItemsInput>(params, "input")?;
    ide_chat_serialize(cleanup_storage_legacy_items_inner(state, input)?)
}

async fn ide_chat_codex_get_auth_status_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexAuthStatusInput>(params, "input")?;
    ide_chat_serialize(codex_get_auth_status(input).await?)
}

async fn ide_chat_codex_start_oauth_login_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexStartOAuthLoginInput>(params, "input")?;
    ide_chat_serialize(codex_start_oauth_login(input).await?)
}

async fn ide_chat_codex_get_rate_limits_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexGetRateLimitsInput>(params, "input")?;
    ide_chat_serialize(codex_get_rate_limits(input).await?)
}

async fn ide_chat_codex_consume_rate_limit_reset_credit_for_web_settings(
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexGetRateLimitsInput>(params, "input")?;
    ide_chat_serialize(codex_consume_rate_limit_reset_credit(input).await?)
}

async fn ide_chat_codex_logout_for_web_settings(params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexLogoutInput>(params, "input")?;
    // 与桌面命令同一条实现，命令内部已经卸载到 blocking 线程，这里只驱动它。
    let logged_out = codex_logout(input).await?;
    ide_chat_serialize(logged_out)
}

async fn ide_chat_codex_get_builtin_models_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<CodexBuiltinModelsInput>(params, "input")?;
    ide_chat_serialize(codex_get_builtin_models_inner(state, input).await?)
}

fn ide_chat_grok_auth_status_for_web_settings(app: &AppHandle, params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<GrokProviderInput>(params, "input")?;
    ide_chat_serialize(grok_auth_status(app.clone(), input)?)
}

async fn ide_chat_grok_auth_login_for_web_settings(app: &AppHandle, params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<GrokProviderInput>(params, "input")?;
    ide_chat_serialize(grok_auth_login(app.clone(), input).await?)
}

async fn ide_chat_grok_auth_refresh_for_web_settings(app: &AppHandle, params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<GrokProviderInput>(params, "input")?;
    ide_chat_serialize(grok_auth_refresh(app.clone(), input).await?)
}

fn ide_chat_grok_auth_logout_for_web_settings(app: &AppHandle, params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<GrokProviderInput>(params, "input")?;
    ide_chat_serialize(grok_auth_logout(app.clone(), input)?)
}

fn ide_chat_grok_auth_import_for_web_settings(app: &AppHandle, params: Value) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<GrokImportInput>(params, "input")?;
    ide_chat_serialize(grok_auth_import(app.clone(), input)?)
}

fn ide_chat_remote_im_default_group_response_guidance_for_web_settings() -> Result<Value, String> {
    ide_chat_serialize(default_remote_im_contact_response_guidance())
}

fn ide_chat_remote_im_patch_contact_settings_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImContactSettingsPatchInput>(params, "input")?;
    ide_chat_serialize(remote_im_patch_contact_settings_inner(state, input)?)
}

fn ide_chat_remote_im_reconfigure_channel_behavior_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let channel_id = params
        .get("channelId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    ide_chat_serialize(remote_im_reconfigure_channel_behavior_inner(state, channel_id))
}

fn ide_chat_remote_im_list_contact_groups_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let channel_id = params
        .get("channelId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    ide_chat_serialize(remote_im_list_contact_groups_inner(state, channel_id)?)
}

fn ide_chat_remote_im_create_contact_group_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImContactGroupCreateInput>(params, "input")?;
    ide_chat_serialize(remote_im_create_contact_group_inner(state, input)?)
}

fn ide_chat_remote_im_rename_contact_group_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImContactGroupRenameInput>(params, "input")?;
    ide_chat_serialize(remote_im_rename_contact_group_inner(state, input)?)
}

fn ide_chat_remote_im_delete_contact_group_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImContactGroupDeleteInput>(params, "input")?;
    ide_chat_serialize(remote_im_delete_contact_group_inner(state, input)?)
}

fn ide_chat_remote_im_set_contact_group_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImSetContactGroupInput>(params, "input")?;
    ide_chat_serialize(remote_im_set_contact_group_inner(state, input)?)
}

fn ide_chat_remote_im_batch_patch_contact_settings_for_web_settings(
    state: &AppState,
    params: Value,
) -> Result<Value, String> {
    let input = ide_chat_parse_param_field::<RemoteImBatchContactSettingsInput>(params, "input")?;
    ide_chat_serialize(remote_im_batch_patch_contact_settings_inner(state, input)?)
}

include!("remote_im_methods.rs");
