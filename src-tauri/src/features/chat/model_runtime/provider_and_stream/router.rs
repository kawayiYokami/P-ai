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

// ==================== 工具循环适配器解析 ====================

/// 判定 DeepSeek / Moonshot 族适配器：base_url 或模型名命中就走 DeepSeek 族。
///
/// 原先只服务 provider 薄壳，薄壳删除后由 `resolve_round_adapter_kind` 唯一使用。
fn openai_style_adapter_kind_for_deepseek_kimi(
    api_config: &ResolvedApiConfig,
    model_name: &str,
) -> genai::adapter::AdapterKind {
    let base_url = api_config.base_url.to_ascii_lowercase();
    let model_name = model_name.to_ascii_lowercase();
    if base_url.contains("deepseek")
        || base_url.contains("moonshot")
        || model_name.contains("deepseek")
        || model_name.contains("kimi")
    {
        genai::adapter::AdapterKind::DeepSeek
    } else {
        genai::adapter::AdapterKind::OpenAI
    }
}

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
