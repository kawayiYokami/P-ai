    #[test]
    fn image_text_cache_upsert_and_find_should_work() {
        let state = storage_and_stt_test_state();
        state_service_upsert_image_text_cache(&state, "h1", "vision-a", "image", "", "text-a")
            .expect("upsert cache");
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-a", "image", "")
                .expect("find cache"),
            Some("text-a".to_string())
        );

        state_service_upsert_image_text_cache(&state, "h1", "vision-a", "image", "", "text-b")
            .expect("upsert cache");
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-a", "image", "")
                .expect("find cache"),
            Some("text-b".to_string())
        );
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-b", "image", "")
                .expect("find cache"),
            None
        );
    }

    #[test]
    fn image_text_cache_should_isolate_entries_by_image_type() {
        let state = storage_and_stt_test_state();
        state_service_upsert_image_text_cache(&state, "h1", "vision-a", "image", "", "text-image")
            .expect("upsert image type cache");
        state_service_upsert_image_text_cache(&state, "h1", "vision-a", "chart", "", "text-chart")
            .expect("upsert chart type cache");
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-a", "image", "")
                .expect("find image type cache"),
            Some("text-image".to_string())
        );
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-a", "chart", "")
                .expect("find chart type cache"),
            Some("text-chart".to_string())
        );
        assert_eq!(
            state_service_find_image_text_cache(&state, "h1", "vision-a", "screenshot", "")
                .expect("find other type cache"),
            None
        );
    }

    #[test]
    fn compute_image_hash_hex_should_be_stable() {
        let png_1x1_red = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO9WfXkAAAAASUVORK5CYII=";
        let part = BinaryPart {
            mime: "image/png".to_string(),
            bytes_base64: png_1x1_red.to_string(),
            saved_path: None,
        };
        let h1 = compute_image_hash_hex(&part).expect("hash1");
        let h2 = compute_image_hash_hex(&part).expect("hash2");
        assert_eq!(h1, h2);
        assert!(!h1.is_empty());
    }

    #[test]
    fn startup_window_label_should_open_main_without_usable_text_llm() {
        let mut cfg = AppConfig::default();
        normalize_app_config(&mut cfg);
        assert_eq!(startup_window_label_for_config(&cfg), "main");

        let api_id = cfg.expert_api_config_id.clone();
        let api = cfg
            .api_configs
            .iter_mut()
            .find(|item| item.id == api_id)
            .expect("default chat api exists");
        api.base_url = "https://api.deepseek.com/v1".to_string();
        api.model = "deepseek-chat".to_string();
        api.api_key = "sk-test".to_string();
        assert_eq!(startup_window_label_for_config(&cfg), "chat");
    }

    #[test]
    fn normalize_app_config_should_not_promote_legacy_video_capability_to_audio() {
        let mut cfg = AppConfig::default();
        let provider = cfg
            .api_providers
            .first_mut()
            .expect("default provider exists");
        provider.enable_audio = true;
        let model = provider.models.first_mut().expect("default model exists");
        model.enable_audio = false;
        model.enable_video = true;

        normalize_app_config(&mut cfg);

        let provider = cfg
            .api_providers
            .first()
            .expect("default provider exists after normalization");
        assert!(!provider.models[0].enable_audio);
        assert!(!provider.enable_audio);
        assert!(provider.models[0].enable_video);
    }

    #[test]
    fn legacy_api_config_video_capability_should_not_migrate_to_audio() {
        let mut cfg = AppConfig::default();
        cfg.api_providers.clear();
        let api = cfg.api_configs.first_mut().expect("default API config exists");
        api.enable_audio = true;
        api.enable_video = true;

        normalize_app_config(&mut cfg);

        let provider = cfg
            .api_providers
            .first()
            .expect("legacy API config should migrate to provider");
        assert!(!provider.models[0].enable_audio);
        assert!(provider.models[0].enable_video);
    }

    /// 视觉槽只认「能看图」的模型：判据是 `enable_image`。
    ///
    /// 收窄前 `enable_audio || enable_video` 也算有效，于是「视觉槽指向纯音频模型」在后端
    /// 被认为有效、在前端 `capability="image"` 的选择器里却根本不存在——同一个配置两套口径。
    #[test]
    fn normalize_should_keep_vision_slot_only_for_image_models() {
        let mut cfg = AppConfig::default();
        let provider = cfg
            .api_providers
            .first_mut()
            .expect("default provider exists");
        let provider_id = provider.id.clone();
        // 两个模型：一个只有音频能力，一个能看图。
        let mut audio_only = provider
            .models
            .first()
            .expect("default model exists")
            .clone();
        audio_only.model = "vision-slot-audio".to_string();
        audio_only.enable_image = false;
        audio_only.enable_audio = true;
        audio_only.enable_video = false;
        let mut image_model = audio_only.clone();
        image_model.model = "vision-slot-image".to_string();
        image_model.enable_image = true;
        image_model.enable_audio = false;
        provider.models = vec![audio_only, image_model];

        cfg.vision_api_config_id = Some(api_endpoint_id(&provider_id, "vision-slot-audio", &default_reasoning_effort()));
        normalize_app_config(&mut cfg);
        assert!(
            cfg.vision_api_config_id.is_none(),
            "视觉槽指向只有音频能力的模型时必须被清空，实际={:?}",
            cfg.vision_api_config_id
        );

        cfg.vision_api_config_id = Some(api_endpoint_id(&provider_id, "vision-slot-image", &default_reasoning_effort()));
        normalize_app_config(&mut cfg);
        assert_eq!(
            cfg.vision_api_config_id.as_deref(),
            Some(api_endpoint_id(&provider_id, "vision-slot-image", &default_reasoning_effort()).as_str()),
            "指向能看图的模型时视觉槽必须保留"
        );
    }

    #[test]
    fn startup_window_label_should_allow_codex_local_auth_without_api_key() {
        let mut cfg = AppConfig::default();
        let api_id = cfg.expert_api_config_id.clone();
        let api = cfg
            .api_configs
            .iter_mut()
            .find(|item| item.id == api_id)
            .expect("default chat api exists");
        api.request_format = RequestFormat::Codex;
        api.base_url = DEFAULT_CODEX_BASE_URL.to_string();
        api.model = "gpt-5.4".to_string();
        api.api_key.clear();
        api.codex_auth_mode = CODEX_AUTH_MODE_READ_LOCAL.to_string();
        normalize_app_config(&mut cfg);
        assert_eq!(startup_window_label_for_config(&cfg), "chat");
    }

    #[test]
    fn startup_window_label_should_not_require_expert_model_binding() {
        // 专家模型已改为被动跟随的隐形兜底，为空不代表用户没配模型。
        // 拿它做启动判据会在「专家模型尚未确立」时把人踢回设置页。
        let mut cfg = AppConfig::default();
        let api_id = cfg.expert_api_config_id.clone();
        let api = cfg
            .api_configs
            .iter_mut()
            .find(|item| item.id == api_id)
            .expect("default chat api exists");
        api.api_key = "sk-test".to_string();
        cfg.expert_api_config_id.clear();
        assert_eq!(startup_window_label_for_config(&cfg), "chat");
    }

    #[test]
    fn startup_window_label_should_fall_back_when_no_text_model_is_usable() {
        let mut cfg = AppConfig::default();
        for api in cfg.api_configs.iter_mut() {
            api.api_key.clear();
        }
        cfg.expert_api_config_id.clear();
        assert_eq!(startup_window_label_for_config(&cfg), "main");
    }

    #[test]
    fn normalize_app_config_should_fix_invalid_record_and_stt_fields() {
        let mut cfg = AppConfig {
            hotkey: "Alt+·".to_string(),
            ui_language: default_ui_language(),
            ui_font: default_ui_font(),
            code_font: default_code_font(),
            ui_size_scale: default_ui_size_scale(),
            web_access_port: default_web_access_port(),
            web_access_enabled: default_web_access_enabled(),
            web_access_password: default_web_access_password(),
            github_update_method: default_github_update_method(),
            skipped_github_update_version: String::new(),
            record_hotkey: "".to_string(),
            record_background_wake_enabled: false,
            min_record_seconds: 0,
            max_record_seconds: 0,
            tool_max_iterations: 0,
            llm_round_log_capacity: 9,
            message_notification_enabled: default_message_notification_enabled(),
            message_notification_sound_enabled: default_message_notification_sound_enabled(),
            desktop_operation_notice_enabled: default_desktop_operation_notice_enabled(),
            desktop_operate_enabled: default_desktop_operate_enabled(),
            expert_api_config_id: "a1".to_string(),
            simple_setup_mode: false,
            vision_api_config_id: None,
            image_generation_model_id: None,
            image_to_video_model_id: None,
            image_providers: Vec::new(),
            stt_api_config_id: None,
            stt_auto_send: false,
            provider_non_stream_base_urls: Vec::new(),
            terminal_shell_kind: default_terminal_shell_kind(),
            shell_workspaces: Vec::new(),
            mcp_servers: Vec::new(),
            remote_im_channels: Vec::new(),
            search_engines: default_search_engines(),
            search_mode: default_search_mode(),
            api_configs: vec![
                ApiConfig {
                    short_id: None,
                    id: "a1".to_string(),
                    name: "chat".to_string(),
                    request_format: RequestFormat::OpenAI,
                    allow_concurrent_requests: false,
                    max_concurrent_requests: None,
                    enable_text: true,
                    enable_image: true,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: false,
                    base_url: "https://api.openai.com/v1".to_string(),
                    api_key: "k".to_string(),
                    codex_auth_mode: default_codex_auth_mode(),
                    codex_local_auth_path: default_codex_local_auth_path(),
                    codex_custom_url: None,
                    codex_custom_api_key: None,
                    codex_originator: default_codex_originator(),
                    codex_residency_requirement: None,
                    model: "m".to_string(),
                    reasoning_effort: default_reasoning_effort(),
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                    failure_retry_count: 999,
                },
                ApiConfig {
                    short_id: None,
                    id: "a2".to_string(),
                    name: "bad-stt".to_string(),
                    request_format: RequestFormat::OpenAI,
                    allow_concurrent_requests: false,
                    max_concurrent_requests: None,
                    enable_text: true,
                    enable_image: false,
                    enable_audio: true,
                    enable_video: false,
                    enable_tools: false,
                    base_url: "https://api.openai.com/v1".to_string(),
                    api_key: "k".to_string(),
                    codex_auth_mode: default_codex_auth_mode(),
                    codex_local_auth_path: default_codex_local_auth_path(),
                    codex_custom_url: None,
                    codex_custom_api_key: None,
                    codex_originator: default_codex_originator(),
                    codex_residency_requirement: None,
                    model: "m".to_string(),
                    reasoning_effort: default_reasoning_effort(),
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                    failure_retry_count: 0,
                },
            ],
            api_providers: Vec::new(),
            tool_review_api_config_id: None,
        };
        normalize_app_config(&mut cfg);
        assert_eq!(cfg.record_hotkey, "");
        assert_eq!(cfg.min_record_seconds, 1);
        assert!(cfg.max_record_seconds >= cfg.min_record_seconds);
        assert_eq!(cfg.tool_max_iterations, 1);
        assert_eq!(cfg.llm_round_log_capacity, 3);
        assert_eq!(cfg.api_configs[0].failure_retry_count, 20);
        assert!(!cfg.stt_auto_send);
    }

    #[test]
    fn normalize_app_config_should_not_bind_chat_api_to_selected_api() {
        let mut cfg = AppConfig {
            hotkey: "Alt+·".to_string(),
            ui_language: default_ui_language(),
            ui_font: default_ui_font(),
            code_font: default_code_font(),
            ui_size_scale: default_ui_size_scale(),
            web_access_port: default_web_access_port(),
            web_access_enabled: default_web_access_enabled(),
            web_access_password: default_web_access_password(),
            github_update_method: default_github_update_method(),
            skipped_github_update_version: String::new(),
            record_hotkey: "Alt".to_string(),
            record_background_wake_enabled: false,
            min_record_seconds: 1,
            max_record_seconds: 60,
            tool_max_iterations: 10,
            llm_round_log_capacity: default_llm_round_log_capacity(),
            message_notification_enabled: default_message_notification_enabled(),
            message_notification_sound_enabled: default_message_notification_sound_enabled(),
            desktop_operation_notice_enabled: default_desktop_operation_notice_enabled(),
            desktop_operate_enabled: default_desktop_operate_enabled(),
            expert_api_config_id: "chat-a".to_string(),
            vision_api_config_id: None,
            image_generation_model_id: None,
            image_to_video_model_id: None,
            image_providers: Vec::new(),
            stt_api_config_id: None,
            simple_setup_mode: false,
            stt_auto_send: false,
            provider_non_stream_base_urls: Vec::new(),
            terminal_shell_kind: default_terminal_shell_kind(),
            shell_workspaces: Vec::new(),
            mcp_servers: Vec::new(),
            remote_im_channels: Vec::new(),
            search_engines: default_search_engines(),
            search_mode: default_search_mode(),
            api_configs: vec![
                ApiConfig {
                    short_id: None,
                    id: "chat-a".to_string(),
                    name: "chat-a".to_string(),
                    request_format: RequestFormat::OpenAI,
                    allow_concurrent_requests: false,
                    max_concurrent_requests: None,
                    enable_text: true,
                    enable_image: true,
                    enable_audio: true,
                    enable_video: false,
                    enable_tools: false,
                    base_url: "https://api.openai.com/v1".to_string(),
                    api_key: "k".to_string(),
                    codex_auth_mode: default_codex_auth_mode(),
                    codex_local_auth_path: default_codex_local_auth_path(),
                    codex_custom_url: None,
                    codex_custom_api_key: None,
                    codex_originator: default_codex_originator(),
                    codex_residency_requirement: None,
                    model: "m".to_string(),
                    reasoning_effort: default_reasoning_effort(),
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                    failure_retry_count: 0,
                },
                ApiConfig {
                    short_id: None,
                    id: "edit-b".to_string(),
                    name: "edit-b".to_string(),
                    request_format: RequestFormat::OpenAI,
                    allow_concurrent_requests: false,
                    max_concurrent_requests: None,
                    enable_text: true,
                    enable_image: false,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: false,
                    base_url: "https://api.openai.com/v1".to_string(),
                    api_key: "k".to_string(),
                    codex_auth_mode: default_codex_auth_mode(),
                    codex_local_auth_path: default_codex_local_auth_path(),
                    codex_custom_url: None,
                    codex_custom_api_key: None,
                    codex_originator: default_codex_originator(),
                    codex_residency_requirement: None,
                    model: "m".to_string(),
                    reasoning_effort: default_reasoning_effort(),
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                    failure_retry_count: 0,
                },
            ],
            api_providers: Vec::new(),
            tool_review_api_config_id: None,
        };
        normalize_app_config(&mut cfg);
        assert_eq!(
            cfg.expert_api_config_id,
            "chat-a::m::medium".to_string(),
            "端点 id 是 `供应商::模型名::思考等级` 三段"
        );
    }

    #[test]
    fn normalize_app_config_should_keep_provider_without_models() {
        let provider_id = "provider-without-models".to_string();
        let mut cfg = AppConfig {
            expert_api_config_id: String::new(),
            api_providers: vec![ApiProviderConfig {
                id: provider_id.clone(),
                short_id: None,
                name: "No Models".to_string(),
                deprecated: false,
                request_format: RequestFormat::OpenAI,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://api.openai.com/v1".to_string(),
                login_provider: String::new(),
                codex_auth_mode: default_codex_auth_mode(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: None,
                codex_custom_api_key: None,
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                api_keys: vec!["key-1".to_string()],
                key_cursor: 0,
                cached_model_options: Vec::new(),
                // 供应商可以没有模型
                models: Vec::new(),
                failure_retry_count: 0,
                client_user_agent: None,
            }],
            api_configs: Vec::new(),
            ..AppConfig::default()
        };

        normalize_app_config(&mut cfg);

        // 已有供应商（即使没有模型）必须原样保留，不得被默认供应商覆盖。
        assert_eq!(cfg.api_providers.len(), 1);
        assert_eq!(cfg.api_providers[0].id, provider_id);
    }

    #[test]
    fn app_data_default_should_include_deputy_agent() {
        let data = AppData::default();
        assert!(data.agents.iter().any(|agent| agent.id == DEPUTY_AGENT_ID));
    }

    #[test]
    fn resolve_api_config_should_preserve_openai_reasoning_none_for_runtime() {
        let mut cfg = AppConfig::default();
        let mut provider = test_provider_with_models("p1", &["deepseek-v4-pro"]);
        provider.api_keys = vec!["sk-test".to_string()];
        provider.base_url = "https://api.deepseek.com/v1".to_string();
        cfg.api_providers = vec![provider];
        cfg.expert_api_config_id = api_endpoint_id("p1", "deepseek-v4-pro", "none");

        normalize_app_config(&mut cfg);

        let resolved = resolve_api_config(&cfg, Some(&cfg.expert_api_config_id))
            .expect("resolved api config");

        assert_eq!(resolved.reasoning_effort, Some("none".to_string()));
    }

    #[test]
    fn normalize_terminal_path_input_should_strip_wrapping_quotes() {
        let out = normalize_terminal_path_input_for_current_platform(r#""./repo""#);
        assert_eq!(out, "./repo".to_string());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_terminal_path_input_should_convert_git_bash_style_on_windows() {
        let out = normalize_terminal_path_input_for_current_platform("/e/work/repo");
        assert_eq!(out, r"E:\work\repo".to_string());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_shell_workspaces_should_convert_and_dedup_windows_paths() {
        let mut cfg = AppConfig::default();
        cfg.shell_workspaces = vec![
            ShellWorkspaceConfig {
                name: "A".to_string(),
                path: "/e/__easy_call_ai_path_norm_test__/repo".to_string(),
                built_in: false,
                ..Default::default()
            },
            ShellWorkspaceConfig {
                name: "a".to_string(),
                path: "E:/__easy_call_ai_path_norm_test__/repo".to_string(),
                built_in: false,
                ..Default::default()
            },
            ShellWorkspaceConfig {
                name: "B".to_string(),
                path: r#""E:\__easy_call_ai_path_norm_test__\repo""#.to_string(),
                built_in: false,
                ..Default::default()
            },
        ];
        normalize_shell_workspaces(&mut cfg);
        assert_eq!(cfg.shell_workspaces.len(), 1);
        assert_eq!(
            cfg.shell_workspaces[0].path,
            r"E:\__easy_call_ai_path_norm_test__\repo".to_string()
        );
    }

    #[test]
    fn normalize_app_config_should_migrate_legacy_api_configs_into_providers() {
        let mut cfg = AppConfig {
            expert_api_config_id: "legacy-openai".to_string(),
            api_providers: Vec::new(),
            tool_review_api_config_id: None,
            api_configs: vec![ApiConfig {
                short_id: None,
                id: "legacy-openai".to_string(),
                name: "Legacy OpenAI".to_string(),
                request_format: RequestFormat::OpenAI,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://api.openai.com/v1".to_string(),
                api_key: "legacy-key".to_string(),
                codex_auth_mode: default_codex_auth_mode(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: None,
                codex_custom_api_key: None,
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                model: "gpt-4.1".to_string(),
                reasoning_effort: default_reasoning_effort(),
                temperature: 0.7,
                custom_temperature_enabled: true,
                context_window_tokens: 256_000,
                max_output_tokens: 8_192,
                custom_max_output_tokens_enabled: true,
                failure_retry_count: 2,
            }],
            ..AppConfig::default()
        };

        normalize_app_config(&mut cfg);

        assert_eq!(cfg.api_providers.len(), 1);
        assert_eq!(cfg.api_providers[0].api_keys, vec!["legacy-key".to_string()]);
        assert_eq!(cfg.api_providers[0].models.len(), 1);
        assert_eq!(cfg.api_providers[0].models[0].model, "gpt-4.1".to_string());
        assert_eq!(cfg.api_configs.len(), 6, "一个模型按协议派生六档端点");
        assert_eq!(cfg.api_configs[0].id, "legacy-openai::gpt-4.1::none");
        assert_eq!(cfg.expert_api_config_id, "legacy-openai::gpt-4.1::medium");
    }

    #[test]
    fn normalize_app_config_should_migrate_legacy_api_configs_when_serde_injected_default_provider() {
        let mut cfg: AppConfig = toml::from_str(
            r#"
hotkey = "Alt+·"
assistantDepartmentApiConfigId = "legacy-openai"

[[apiConfigs]]
id = "legacy-openai"
name = "Legacy OpenAI"
requestFormat = "openai"
enableText = true
enableImage = false
enableAudio = false
enableTools = true
baseUrl = "https://api.openai.com/v1"
apiKey = "legacy-key"
model = "gpt-4.1"
temperature = 0.7
contextWindowTokens = 256000
maxOutputTokens = 8192
"#,
        )
        .expect("legacy toml should deserialize");

        normalize_app_config(&mut cfg);

        assert_eq!(cfg.api_providers.len(), 1);
        assert_eq!(cfg.api_providers[0].id, "legacy-openai".to_string());
        assert_eq!(cfg.api_providers[0].api_keys, vec!["legacy-key".to_string()]);
        assert_eq!(cfg.api_providers[0].models.len(), 1);
        assert_eq!(cfg.api_providers[0].models[0].model, "gpt-4.1".to_string());
    }

    #[test]
    fn provider_without_concurrency_fields_defaults_to_unlimited() {
        let provider: ApiProviderConfig = serde_json::from_value(serde_json::json!({
            "id": "p",
            "name": "P",
            "baseUrl": "https://example.invalid/v1",
        }))
        .expect("provider json");
        assert!(provider.allow_concurrent_requests);
        assert_eq!(provider.max_concurrent_requests, None);
    }

    #[test]
    fn normalize_app_config_upgrades_legacy_serial_default_to_unlimited() {
        let mut provider = ApiProviderConfig::default();
        provider.id = "user-provider".to_string();
        provider.name = "User".to_string();
        provider.allow_concurrent_requests = false;
        provider.max_concurrent_requests = None;
        let mut cfg = AppConfig {
            api_providers: vec![provider],
            api_configs: Vec::new(),
            ..AppConfig::default()
        };

        normalize_app_config(&mut cfg);

        assert!(cfg.api_providers[0].allow_concurrent_requests);
        assert_eq!(cfg.api_providers[0].max_concurrent_requests, None);
        assert!(cfg.api_configs.iter().all(|api| api.allow_concurrent_requests && api.max_concurrent_requests.is_none()));
    }

    #[test]
    fn normalize_app_config_keeps_explicit_serial_limit() {
        let mut provider = ApiProviderConfig::default();
        provider.id = "user-provider".to_string();
        provider.name = "User".to_string();
        provider.allow_concurrent_requests = true;
        provider.max_concurrent_requests = Some(1);
        let mut cfg = AppConfig {
            api_providers: vec![provider],
            api_configs: Vec::new(),
            ..AppConfig::default()
        };

        normalize_app_config(&mut cfg);

        assert_eq!(cfg.api_providers[0].max_concurrent_requests, Some(1));
        assert_eq!(cfg.api_configs[0].max_concurrent_requests, Some(1));
    }

    #[test]
    fn app_config_should_ignore_legacy_selected_api_config_id_in_save_payload() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{"hotkey":"Alt+·","selectedApiConfigId":"legacy-openai"}"#,
        )
        .expect("旧字段 selectedApiConfigId 应被忽略");
        assert_eq!(cfg.expert_api_config_id, "");
    }

    /// 缺 `enableAudio` 的老配置不再触发回写：这条历史迁移信号已随 V11 换成版本号推进。
    #[test]
    fn read_config_should_not_rewrite_missing_model_enable_audio() {
        let root = std::env::temp_dir().join(format!("eca-config-enable-audio-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp config dir");
        let config_path = root.join("app_config.json");
        let provider_path = root.join("providers").join("provider-a.json");
        std::fs::create_dir_all(root.join("providers")).expect("create providers dir");
        let seeded_root = r#"{
  "hotkey": "Alt+·",
  "assistantDepartmentApiConfigId": "provider-a::model-a"
}
"#;
        // 供应商文件里故意不带 enableAudio：缺键由 serde default 补 false。
        let seeded_provider = r#"{
  "id": "provider-a",
  "name": "Provider A",
  "requestFormat": "openai",
  "enableText": true,
  "enableImage": false,
  "enableVideo": false,
  "enableTools": true,
  "baseUrl": "https://example.com/v1",
  "apiKeys": ["k"],
  "cachedModelOptions": ["mimo-v2.5"],
  "kind": "api",
  "models": {
    "mimo-v2.5": {
      "enableImage": true,
      "enableVideo": false,
      "enableTools": true
    }
  }
}
"#;
        std::fs::write(&config_path, seeded_root).expect("write config");
        std::fs::write(&provider_path, seeded_provider).expect("write provider config");

        let cfg = read_config(&config_path).expect("read config");
        let provider = cfg
            .api_providers
            .iter()
            .find(|item| item.id == "provider-a")
            .expect("provider-a exists");
        let model = provider
            .models
            .iter()
            .find(|item| item.model == "mimo-v2.5")
            .expect("mimo-v2.5 exists");
        assert!(!model.enable_audio);

        // 读取路径一个字节都不写：缺键由 serde default 补 false，不需要回写补全。
        let after_read = std::fs::read_to_string(&config_path).expect("read config after");
        assert_eq!(after_read, seeded_root, "读配置不许改写主配置");
        let after_provider = std::fs::read_to_string(&provider_path).expect("read provider after");
        assert_eq!(after_provider, seeded_provider, "读配置不许改写供应商文件");

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn app_config_should_map_legacy_ui_size_presets_to_scales() {
        for (preset, expected_scale) in [("small", 75), ("default", 100), ("large", 125), ("extraLarge", 150)] {
            let mut doc = toml::Value::try_from(AppConfig::default()).expect("serialize default config");
            let table = doc.as_table_mut().expect("config is a TOML table");
            table.remove("uiSizeScale");
            table.insert("uiSizePreset".to_string(), toml::Value::String(preset.to_string()));

            let config: AppConfig = doc.try_into().expect("legacy preset should deserialize");
            assert_eq!(config.ui_size_scale, expected_scale, "preset: {preset}");
        }
    }

    #[test]
    fn consume_api_key_for_request_should_rotate_provider_keys_across_same_provider_models() {
        let provider_id = format!(
            "provider-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis())
                .unwrap_or(0)
        );
        let model_a = "gpt-4.1".to_string();
        let model_b = "gpt-4.1-mini".to_string();
        let mut cfg = AppConfig {
            expert_api_config_id: api_endpoint_id(&provider_id, &model_a, &default_reasoning_effort()),
            api_providers: vec![ApiProviderConfig {
                id: provider_id.clone(),
                short_id: None,
                name: "OpenAI".to_string(),
                deprecated: false,
                request_format: RequestFormat::OpenAI,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://api.openai.com/v1".to_string(),
                login_provider: String::new(),
                codex_auth_mode: default_codex_auth_mode(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: None,
                codex_custom_api_key: None,
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                api_keys: vec!["key-1".to_string(), "key-2".to_string()],
                key_cursor: 0,
                cached_model_options: vec!["gpt-4.1".to_string(), "gpt-4.1-mini".to_string()],
                models: vec![
                    ApiModelConfig {
                        model: "gpt-4.1".to_string(),
                        short_id: None,
                        display_name: String::new(),
                        deprecated: false,
                        enable_image: false,
                        enable_audio: false,
                        enable_video: false,
                        enable_tools: true,
                        reasoning_efforts: default_reasoning_efforts(),
                        temperature: 1.0,
                        custom_temperature_enabled: false,
                        context_window_tokens: 128_000,
                        max_output_tokens: 4_096,
                        custom_max_output_tokens_enabled: false,
                    },
                    ApiModelConfig {
                        model: "gpt-4.1-mini".to_string(),
                        short_id: None,
                        display_name: String::new(),
                        deprecated: false,
                        enable_image: false,
                        enable_audio: false,
                        enable_video: false,
                        enable_tools: true,
                        reasoning_efforts: default_reasoning_efforts(),
                        temperature: 1.0,
                        custom_temperature_enabled: false,
                        context_window_tokens: 128_000,
                        max_output_tokens: 4_096,
                        custom_max_output_tokens_enabled: false,
                    },
                ],
                failure_retry_count: 0,
                client_user_agent: None,
            }],
            api_configs: Vec::new(),
            ..AppConfig::default()
        };
        normalize_app_config(&mut cfg);

        let first = resolve_api_config(&cfg, Some(&api_endpoint_id(&provider_id, &model_a, &default_reasoning_effort())))
            .expect("first resolve");
        let second = resolve_api_config(&cfg, Some(&api_endpoint_id(&provider_id, &model_b, &default_reasoning_effort())))
            .expect("second resolve");
        let third = resolve_api_config(&cfg, Some(&api_endpoint_id(&provider_id, &model_a, &default_reasoning_effort())))
            .expect("third resolve");

        assert_eq!(first.api_key, "key-1".to_string());
        assert_eq!(second.api_key, "key-1".to_string());
        assert_eq!(third.api_key, "key-1".to_string());

        let first_sent = consume_api_key_for_request(&first);
        let second_sent = consume_api_key_for_request(&second);
        let third_sent = consume_api_key_for_request(&third);

        assert_eq!(first_sent, "key-1".to_string());
        assert_eq!(second_sent, "key-2".to_string());
        assert_eq!(third_sent, "key-1".to_string());
    }

    #[test]
    fn resolve_api_config_should_use_codex_custom_api_key_for_custom_url_mode() {
        let provider_id = "codex-custom-provider".to_string();
        // 端点 id 第二段是模型名，不再是模型 id。
        let model_name = "gpt-5.4".to_string();
        let mut cfg = AppConfig {
            expert_api_config_id: api_endpoint_id(&provider_id, &model_name, &default_reasoning_effort()),
            api_providers: vec![ApiProviderConfig {
                id: provider_id.clone(),
                short_id: None,
                name: "SharedChat".to_string(),
                deprecated: false,
                request_format: RequestFormat::Codex,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://new.sharedchat.cc/codex".to_string(),
                login_provider: String::new(),
                codex_auth_mode: CODEX_AUTH_MODE_CUSTOM_URL.to_string(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: Some("https://new.sharedchat.cc/codex".to_string()),
                codex_custom_api_key: Some("sharedchat-key".to_string()),
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                api_keys: Vec::new(),
                key_cursor: 0,
                cached_model_options: vec!["gpt-5.4".to_string()],
                models: vec![ApiModelConfig {
                    model: "gpt-5.4".to_string(),
                    short_id: None,
                    display_name: String::new(),
                    deprecated: false,
                    enable_image: false,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: true,
                    reasoning_efforts: default_reasoning_efforts(),
                    temperature: 1.0,
                    custom_temperature_enabled: false,
                    context_window_tokens: 128_000,
                    max_output_tokens: 4_096,
                    custom_max_output_tokens_enabled: false,
                }],
                failure_retry_count: 0,
                client_user_agent: None,
            }],
            api_configs: Vec::new(),
            ..AppConfig::default()
        };
        normalize_app_config(&mut cfg);

        let resolved = resolve_api_config(&cfg, Some(&api_endpoint_id(&provider_id, &model_name, &default_reasoning_effort())))
            .expect("custom url codex resolve");

        assert_eq!(resolved.api_key, "sharedchat-key".to_string());
        assert!(resolved.codex_auth.is_none());
        assert!(resolved
            .extra_headers
            .iter()
            .any(|(key, value)| key == "Session-Id" && !value.trim().is_empty()));
        // custom_url 模式未显式配置 originator 时回落真实产品名 p_ai_desktop，
        // 不沿用 OAuth 模式伪装官方客户端的默认 codex-tui。
        assert_eq!(resolved.codex_originator.as_deref(), Some("p_ai_desktop"));
    }

    #[test]
    fn resolve_api_config_should_keep_explicit_originator_in_custom_url_mode() {
        let provider_id = "codex-custom-originator".to_string();
        // 端点 id 第二段是模型名，不再是模型 id。
        let model_name = "gpt-5.4".to_string();
        let mut cfg = AppConfig {
            api_providers: vec![ApiProviderConfig {
                id: provider_id.clone(),
                short_id: None,
                name: "SharedChat".to_string(),
                deprecated: false,
                request_format: RequestFormat::Codex,
                allow_concurrent_requests: false,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: false,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: "https://example.com/codex".to_string(),
                login_provider: String::new(),
                codex_auth_mode: CODEX_AUTH_MODE_CUSTOM_URL.to_string(),
                codex_local_auth_path: default_codex_local_auth_path(),
                codex_custom_url: Some("https://example.com/codex".to_string()),
                codex_custom_api_key: Some("key".to_string()),
                codex_originator: "my-custom-agent".to_string(),
                codex_residency_requirement: None,
                api_keys: Vec::new(),
                key_cursor: 0,
                cached_model_options: Vec::new(),
                models: vec![ApiModelConfig {
                    model: "gpt-5.4".to_string(),
                    ..ApiModelConfig::default()
                }],
                failure_retry_count: 0,
                client_user_agent: None,
            }],
            ..AppConfig::default()
        };
        normalize_app_config(&mut cfg);
        let resolved = resolve_api_config(&cfg, Some(&api_endpoint_id(&provider_id, &model_name, &default_reasoning_effort())))
            .expect("explicit originator resolve");
        assert_eq!(resolved.codex_originator.as_deref(), Some("my-custom-agent"));
    }

    #[test]
    fn write_agents_shard_should_not_touch_conversations() {
        let root = std::env::temp_dir().join(format!("eca-app-data-shards-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("config")).expect("create temp config dir");
        let data_path = root.join("config").join("config_mark");

        let mut data = AppData::default();
        data.conversations = vec![build_test_conversation("conv-a", "Conversation A")];
        seed_app_data_shards(&data_path, &data).expect("seed layout");

        let agents_path = app_layout_agents_path(&data_path);
        let conversation_paths =
            message_store::message_store_paths(&data_path, "conv-a").expect("conversation paths");

        let conversation_before = message_store::message_store_shard_write_signature(&conversation_paths);

        let mut agents = data.agents.clone();
        agents.push(AgentProfile {
            short_id: None,
            id: "agent-added".to_string(),
            name: "Agent Added".to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        });
        assert!(write_agents_shard(&data_path, &agents).expect("write agents shard"));
        assert_eq!(
            message_store::message_store_shard_write_signature(&conversation_paths),
            conversation_before
        );
        assert!(!std::fs::read(&agents_path).expect("read agents after runtime").is_empty());
    }

    #[test]
    fn runtime_volatile_normalization_should_not_require_rewriting_after_migration_version_recorded() {
        let root = std::env::temp_dir().join(format!("eca-read-baseline-migration-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("config")).expect("create temp config dir");
        let data_path = root.join("config").join("config_mark");
        let mut data = AppData::default();
        data.data_migration_version =
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES;
        data.conversations = vec![build_test_conversation("conv-baseline", "Baseline")];
        seed_app_data_shards(&data_path, &data).expect("seed layout");
        let paths = message_store::message_store_paths(&data_path, "conv-baseline")
            .expect("conversation paths");
        let before = message_store::message_store_shard_write_signature(&paths);

        let restored = read_layout_app_data(&data_path).expect("read app data");
        let after = message_store::message_store_shard_write_signature(&paths);

        assert_eq!(
            restored.data_migration_version,
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES
        );
        assert_eq!(after, before);
        let mut conversation = read_conversation_shard_raw(&data_path, "conv-baseline")
            .expect("read raw conversation shard");
        assert!(conversation.messages[0].speaker_agent_id.is_none());
        normalize_conversation_runtime_volatile_fields(&mut conversation);
        assert_eq!(
            conversation.messages[0].speaker_agent_id.as_deref(),
            Some(USER_PERSONA_ID)
        );
        // 迁移版本已记录时读取不重写 message store：上面 after == before 已钉死。
        // 不断言 restored.conversations[0].messages 为空——分片读取必然返回完整消息，
        // 该断言在旧布局删除后不可能成立（99f5b81d 合并测试时遗留的矛盾断言）。
    }

    #[test]
    fn write_conversation_shard_should_write_message_store_and_only_touch_target() {
        let root = std::env::temp_dir().join(format!("eca-conversation-shard-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("config")).expect("create temp config dir");
        let data_path = root.join("config").join("config_mark");

        let mut data = AppData::default();
        data.conversations = vec![
            build_test_conversation("conv-a", "Conversation A"),
            build_test_conversation("conv-b", "Conversation B"),
        ];
        seed_app_data_shards(&data_path, &data).expect("seed layout");

        let legacy_conversation_a_path = app_layout_chat_conversation_path(&data_path, "conv-a");
        let legacy_conversation_b_path = app_layout_chat_conversation_path(&data_path, "conv-b");
        assert!(!legacy_conversation_a_path.exists());
        assert!(!legacy_conversation_b_path.exists());
        let conversation_a_paths =
            message_store::message_store_paths(&data_path, "conv-a").expect("conversation a paths");
        let conversation_b_paths =
            message_store::message_store_paths(&data_path, "conv-b").expect("conversation b paths");
        assert!(message_store::chat_store_read_status(&conversation_a_paths)
            .expect("conversation a sqlite status")
            .is_some());
        assert!(message_store::chat_store_read_status(&conversation_b_paths)
            .expect("conversation b sqlite status")
            .is_some());
        let mut conversation_a = read_conversation_shard(&data_path, "conv-a").expect("read conversation a");
        conversation_a.title = "Conversation A Updated".to_string();
        assert!(write_conversation_shard(&data_path, &conversation_a).expect("write conversation a"));

        let conversation_a_meta = message_store::chat_store_read_meta(&conversation_a_paths)
            .expect("read conversation a meta")
            .expect("conversation a meta exists");
        assert_eq!(conversation_a_meta.title(), "Conversation A Updated");
        let conversation_b_meta = message_store::chat_store_read_meta(&conversation_b_paths)
            .expect("read conversation b meta")
            .expect("conversation b meta exists");
        assert_eq!(conversation_b_meta.title(), "Conversation B");
        assert!(!legacy_conversation_a_path.exists());
        assert!(!legacy_conversation_b_path.exists());
    }

    #[test]
    fn upsert_chat_index_conversation_should_replace_existing_item_without_duplicates() {
        let mut conversation_a = build_test_conversation("conv-a", "Conversation A");
        let conversation_b = build_test_conversation("conv-b", "Conversation B");
        let mut index = build_chat_index_file(&[conversation_a.clone(), conversation_b.clone()]);

        conversation_a.updated_at = "2026-04-15T12:34:56Z".to_string();
        conversation_a.status = "archived".to_string();
        conversation_a.archived_at = Some("2026-04-15T12:34:56Z".to_string());

        upsert_chat_index_conversation(&mut index, &conversation_a);

        assert_eq!(index.conversations.len(), 2);
        let updated = index
            .conversations
            .iter()
            .find(|item| item.id == "conv-a")
            .expect("find updated chat index item");
        assert_eq!(updated.updated_at, "2026-04-15T12:34:56Z");
        assert_eq!(updated.status, "archived");
        assert_eq!(
            updated.archived_at.as_deref(),
            Some("2026-04-15T12:34:56Z")
        );
    }

    #[test]
    fn remove_chat_index_conversation_should_drop_matching_item_only() {
        let conversation_a = build_test_conversation("conv-a", "Conversation A");
        let conversation_b = build_test_conversation("conv-b", "Conversation B");
        let mut index = build_chat_index_file(&[conversation_a, conversation_b]);

        remove_chat_index_conversation(&mut index, "conv-a");

        assert_eq!(index.conversations.len(), 1);
        assert!(index.conversations.iter().all(|item| item.id != "conv-a"));
        assert!(index.conversations.iter().any(|item| item.id == "conv-b"));
    }

    #[test]
    fn migration_package_version_should_allow_importing_older_data_versions() {
        let manifest = MigrationManifest {
            schema_version: MIGRATION_SCHEMA_VERSION,
            migration_version:
                DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES,
            app_version: "0.18.8".to_string(),
            exported_at: "2026-07-07T00:00:00Z".to_string(),
        };
        let mut payload = MigrationPayload {
            config: AppConfig::default(),
            runtime_data: MigrationRuntimeData::default(),
            memories: Vec::new(),
            oauth_files: Vec::new(),
            avatar_files: Vec::new(),
        };
        payload.runtime_data.data_migration_version =
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES;

        let version = assert_manifest_version(&manifest, &payload).expect("allow older import");
        assert_eq!(
            version,
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES
        );
    }

    #[test]
    fn migration_package_version_should_reject_newer_data_versions() {
        let newer_version = DATA_MIGRATION_CURRENT_VERSION + 1;
        let manifest = MigrationManifest {
            schema_version: MIGRATION_SCHEMA_VERSION,
            migration_version: newer_version,
            app_version: "0.99.0".to_string(),
            exported_at: "2026-07-07T00:00:00Z".to_string(),
        };
        let mut payload = MigrationPayload {
            config: AppConfig::default(),
            runtime_data: MigrationRuntimeData::default(),
            memories: Vec::new(),
            oauth_files: Vec::new(),
            avatar_files: Vec::new(),
        };
        payload.runtime_data.data_migration_version = newer_version;

        let err = assert_manifest_version(&manifest, &payload).expect_err("reject newer import");
        assert!(err.contains("迁移版本不兼容"));
        assert!(err.contains(&format!("V{newer_version}")));
    }

    fn build_test_conversation(id: &str, title: &str) -> Conversation {
        Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: id.to_string(),
            title: title.to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: "chat".to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: None,
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: vec![ChatMessage {
                id: format!("{id}-message-1"),
                role: "user".to_string(),
                created_at: "2026-04-15T00:00:00Z".to_string(),
                speaker_agent_id: None,
                parts: vec![MessagePart::Text {
                    text: "hello".to_string(),
                reasoning_content: None,
            }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
            meme_annotations: None,
            }],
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

    fn config_test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("eca-config-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp test root");
        std::fs::create_dir_all(root.join("llm-workspace")).expect("create temp llm workspace");
        AppState {
            app_handle: Arc::new(Mutex::new(None)),
            config_path: root.join("app_config.json"),
            data_path: root.join("config_mark"),
            llm_workspace_path: root.join("llm-workspace"),
            shared_http_client: reqwest::Client::new(),
            terminal_shell: detect_default_terminal_shell(),
            terminal_shell_candidates: detect_terminal_shell_candidates(),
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
            cached_conversation_dirty_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            cached_deleted_conversation_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            app_data_persist_write_lock: Arc::new(Mutex::new(())),
            last_panic_snapshot: Arc::new(Mutex::new(None)),
            inflight_chat_abort_handles: Arc::new(Mutex::new(std::collections::HashMap::new())),
            stopped_request_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            chat_stop_notify: Arc::new(tokio::sync::Notify::new()),
            inflight_completed_tool_history: Arc::new(Mutex::new(std::collections::HashMap::new())),
            terminal_session_roots: Arc::new(Mutex::new(std::collections::HashMap::new())),
            terminal_live_sessions: Arc::new(tokio::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            terminal_background_shell_tasks: Arc::new(tokio::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            terminal_pending_approvals: Arc::new(Mutex::new(std::collections::HashMap::new())),
            schedule_events: Arc::new(Mutex::new(ScheduleEventStore::default())),
            conversation_runtime_slots: Arc::new(Mutex::new(std::collections::HashMap::new())),
            conversation_processing_claims: Arc::new(Mutex::new(std::collections::HashSet::new())),
            goal_continue_suppressed_conversation_ids: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            pending_chat_result_senders: Arc::new(Mutex::new(std::collections::HashMap::new())),
            pending_chat_delta_channels: Arc::new(Mutex::new(std::collections::HashMap::new())),
            accepted_submit_trace_ids: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            active_chat_view_bindings: Arc::new(Mutex::new(std::collections::HashMap::new())),
            conversation_list_activity_marks: Arc::new(Mutex::new(std::collections::HashMap::new())),
            dequeue_lock: Arc::new(Mutex::new(())),
            timer_scheduler_notify: Arc::new(tokio::sync::Notify::new()),
            delegate_runtime_threads: Arc::new(Mutex::new(std::collections::HashMap::new())),
            delegate_recent_threads: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            provider_streaming_disabled_keys: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            provider_system_message_user_fallback_keys: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            provider_request_gates: Arc::new(tokio::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            remote_im_contact_runtime_states: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            remote_im_channel_state_write_locks: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            hidden_skill_snapshot_cache: Arc::new(Mutex::new(String::new())),
            conversation_project_skills_cache: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            preferred_release_source: Arc::new(Mutex::new("github".to_string())),
            migration_preview_dirs: Arc::new(Mutex::new(std::collections::HashMap::new())),
            delegate_active_ids: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            backend_ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn storage_and_stt_test_state() -> AppState {
        config_test_state()
    }

    /// 以真实本机快照数据独立驱动 V5 组织迁移（不依赖运行态、不依赖 AppConfig 解析结果）。
    /// 标记 `#[ignore]`：输入位于未被 git 跟踪的 `.pai/temp/`，CI 与全新克隆环境必然缺失，
    /// 不能进常驻测试集（否则整仓测试变红）。手动执行：
    /// V9 拆缺 id 的条目时必须把 id 写进文件：只换文件名不写 id 的话，
    /// 每次读取都会生成新 uuid，人格身份在重启之间漂移。
    #[test]
    fn migrate_v8_to_v9_should_inject_stable_id_for_items_without_id() {
        let state = config_test_state();
        write_agents_json(&state.data_path, "{\"agents\":[{},{}]}");
        let config = AppConfig::default();
        let context = crate::DataMigrationContext {
            state: &state,
            config: &config,
        };
        assert!(crate::migrate_v8_to_v9(&context), "两条缺 id 条目应该被拆出去");

        let agents_dir = crate::app_layout_agents_dir(&state.data_path);
        let files = std::fs::read_dir(&agents_dir)
            .expect("list agents dir")
            .filter_map(std::result::Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 2, "两条缺 id 的条目要各占一个文件，不能塌成一个");

        let mut ids = Vec::new();
        for entry in files {
            let text = std::fs::read_to_string(entry.path()).expect("读拆出来的文件");
            let value: Value = serde_json::from_str(&text).expect("拆出来的必须是合法 JSON");
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            assert!(
                !id.trim().is_empty(),
                "拆出来的文件必须带 id，否则每次读都会换一个新身份"
            );
            ids.push(id);
        }
        assert_ne!(ids[0], ids[1], "两条不能拿到同一个 id");

        // 再读一遍：id 必须原样还在，不能又变一个
        let read_back = crate::read_agents_dir_outcome(&state.data_path).expect("读回人格");
        for id in &ids {
            assert!(
                read_back.iter().any(|agent| &agent.id == id),
                "拆出来的 id 在读取后必须保持不变：{id}"
            );
        }
    }

    #[test]
    fn migrate_v1_to_v2_should_fill_assistant_workspace_for_empty_conversations() {
        let state = config_test_state();
        let chat_dir = crate::app_layout_chat_dir(&state.data_path);
        std::fs::create_dir_all(&chat_dir).expect("create chat dir");
        let db_path = chat_dir.join("chat_metadata.sqlite");
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open metadata db");
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS conversation_metadata (
                   conversation_id TEXT PRIMARY KEY,
                   metadata_json TEXT NOT NULL,
                   storage_revision INTEGER NOT NULL DEFAULT 0,
                   updated_at TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'active',
                   conversation_kind TEXT NOT NULL DEFAULT 'regular'
                 );",
            )
            .expect("create metadata table");
            let insert = |id: &str, kind: &str, status: &str, meta: serde_json::Value| {
                conn.execute(
                    "INSERT INTO conversation_metadata (conversation_id, metadata_json, updated_at, status, conversation_kind) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![id, serde_json::to_string(&meta).expect("serialize meta"), "2026-01-01T00:00:00Z", status, kind],
                )
                .expect("insert metadata row");
            };
            // 空壳普通会话：该补工作区。
            insert(
                "c-empty",
                "chat",
                "active",
                serde_json::json!({
                    "id": "c-empty",
                    "conversationKind": "chat",
                    "status": "active",
                    "shellWorkspaces": [],
                }),
            );
            // 归档会话：不补。
            insert(
                "c-archived",
                "chat",
                "archived",
                serde_json::json!({
                    "id": "c-archived",
                    "conversationKind": "chat",
                    "status": "archived",
                    "shellWorkspaces": [],
                }),
            );
            // 已有工作区的会话：不动。
            insert(
                "c-has-workspace",
                "chat",
                "active",
                serde_json::json!({
                    "id": "c-has-workspace",
                    "conversationKind": "chat",
                    "status": "active",
                    "shellWorkspaces": [{
                        "id": "keep-me",
                        "name": "已有",
                        "path": "/tmp/keep",
                        "level": "main",
                        "access": "full_access",
                        "builtIn": false
                    }],
                }),
            );
        }

        let config = AppConfig::default();
        let context = crate::DataMigrationContext {
            state: &state,
            config: &config,
        };
        assert!(
            crate::migrate_v1_to_v2(&context),
            "空壳会话应被补上工作区"
        );

        let conn = rusqlite::Connection::open(&db_path).expect("reopen metadata db");
        let read_meta = |id: &str| -> serde_json::Value {
            let raw: String = conn
                .query_row(
                    "SELECT metadata_json FROM conversation_metadata WHERE conversation_id=?1",
                    [id],
                    |row| row.get(0),
                )
                .expect("read metadata row");
            serde_json::from_str(&raw).expect("parse metadata json")
        };

        let filled = read_meta("c-empty");
        let workspaces = filled["shellWorkspaces"]
            .as_array()
            .expect("shellWorkspaces array");
        assert_eq!(workspaces.len(), 1, "空壳会话应补一个主工作区");
        assert_eq!(workspaces[0]["level"], "main");
        assert!(
            !workspaces[0]["path"].as_str().unwrap_or("").trim().is_empty(),
            "补出来的工作区必须有路径"
        );
        assert!(
            filled["shellWorkspacePath"].is_null(),
            "补完之后旧字段要清空"
        );

        assert!(
            read_meta("c-archived")["shellWorkspaces"]
                .as_array()
                .expect("archived workspaces")
                .is_empty(),
            "归档会话不该被补工作区"
        );
        assert_eq!(
            read_meta("c-has-workspace")["shellWorkspaces"]
                .as_array()
                .expect("existing workspaces")[0]["id"],
            "keep-me",
            "已有工作区的会话不能被改动"
        );
    }

    /// `cargo test migration_should_convert_snapshot -- --ignored`
    #[test]
    #[ignore = "依赖本机未跟踪快照 .pai/temp/local-data-snapshot-20260915，需手动 --ignored 运行"]
    fn migration_should_convert_snapshot_departments_into_agent_organization() {
        // CARGO_MANIFEST_DIR = <repo>/.pai/.worktree/drop-department/src-tauri
        let snapshot = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../temp/local-data-snapshot-20260915");
        let snapshot_config = snapshot.join("config/app_config.toml");
        let snapshot_agents = snapshot.join("config/agents.json");
        assert!(
            snapshot_config.exists() && snapshot_agents.exists(),
            "本机快照缺失，无法验证迁移：{}",
            snapshot.display()
        );

        let state = config_test_state();
        let root = state
            .config_path
            .parent()
            .expect("config path parent")
            .to_path_buf();
        std::fs::create_dir_all(root.join("config")).expect("create config dir");
        std::fs::create_dir_all(root.join("llm-workspace/skills")).expect("create skills dir");
        std::fs::copy(&snapshot_config, &state.config_path).expect("copy snapshot config");
        std::fs::copy(&snapshot_agents, root.join("config/agents.json")).expect("copy snapshot agents");

        // 用默认配置作为迁移上下文：不含自定义工作区，skill 写出被隔离到临时目录。
        let config = AppConfig::default();
        let context = crate::DataMigrationContext {
            state: &state,
            config: &config,
        };
        let stats = crate::migrate_v2_to_v5(&context);
        assert!(stats, "迁移应产生人格数据变化");

        let agents = crate::read_agents_shard(&state.data_path).expect("read migrated agents");
        let by_id = |id: &str| {
            agents
                .iter()
                .find(|agent| agent.id == id)
                .unwrap_or_else(|| panic!("agent {id} 不存在"))
        };

        // 自定义部门「八重堂」溶解进 yae-miko。
        let yae = by_id("yae-miko");
        assert!(!yae.summary.trim().is_empty(), "人格简介应接替部门 summary");
        assert!(
            yae.resident_skill_names.iter().any(|name| name == "八重堂"),
            "八重堂应转为常驻 skill"
        );
        assert!(!yae.api_config_ids.is_empty(), "部门模型应并入人格");
        assert!(yae.permission_control.enabled, "部门权限应并入人格且启用");

        // 自定义部门「全栈工程师」溶解进 persona-1781792413924。
        let engineer = by_id("persona-1781792413924");
        assert!(
            engineer
                .resident_skill_names
                .iter()
                .any(|name| name == "全栈工程师"),
            "全栈工程师应转为常驻 skill"
        );
        assert!(engineer.permission_control.enabled, "全栈工程师权限应并入人格");

        // 主助理根是 default-agent，其下级应含内置人格与八重堂成员。
        // 内置 2 个人格（reviewer/support）由代码预设补齐，
        // 它们与根的层级来自代码预设而非迁移推导，迁移只补自定义部门相关的人-人边。
        let assistants = by_id(DEFAULT_AGENT_ID);
        let assistants_children = &assistants.child_agent_ids;
        assert!(assistants_children.iter().any(|id| id == DEPUTY_AGENT_ID));
        assert!(assistants_children.iter().any(|id| id == "yae-miko"));
        for node_id in ["reviewer", "support"] {
            assert!(
                assistants_children.iter().any(|id| id == node_id),
                "内置人格 {node_id} 应由代码预设挂到根"
            );
        }

        // 原部门层级保留：文本整理员成员挂在全栈工程师人格下。
        assert!(
            engineer
                .child_agent_ids
                .iter()
                .any(|id| id == "agent-1788547230"),
            "文本整理员成员应挂在全栈工程师人格下"
        );
        // 文本整理员不应越过全栈工程师直接挂到根。
        assert!(
            !assistants_children.iter().any(|id| id == "agent-1788547230"),
            "文本整理员成员不应直接挂根"
        );
        // 不应残留指向不存在人格的悬空边。
        for agent in &agents {
            for child in &agent.child_agent_ids {
                assert!(
                    agents.iter().any(|other| &other.id == child),
                    "悬空下级边: {} -> {}",
                    agent.id,
                    child
                );
            }
        }

        // 自定义部门 skill 已写出到工作区。
        let skills_root = state.llm_workspace_path.join("skills");
        assert!(skills_root.join("八重堂/SKILL.md").exists());
        assert!(skills_root.join("全栈工程师/SKILL.md").exists());
        assert!(skills_root.join("文本整理员/SKILL.md").exists());

        // 幂等：重复迁移不再产生变化。
        let second = crate::migrate_v2_to_v5(&context);
        assert!(!second, "重复迁移应幂等");
    }

    #[test]
    fn avatar_path_should_keep_absolute_and_resolve_relative_against_data_root() {
        let root = std::env::temp_dir().join(format!("eca-avatar-path-{}", Uuid::new_v4()));
        let data_path = root.join("config_mark");

        assert_eq!(avatar_relative_path("agent-x.webp"), "avatars/agent-x.webp");
        assert_eq!(
            avatar_path_to_absolute(&data_path, "avatars/agent-x.webp"),
            root.join("avatars").join("agent-x.webp")
        );

        let absolute = std::env::temp_dir().join("eca-elsewhere").join("agent-y.webp");
        assert_eq!(
            avatar_path_to_absolute(&data_path, &absolute.to_string_lossy()),
            absolute
        );
    }

    #[test]
    fn migration_should_rewrite_absolute_avatar_paths_and_stay_idempotent() {
        let state = config_test_state();
        let avatars_dir = avatar_storage_dir(&state).expect("avatar dir");
        std::fs::create_dir_all(&avatars_dir).expect("create avatars dir");
        std::fs::write(avatars_dir.join("agent-real.webp"), b"x").expect("write avatar file");

        // 存的是别的数据根下的绝对路径，但文件名在当前头像目录里存在 → 应归一为相对路径。
        let stale_absolute = std::env::temp_dir()
            .join("eca-other-root")
            .join("avatars")
            .join("agent-real.webp")
            .to_string_lossy()
            .to_string();
        // 当前头像目录里没有同名文件 → 保留原值，不做无声抹除。
        let missing_absolute = std::env::temp_dir()
            .join("eca-nowhere")
            .join("avatars")
            .join("agent-ghost.webp")
            .to_string_lossy()
            .to_string();

        let make_agent = |id: &str, avatar: Option<String>| AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: avatar,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        };

        let mut agents = AppData::default().agents;
        agents.push(make_agent("agent-abs", Some(stale_absolute)));
        agents.push(make_agent("agent-rel", Some("avatars/agent-rel.webp".to_string())));
        agents.push(make_agent("agent-missing", Some(missing_absolute.clone())));
        write_agents_shard(&state.data_path, &agents).expect("write agents shard");

        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };
        let stats = migrate_v5_to_v6(&context);
        assert!(stats);

        let after = read_agents_shard(&state.data_path).expect("read agents shard");
        let avatar_of = |id: &str| {
            after
                .iter()
                .find(|agent| agent.id == id)
                .and_then(|agent| agent.avatar_path.clone())
        };
        assert_eq!(avatar_of("agent-abs").as_deref(), Some("avatars/agent-real.webp"));
        assert_eq!(avatar_of("agent-rel").as_deref(), Some("avatars/agent-rel.webp"));
        assert_eq!(avatar_of("agent-missing").as_deref(), Some(missing_absolute.as_str()));

        // 幂等：已是相对路径的不会被再次改写。
        let second = migrate_v5_to_v6(&context);
        assert!(!second, "重复迁移应幂等");
    }

    #[test]
    fn migration_should_remove_hr_persona_and_prune_child_references() {
        let state = config_test_state();
        let make_agent = |id: &str, child_agent_ids: Vec<String>| AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids,
            external: None,
        };

        // 历史数据：根人格的下级列表含 hr，且数据里已落下一个 hr 人格节点。
        let agents = vec![
            make_agent("default-agent", vec!["hr".to_string(), "support".to_string()]),
            make_agent("hr", Vec::new()),
            make_agent("support", Vec::new()),
        ];
        write_agents_shard(&state.data_path, &agents).expect("write agents shard");

        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };
        let stats = migrate_v6_to_v7(&context);
        assert!(stats);

        let after = read_agents_shard(&state.data_path).expect("read agents shard");
        assert!(
            !after.iter().any(|agent| agent.id == "hr"),
            "已废弃的 hr 人格节点应被移除"
        );
        let root = after
            .iter()
            .find(|agent| agent.id == "default-agent")
            .expect("root");
        assert!(
            !root.child_agent_ids.iter().any(|child| child == "hr"),
            "对 hr 的下级引用应被摘除"
        );
        assert!(
            root.child_agent_ids.iter().any(|child| child == "support"),
            "其他下级应保留"
        );

        // 幂等：再次执行不再产生变化。
        let second = migrate_v6_to_v7(&context);
        assert!(!second, "重复迁移应幂等");
    }

    #[test]
    fn migration_should_correct_deputy_system_flag() {
        let state = config_test_state();
        // 历史数据：副手被错标为系统人格。
        let mut agents = AppData::default().agents;
        for agent in agents.iter_mut() {
            if agent.id == DEPUTY_AGENT_ID {
                agent.is_built_in_system = true;
            }
        }
        write_agents_shard(&state.data_path, &agents).expect("write agents shard");

        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };
        let stats = migrate_v7_to_v8(&context);
        assert!(stats);

        let after = read_agents_shard(&state.data_path).expect("read agents shard");
        let deputy = after
            .iter()
            .find(|agent| agent.id == DEPUTY_AGENT_ID)
            .expect("deputy agent");
        assert!(!deputy.is_built_in_system, "副手不应再被标为系统人格");

        // 幂等：再次执行不再产生变化。
        let second = migrate_v7_to_v8(&context);
        assert!(!second, "重复迁移应幂等");
    }

    #[test]
    fn sync_block_bridge_inside_tokio_worker_should_not_panic() {
        // 复现 Grok 供应商发消息时崩溃的场景：resolve_api_config 会在 tokio 工作线程里
        // 同步驱动 Grok token 解析，直接 block_on 会 panic
        // （Cannot start a runtime from within a runtime）。
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build multi-thread tokio runtime");
        let value = runtime.block_on(async {
            tokio::spawn(async { block_on_async(async { Ok::<u32, String>(7) }) })
                .await
                .expect("join bridge task")
                .expect("bridge value")
        });
        assert_eq!(value, 7);
    }

    // ==================== 运行态与废弃字段不落盘 ====================

    fn test_provider_with_models(provider_id: &str, model_ids: &[&str]) -> ApiProviderConfig {
        ApiProviderConfig {
            id: provider_id.to_string(),
            short_id: None,
            name: "Provider A".to_string(),
            deprecated: false,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: true,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.example.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: Vec::new(),
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models: model_ids
                .iter()
                .map(|model_id| ApiModelConfig {
                    model: (*model_id).to_string(),
                    short_id: None,
                    display_name: String::new(),
                    deprecated: false,
                    enable_image: false,
                    enable_audio: false,
                    enable_video: false,
                    enable_tools: true,
                    reasoning_efforts: default_reasoning_efforts(),
                    temperature: default_api_temperature(),
                    custom_temperature_enabled: false,
                    context_window_tokens: default_context_window_tokens(),
                    max_output_tokens: default_max_output_tokens(),
                    custom_max_output_tokens_enabled: false,
                })
                .collect(),
            failure_retry_count: default_failure_retry_count(),
            client_user_agent: None,
        }
    }

    fn test_mcp_server_config(id: &str) -> McpServerConfig {
        McpServerConfig {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            enabled: true,
            definition_json: r#"{"command":"npx"}"#.to_string(),
            oauth_capable: false,
            has_oauth_token: false,
            tool_policies: Vec::new(),
            cached_tools: Vec::new(),
            instructions: String::new(),
            last_status: "ready".to_string(),
            last_error: String::new(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    /// 旧键（`apiConfigs` / `tools` / `keyCursor` / `cachedModelOptions` / `mcpServers`）留在文件里
    /// 也必须读得动：属于用户设定的照样读进来，磁盘上的派生 `apiConfigs` 被重算结果覆盖。
    #[test]
    fn legacy_config_with_removed_and_runtime_keys_should_still_load() {
        let state = config_test_state();
        let path = state.config_path.clone();
        std::fs::create_dir_all(path.parent().expect("config parent")).expect("create config dir");
        let providers_dir = path.with_file_name("providers");
        std::fs::create_dir_all(&providers_dir).expect("create providers dir");
        std::fs::write(
            &path,
            r#"{
  "hotkey": "Alt+·",
  "mcpServers": [
    { "id": "embedded-mcp", "name": "Embedded", "definitionJson": "{\"command\":\"npx\"}" }
  ],
  "apiConfigs": [
    {
      "id": "legacy-config",
      "name": "Legacy",
      "requestFormat": "openai",
      "baseUrl": "https://legacy.example.com/v1",
      "apiKey": "legacy-key",
      "model": "legacy-model",
      "enableAudio": false,
      "tools": [{ "id": "exec", "enabled": true }]
    }
  ]
}
"#,
        )
        .expect("write legacy config");
        std::fs::write(
            providers_dir.join("provider-a.json"),
            r#"{
  "kind": "api",
  "id": "provider-a",
  "name": "Provider A",
  "requestFormat": "openai",
  "baseUrl": "https://api.example.com/v1",
  "apiKeys": ["key-1", "key-2"],
  "keyCursor": 1,
  "cachedModelOptions": ["gpt-4.1"],
  "enableAudio": false,
  "tools": [{ "id": "write", "enabled": true }],
  "models": {
    "gpt-4.1": { "enableAudio": false }
  }
}
"#,
        )
        .expect("write legacy provider config");

        let config = read_config(&path).expect("旧文件应能正常读入");

        let provider = config.api_providers.first().expect("provider parsed");
        assert_eq!(provider.id, "provider-a");
        assert_eq!(provider.key_cursor, 1, "旧 keyCursor 仍读入结构体（只是不再写盘）");
        assert_eq!(provider.cached_model_options, vec!["gpt-4.1".to_string()]);
        assert_eq!(config.mcp_servers.len(), 1, "旧内嵌 mcpServers 仍读入结构体（只是不再写盘）");
        assert_eq!(config.api_configs.len(), 6, "apiConfigs 读后由 apiProviders 按协议派生六档");
        assert_eq!(
            config.api_configs[0].id, "provider-a::gpt-4.1::none",
            "端点 id 是 `供应商::模型名::思考等级`，按协议档位序排列"
        );
        assert!(
            !config.api_configs.iter().any(|api| api.id == "legacy-config"),
            "磁盘上的旧 apiConfigs 应被重算结果覆盖"
        );
    }

    /// 写盘：用户设定要留，运行态与派生数据一个键都不许出现。
    #[test]
    fn write_config_should_not_persist_runtime_or_derived_keys() {
        let state = config_test_state();
        let path = state.config_path.clone();
        let mut config = AppConfig::default();
        config.api_providers = vec![test_provider_with_models("provider-a", &["model-a", "model-b"])];
        config.api_providers[0].key_cursor = 3;
        config.api_providers[0].cached_model_options = vec!["model-a".to_string()];
        config.mcp_servers = vec![test_mcp_server_config("embedded-mcp")];
        expand_api_configs_from_providers(&mut config);
        assert_eq!(config.api_configs.len(), 12, "内存里仍保留派生 apiConfigs：两个模型各六档端点");

        write_config(&path, &config).expect("write config");
        let text = std::fs::read_to_string(&path).expect("read written config");

        assert!(!text.contains("apiProviders"), "供应商已各自成文件，主配置不再重复写：{text}");
        assert!(!text.contains("apiConfigs"), "派生 apiConfigs 不落盘：{text}");
        assert!(!text.contains("mcpServers"), "运行态 mcpServers 不落盘：{text}");

        let provider_text = std::fs::read_to_string(
            path.with_file_name("providers").join("provider-a.json"),
        )
        .expect("read written provider config");
        assert!(provider_text.contains("\"models\""), "用户设定仍要落盘：{provider_text}");
        assert!(
            provider_text.contains("\"model-a\""),
            "模型以名字为键落盘：{provider_text}"
        );
        assert!(!provider_text.contains("keyCursor"), "密钥轮换游标不落盘：{provider_text}");
        assert!(
            !provider_text.contains("cachedModelOptions"),
            "模型列表缓存不落盘：{provider_text}"
        );
    }

    /// 供应商文件读回后，仍按 apiProviders 全量展开成端点。
    #[test]
    fn read_config_should_rebuild_api_configs_from_providers() {
        let state = config_test_state();
        let path = state.config_path.clone();
        std::fs::create_dir_all(path.parent().expect("config parent")).expect("create config dir");
        let providers_dir = path.with_file_name("providers");
        std::fs::create_dir_all(&providers_dir).expect("create providers dir");
        std::fs::write(&path, "{\n  \"hotkey\": \"Alt+·\"\n}\n").expect("write config");
        std::fs::write(
            providers_dir.join("provider-a.json"),
            r#"{
  "kind": "api",
  "id": "provider-a",
  "name": "Provider A",
  "baseUrl": "https://api.example.com/v1",
  "enableAudio": false,
  "models": {
    "gpt-4.1": { "enableAudio": false },
    "gpt-4.1-mini": { "enableAudio": false }
  }
}
"#,
        )
        .expect("write provider config without apiConfigs");

        let config = read_config(&path).expect("read config");
        let ids = config
            .api_configs
            .iter()
            .map(|api| api.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec![
                "provider-a::gpt-4.1::none",
                "provider-a::gpt-4.1::low",
                "provider-a::gpt-4.1::medium",
                "provider-a::gpt-4.1::high",
                "provider-a::gpt-4.1::xhigh",
                "provider-a::gpt-4.1::max",
                "provider-a::gpt-4.1-mini::none",
                "provider-a::gpt-4.1-mini::low",
                "provider-a::gpt-4.1-mini::medium",
                "provider-a::gpt-4.1-mini::high",
                "provider-a::gpt-4.1-mini::xhigh",
                "provider-a::gpt-4.1-mini::max",
            ],
            "每个模型按协议派生全量六档端点"
        );
        assert_eq!(config.api_configs[0].name, "Provider A/gpt-4.1");
    }

    /// MCP 定义的来源是 workspace 目录，app_config 里的内嵌 mcpServers 已不是来源。
    #[test]
    fn mcp_definitions_should_still_load_from_workspace_dir() {
        let state = config_test_state();
        std::fs::create_dir_all(state.config_path.parent().expect("config parent"))
            .expect("create config dir");
        std::fs::write(
            &state.config_path,
            r#"{
  "hotkey": "Alt+·",
  "mcpServers": [
    { "id": "embedded-mcp", "name": "Embedded", "definitionJson": "{\"command\":\"npx\"}" }
  ]
}
"#,
        )
        .expect("write config with embedded mcp servers");

        let servers_dir = state.llm_workspace_path.join("mcp").join("servers");
        std::fs::create_dir_all(&servers_dir).expect("create mcp servers dir");
        std::fs::write(
            servers_dir.join("demo-mcp.json"),
            r#"{"command":"npx","args":["-y","demo-mcp"]}"#,
        )
        .expect("write mcp server file");

        let servers = load_workspace_mcp_servers(&state).expect("load workspace mcp servers");
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].id, "demo-mcp");
        assert!(
            !servers.iter().any(|server| server.id == "embedded-mcp"),
            "内嵌 mcpServers 不应再参与运行时装配"
        );
    }

    /// 游标不落盘，但进程内轮换照旧：一次写盘 + 读回之后仍能从第二个密钥继续。
    #[test]
    fn key_rotation_should_keep_working_without_persisting_cursor() {
        let state = config_test_state();
        let path = state.config_path.clone();
        let provider_id = format!("provider-rotate-{}", Uuid::new_v4());
        let mut config = AppConfig::default();
        config.api_providers = vec![test_provider_with_models(&provider_id, &["model-a"])];
        config.api_providers[0].api_keys = vec!["key-1".to_string(), "key-2".to_string()];
        expand_api_configs_from_providers(&mut config);

        let first = select_and_advance_provider_api_key(&config.api_providers[0]);
        assert_eq!(first, "key-1");

        write_config(&path, &config).expect("write config");
        let text = std::fs::read_to_string(&path).expect("read written config");
        assert!(!text.contains("keyCursor"), "游标不落盘：{text}");

        let reloaded = read_config(&path).expect("read config");
        let provider = reloaded.api_providers.first().expect("provider");
        assert_eq!(provider.key_cursor, 0, "磁盘不带游标，读回为 0");
        let second = select_and_advance_provider_api_key(provider);
        assert_eq!(second, "key-2", "进程内游标态仍在，轮换继续");
    }

    // ==================== 人格文件：内置兜底 / 覆盖 / 逐条容错 ====================

    fn agents_test_data_path() -> PathBuf {
        let root = std::env::temp_dir().join(format!("eca-agents-file-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("config")).expect("create temp config dir");
        root.join("config").join("config_mark")
    }

    /// 往人格目录里写一个文件。`id` 决定文件名（与业务同一条安全化规则）。
    fn write_agent_file(data_path: &PathBuf, id: &str, content: &str) -> PathBuf {
        let path = app_layout_agent_file_path(data_path, id);
        std::fs::create_dir_all(path.parent().expect("agents dir")).expect("create agents dir");
        std::fs::write(&path, content).expect("write agent file");
        path
    }

    fn agent_file_json(id: &str, name: &str) -> String {
        format!(
            "{{\"id\":\"{id}\",\"name\":\"{name}\",\"systemPrompt\":\"p\",\"createdAt\":\"2026-01-01T00:00:00Z\",\"updatedAt\":\"2026-01-01T00:00:00Z\"}}"
        )
    }

    fn write_agents_json(data_path: &PathBuf, content: &str) {
        let path = app_layout_agents_path(data_path);
        std::fs::create_dir_all(path.parent().expect("agents parent")).expect("agents dir");
        std::fs::write(path, content).expect("write agents file");
    }


    #[test]
    fn read_agents_shard_should_accept_trailing_comma_and_comments() {
        // 字段齐全的文件才会「只被读、不被改写」，因此这里都带上时间戳。
        let stamp = "\"createdAt\": \"2026-01-01T00:00:00Z\", \"updatedAt\": \"2026-01-01T00:00:00Z\"";
        // 尾逗号
        let trailing = agents_test_data_path();
        write_agents_json(
            &trailing,
            &format!(
                "{{\n  \"agents\": [\n    {{\"id\": \"agent-x\", \"name\": \"X\", \"systemPrompt\": \"p\", {stamp}}},\n  ]\n}}\n"
            ),
        );
        let agents = read_agents_shard(&trailing).expect("尾逗号应被接受");
        assert!(agents.iter().any(|agent| agent.id == "agent-x"));

        // 注释
        let commented = agents_test_data_path();
        write_agents_json(
            &commented,
            &format!(
                "{{\n  // 这是行注释\n  \"agents\": [\n    /* 块注释 */ {{\"id\": \"agent-y\", \"name\": \"Y\", \"systemPrompt\": \"p\", {stamp}}}\n  ]\n}}\n"
            ),
        );
        let agents = read_agents_shard(&commented).expect("注释应被接受");
        assert!(agents.iter().any(|agent| agent.id == "agent-y"));

        // 尾逗号 + 注释混合
        let mixed = agents_test_data_path();
        let mixed_content = format!(
            "{{\n  // 人格配置\n  \"agents\": [\n    {{\"id\": \"agent-z\", \"name\": \"Z\", \"systemPrompt\": \"p\", {stamp}}}, // 留着方便加\n  ],\n}}\n"
        );
        write_agents_json(&mixed, &mixed_content);
        let agents = read_agents_shard(&mixed).expect("尾逗号 + 注释混合也应被接受");
        assert!(agents.iter().any(|agent| agent.id == "agent-z"));

        // 合法 JSONC 不该被当成损坏：不备份、也不改写（保住用户写的注释）
        for path in [&trailing, &commented, &mixed] {
            assert!(
                agents_backup_files(path).is_empty(),
                "合法 JSONC 不该产生备份：{path:?}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(app_layout_agents_path(&mixed)).expect("读文件"),
            mixed_content,
            "读得通、又没什么要补的文件不该被重写（注释是用户写的，不能抹掉）"
        );
    }

    #[test]
    fn read_agents_shard_should_override_built_in_by_id_and_append_custom() {
        let data_path = agents_test_data_path();
        let renamed = format!(
            "{{\"id\": \"{DEFAULT_AGENT_ID}\", \"name\": \"我改过的 Pai\", \"systemPrompt\": \"改过的提示词\"}}"
        );
        let custom = "{\"id\": \"agent-custom\", \"name\": \"自定义\", \"systemPrompt\": \"p\"}";
        write_agents_json(
            &data_path,
            &format!("{{\"agents\": [{renamed}, {custom}]}}"),
        );

        let agents = read_agents_shard(&data_path).expect("读取人格");
        let pai = agents
            .iter()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("内置 Pai 必须在");
        assert_eq!(pai.name, "我改过的 Pai", "同 id 文件条目应覆盖内置");
        // 文件里没写的内置人格仍然存在
        assert!(agents.iter().any(|agent| agent.id == DEPUTY_AGENT_ID));
        assert!(agents.iter().any(|agent| agent.id == "reviewer"));
        assert!(
            agents.iter().any(|agent| agent.id == "agent-custom"),
            "非内置 id 应追加为自定义人格"
        );
    }

    #[test]
    fn read_agents_shard_should_fill_missing_created_at() {
        let data_path = agents_test_data_path();
        write_agents_json(
            &data_path,
            "{\"agents\": [{\"id\": \"agent-no-time\", \"name\": \"无时间\", \"systemPrompt\": \"p\"}]}",
        );
        let agents = read_agents_shard(&data_path).expect("缺时间戳不应被拒");
        let agent = agents
            .iter()
            .find(|agent| agent.id == "agent-no-time")
            .expect("缺 createdAt 的条目也要读进来");
        assert!(
            !agent.created_at.trim().is_empty(),
            "createdAt 应被补齐，不能留空串"
        );
        assert!(!agent.updated_at.trim().is_empty());
    }

    /// 读不通的文件不能被当成「过期文件」删掉——判断依据必须是磁盘上有什么，
    /// 不是「这次读到了什么」。用户手改坏一个逗号时，下一次无关保存不能把它抹掉。
    #[test]
    fn write_agents_dir_should_keep_unreadable_files() {
        let state = config_test_state();
        let broken_path = crate::app_layout_agent_file_path(&state.data_path, "broken");
        std::fs::create_dir_all(broken_path.parent().expect("agents dir"))
            .expect("create agents dir");
        std::fs::write(&broken_path, "{\"id\": \"broken\",").expect("写坏文件");

        let make_agent = |id: &str| AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        };

        // 一次与那个坏文件完全无关的保存
        crate::write_agents_dir(&state.data_path, &[make_agent("keep-me")]).expect("写盘");

        assert!(
            broken_path.exists(),
            "读不通的文件不能被当成过期文件删掉"
        );
        assert!(
            crate::app_layout_agent_file_path(&state.data_path, "keep-me").exists(),
            "正常人格要照常写入"
        );
    }

    /// 读失败（不是 JSON 坏，是根本读不出字符串）同样不能被当成过期文件删掉。
    #[test]
    fn write_agents_dir_should_keep_file_that_cannot_be_read() {
        let state = config_test_state();
        let unreadable = crate::app_layout_agent_file_path(&state.data_path, "unreadable");
        std::fs::create_dir_all(unreadable.parent().expect("agents dir"))
            .expect("create agents dir");
        // 非 UTF-8 字节：read_to_string 必然失败，和「JSON 坏」是两条不同分支。
        std::fs::write(&unreadable, [0xff, 0xfe, 0x00, 0x01]).expect("写非 UTF-8 文件");

        crate::write_agents_dir(&state.data_path, &[]).expect("写盘");

        assert!(
            unreadable.exists(),
            "读失败的文件必须保留，不能当成过期文件删掉"
        );
    }

    /// V9 遇到非对象条目要跳过，不能 panic——panic 不是 Err，迁移入口的兜底抓不到。
    #[test]
    fn migrate_v8_to_v9_should_skip_non_object_items_without_panic() {
        let state = config_test_state();
        write_agents_json(
            &state.data_path,
            "{\"agents\":[{\"id\":\"agent-a\"},\"b\",123,[1,2]]}",
        );
        let config = AppConfig::default();
        let context = crate::DataMigrationContext {
            state: &state,
            config: &config,
        };
        assert!(
            crate::migrate_v8_to_v9(&context),
            "对象条目应该被正常拆出去"
        );
        assert!(
            crate::app_layout_agent_file_path(&state.data_path, "agent-a").exists(),
            "合法条目必须落盘"
        );
        let read_back = crate::read_agents_dir_outcome(&state.data_path).expect("读回人格");
        assert!(read_back.iter().any(|agent| agent.id == "agent-a"));
    }

    /// 手写文件名与多条目文件都要清掉，规范名那份必须留着。
    #[test]
    fn write_agents_dir_should_clean_stale_and_duplicate_files() {
        let state = config_test_state();
        let make_agent = |id: &str| AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        };
        let keep = make_agent("keep-me");
        let serialized = serde_json::to_string(&keep).expect("序列化人格");
        let agents_dir = crate::app_layout_agents_dir(&state.data_path);

        crate::write_agents_dir(&state.data_path, &[keep.clone()]).expect("首次写盘");

        // 手写文件名，内容还是同一个 id：规范名那份已经写好，这份是重复副本。
        let handwritten = agents_dir.join("我的助手.json");
        std::fs::write(&handwritten, &serialized).expect("写手写文件名");
        // 一个文件装多条：读侧按文件名排序、后读胜出，留着会盖掉新副本。
        let multi = agents_dir.join("multi.json");
        std::fs::write(
            &multi,
            format!("{{\"agents\":[{serialized},{serialized}]}}"),
        )
        .expect("写多条目文件");

        crate::write_agents_dir(&state.data_path, &[keep.clone()]).expect("再写一次");

        assert!(
            crate::app_layout_agent_file_path(&state.data_path, "keep-me").exists(),
            "规范名那份必须保留"
        );
        assert!(!handwritten.exists(), "手写文件名那份应被清掉");
        assert!(!multi.exists(), "多条目文件应被清掉");

        let read_back = crate::read_agents_dir_outcome(&state.data_path).expect("读回人格");
        let same_id_count = read_back.iter().filter(|a| a.id == "keep-me").count();
        assert_eq!(same_id_count, 1, "同一个 id 不能出现两份");
    }

    /// V9 注入的 id 必须由内容派生：删掉目录重跑，拆出来的文件名要一模一样。
    #[test]
    fn migrate_v8_to_v9_should_be_idempotent_for_items_without_id() {
        let state = config_test_state();
        write_agents_json(&state.data_path, "{\"agents\":[{},{}]}");
        let config = AppConfig::default();
        let context = crate::DataMigrationContext {
            state: &state,
            config: &config,
        };
        let list_names = || {
            let dir = crate::app_layout_agents_dir(&state.data_path);
            let mut names = std::fs::read_dir(&dir)
                .expect("list agents dir")
                .filter_map(std::result::Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect::<Vec<_>>();
            names.sort();
            names
        };

        crate::migrate_v8_to_v9(&context);
        let first = list_names();
        assert_eq!(first.len(), 2, "两条缺 id 条目要各占一个文件");

        std::fs::remove_dir_all(crate::app_layout_agents_dir(&state.data_path))
            .expect("清空目录");
        crate::migrate_v8_to_v9(&context);
        assert_eq!(first, list_names(), "重跑必须拆出同一批文件名");
    }

    /// 单条目非对象文件要清掉；单条目里字段类型坏的条目要保留原始 JSON。
    ///
    /// 第二组专门钉外部目录的口径：那个目录只按「确实是外部智能体」删，其余一律保留。
    #[test]
    fn agent_file_is_expired_should_handle_single_item_edges() {
        let state = config_test_state();
        let agents_dir = crate::app_layout_agents_dir(&state.data_path);
        std::fs::create_dir_all(&agents_dir).expect("create agents dir");
        let keep_ids = std::collections::HashSet::<String>::new();

        // 顶层就是一个非对象值：不是人格，应判过期。
        let scalar = agents_dir.join("scalar.json");
        std::fs::write(&scalar, "123").expect("写标量文件");
        assert!(
            crate::agent_file_is_expired(&scalar, &keep_ids, false),
            "顶层非对象文件应被清掉"
        );
        assert!(
            !crate::agent_file_is_expired(&scalar, &keep_ids, true),
            "外部目录不按这条删：非对象文件不是外部智能体，交给人"
        );

        // 单条目、字段类型坏：原始 JSON 只在这里存在，必须保留。
        let broken_field = agents_dir.join("broken-field.json");
        std::fs::write(&broken_field, "{\"id\":\"b\",\"name\":123}").expect("写坏字段文件");
        assert!(
            !crate::agent_file_is_expired(&broken_field, &keep_ids, false),
            "字段类型坏的单条目文件必须保留"
        );

        // 多条目、里面有坏条目：同样必须保留。
        let multi_broken = agents_dir.join("multi-broken.json");
        std::fs::write(
            &multi_broken,
            "{\"agents\":[{\"id\":\"c\"},{\"name\":123}]}",
        )
        .expect("写多条目坏文件");
        assert!(
            !crate::agent_file_is_expired(&multi_broken, &keep_ids, false),
            "多条目文件里有坏条目时必须保留原始 JSON"
        );

        // 多条目、全部可解析：人格目录应清掉（活的人格会被写成单条目文件）。
        let multi_ok = agents_dir.join("multi-ok.json");
        std::fs::write(&multi_ok, "{\"agents\":[{\"id\":\"d\"},{\"id\":\"e\"}]}")
            .expect("写多条目文件");
        assert!(
            crate::agent_file_is_expired(&multi_ok, &keep_ids, false),
            "全部可解析的多条目文件应被清掉"
        );
        assert!(
            !crate::agent_file_is_expired(&multi_ok, &keep_ids, true),
            "外部目录里的一文件多条只可能是手写的，留着比删掉安全"
        );

        // 外部目录的核心口径：没有 external（backend 被清空会归一成 None）就不删。
        let no_external = agents_dir.join("no-external.json");
        std::fs::write(
            &no_external,
            "{\"id\":\"f\",\"name\":\"F\",\"systemPrompt\":\"p\"}",
        )
        .expect("写无 external 文件");
        assert!(
            crate::agent_file_is_expired(&no_external, &keep_ids, false),
            "人格目录口径：id 不在名单里就该清"
        );
        assert!(
            !crate::agent_file_is_expired(&no_external, &keep_ids, true),
            "外部目录口径：没有 external 的条目必须保留，不能当成过期删掉"
        );

        // 反过来也要成立：确实是外部智能体、id 又不在名单里，外部目录照样该清。
        let removed_external = agents_dir.join("removed-external.json");
        std::fs::write(
            &removed_external,
            "{\"id\":\"g\",\"name\":\"G\",\"systemPrompt\":\"\",\"external\":{\"backend\":\"acp\"}}",
        )
        .expect("写外部条目");
        assert!(
            crate::agent_file_is_expired(&removed_external, &keep_ids, true),
            "停用后的正常外部条目必须被清掉，否则文件永远删不掉"
        );
    }

    #[test]
    fn write_agents_dir_should_delete_files_of_removed_agents() {
        let state = config_test_state();
        let make_agent = |id: &str| AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "test".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        };
        let keep = make_agent("keep-me");
        let removed = make_agent("remove-me");

        crate::write_agents_dir(&state.data_path, &[keep.clone(), removed.clone()])
            .expect("首次写入两个人格");
        assert!(
            crate::app_layout_agent_file_path(&state.data_path, "remove-me").exists(),
            "两个人都该落盘"
        );

        crate::write_agents_dir(&state.data_path, &[keep.clone()]).expect("写入一个人格");
        assert!(
            crate::app_layout_agent_file_path(&state.data_path, "keep-me").exists(),
            "留下的人格必须还在"
        );
        assert!(
            !crate::app_layout_agent_file_path(&state.data_path, "remove-me").exists(),
            "删掉的人格文件必须一并删除，否则重启会复活"
        );

        let read_back = crate::read_agents_dir_outcome(&state.data_path).expect("读回人格");
        assert!(
            read_back.iter().any(|agent| agent.id == "keep-me"),
            "留下的人格必须读得回来"
        );
        assert!(
            !read_back.iter().any(|agent| agent.id == "remove-me"),
            "删掉的人格不能再被读回来"
        );
    }

    /// 机械验收：没有新数据时，旧单文件在不在，读取结果必须相同。
    #[test]
    fn agents_read_should_not_depend_on_legacy_single_file() {
        let state = config_test_state();
        let legacy = r#"{"agents":[{"id":"legacy-only","name":"旧单文件里的人格","systemPrompt":"p"}]}"#;
        // 只有旧单文件、没有目录：读出来必须等于纯内置，旧人格一条都不许进来。
        write_agents_json(&state.data_path, legacy);
        let with_legacy = crate::read_agents_dir_outcome(&state.data_path).expect("读取人格");
        assert!(
            !with_legacy.iter().any(|agent| agent.id == "legacy-only"),
            "旧单文件里的人格不该被读进来"
        );
        let ids_with_legacy = with_legacy
            .iter()
            .map(|agent| agent.id.clone())
            .collect::<Vec<_>>();

        // 删掉旧单文件：结果必须一字不差。
        std::fs::remove_file(crate::app_layout_agents_path(&state.data_path))
            .expect("删除旧单文件");
        let without_legacy = crate::read_agents_dir_outcome(&state.data_path).expect("读取人格");
        assert_eq!(
            without_legacy
                .iter()
                .map(|agent| agent.id.clone())
                .collect::<Vec<_>>(),
            ids_with_legacy,
            "旧单文件在不在，读取结果必须相同"
        );

        // 目录里有人格时，旧单文件同样不该被读进来。
        write_agent_file(
            &state.data_path,
            "dir-only",
            &agent_file_json("dir-only", "目录里的人格"),
        );
        write_agents_json(&state.data_path, legacy);
        let mixed = crate::read_agents_dir_outcome(&state.data_path).expect("读取人格");
        assert!(
            mixed.iter().any(|agent| agent.id == "dir-only"),
            "目录里的人格必须读到"
        );
        assert!(
            !mixed.iter().any(|agent| agent.id == "legacy-only"),
            "旧单文件里的人格不该被读进来"
        );
    }

    #[test]
    fn state_read_agents_cached_should_keep_other_agents_when_one_file_turns_corrupt() {
        let state = config_test_state();
        write_agent_file(
            &state.data_path,
            "agent-live",
            &agent_file_json("agent-live", "活着的自定义"),
        );
        write_agent_file(
            &state.data_path,
            "agent-keep",
            &agent_file_json("agent-keep", "旁边那条"),
        );
        let first = crate::state_read_agents_cached(&state).expect("首次读取人格");
        assert!(first.iter().any(|agent| agent.id == "agent-live"));

        // 把其中一个文件写成一堆解析不了的东西：只丢它自己，旁边那条照常。
        std::thread::sleep(std::time::Duration::from_millis(30));
        write_agent_file(&state.data_path, "agent-live", "{\"id\": \"agent-live\",");

        let second = crate::state_read_agents_cached(&state).expect("坏文件不应让读取失败");
        assert!(
            !second.iter().any(|agent| agent.id == "agent-live"),
            "坏掉的那个文件只能丢它自己"
        );
        assert!(
            second.iter().any(|agent| agent.id == "agent-keep"),
            "旁边的人格必须照常加载"
        );
        assert!(
            second.iter().any(|agent| agent.id == DEFAULT_AGENT_ID),
            "内置人格必须照常打底"
        );
        assert!(
            !agents_load_diagnostics(&state.data_path).is_empty(),
            "跳过坏文件要留下诊断"
        );
    }

    #[test]
    fn state_read_agents_cached_should_follow_deleted_file_instead_of_keeping_stale_cache() {
        let state = config_test_state();
        let file_path = write_agent_file(
            &state.data_path,
            "agent-stale",
            &agent_file_json("agent-stale", "要被删掉的"),
        );
        let first = crate::state_read_agents_cached(&state).expect("首次读取人格");
        assert!(first.iter().any(|agent| agent.id == "agent-stale"));

        // 删掉一个人格文件是正常状态（不是损坏），必须立刻反映到缓存，不能继续返回旧的。
        // 等一下再删：文件系统 mtime 精度有限，同一次时间片内删除可能让目录 mtime 看起来没变。
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::remove_file(&file_path).expect("删除人格文件");
        let second = crate::state_read_agents_cached(&state).expect("删除后读取人格");
        assert!(
            !second.iter().any(|agent| agent.id == "agent-stale"),
            "删掉人格文件后不应继续返回旧的自定义人格"
        );
        assert!(
            second.iter().any(|agent| agent.id == DEFAULT_AGENT_ID),
            "删掉人格文件后应回到纯内置人格"
        );
        assert!(
            agents_load_diagnostics(&state.data_path).is_empty(),
            "文件不存在不是损坏，不该留诊断：{:?}",
            agents_load_diagnostics(&state.data_path)
        );
    }

    /// 列出某数据根下的人格文件备份。
    fn agents_backup_files(data_path: &PathBuf) -> Vec<PathBuf> {
        let dir = app_layout_config_dir(data_path);
        let mut files = std::fs::read_dir(&dir)
            .map(|iter| {
                iter.filter_map(std::result::Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().starts_with("agents.json.corrupt-"))
                            .unwrap_or(false)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        files.sort();
        files
    }

    #[test]
    fn read_agents_shard_should_fill_every_missing_field() {
        // `{}` 作为一条人格：所有字段都缺，必须补齐成一条合法人格，而不是当坏条丢掉。
        let data_path = agents_test_data_path();
        write_agents_json(&data_path, "{\"agents\": [{}]}");
        let agents = read_agents_shard(&data_path).expect("读取人格");
        let agent = agents
            .iter()
            .find(|agent| agent.id.starts_with("agent-"))
            .expect("自动生成 id 的人格");
        assert!(!agent.name.trim().is_empty(), "名字要补齐");
        assert!(!agent.created_at.trim().is_empty(), "createdAt 要补齐");
        assert!(!agent.updated_at.trim().is_empty(), "updatedAt 要补齐");
        // systemPrompt 空串是合法状态（人格可以没有提示词），不编内容
        assert!(agent.system_prompt.is_empty());
        assert!(!agents_load_diagnostics(&data_path)
            .iter()
            .any(|item| item.contains("无法解析")));
    }

    #[test]
    fn agents_should_treat_missing_or_blank_external_as_built_in() {
        // 三种「不是外部智能体」的写法都不能让整条人格读不进来。
        // 走的是真实读取路径（分片目录 `config/agents/*.json`），不是迁移用的旧单文件。
        let data_path = agents_test_data_path();
        write_agent_file(
            &data_path,
            "agent-absent",
            "{\"id\": \"agent-absent\", \"name\": \"A\", \"systemPrompt\": \"p\"}",
        );
        write_agent_file(
            &data_path,
            "agent-null",
            "{\"id\": \"agent-null\", \"name\": \"B\", \"systemPrompt\": \"p\", \"external\": null}",
        );
        write_agent_file(
            &data_path,
            "agent-blank",
            "{\"id\": \"agent-blank\", \"name\": \"C\", \"systemPrompt\": \"p\", \"external\": {\"backend\": \"   \"}}",
        );
        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格目录");
        for id in ["agent-absent", "agent-null", "agent-blank"] {
            let agent = agents
                .iter()
                .find(|agent| agent.id == id)
                .unwrap_or_else(|| panic!("{id} 必须是能被读入的一条"));
            assert!(agent.external.is_none(), "{id} 应该被当成内置智能体");
        }
        assert!(
            !agents_load_diagnostics(&data_path)
                .iter()
                .any(|item| item.contains("跳过")),
            "这三种写法都不该被当成坏条：{:?}",
            agents_load_diagnostics(&data_path)
        );
    }

    #[test]
    fn agent_external_should_survive_read_write_round_trip() {
        // 人格编辑器走的就是「读 → 改 → 写回」：external 不能在任一环掉。
        let data_path = agents_test_data_path();
        write_agent_file(
            &data_path,
            "agent-external",
            "{\"id\": \"agent-external\", \"name\": \"外部智能体\", \"systemPrompt\": \"p\", \
             \"external\": {\"backend\": \"acp\", \"program\": \"gemini\", \"model\": \"gemini-2.5-pro\", \
             \"thinkingLevel\": \"high\"}}",
        );
        let first = crate::read_agents_dir_outcome(&data_path).expect("首次读取");
        let agent = first
            .iter()
            .find(|agent| agent.id == "agent-external")
            .expect("自定义人格必须在");
        let spec = agent.external.as_ref().expect("external 必须读进来");
        assert_eq!(spec.backend, "acp");
        assert_eq!(spec.program.as_deref(), Some("gemini"));
        assert_eq!(spec.model.as_deref(), Some("gemini-2.5-pro"));
        assert_eq!(spec.thinking_level.as_deref(), Some("high"));
        assert!(spec.cwd.is_none());

        crate::write_agents_dir(&data_path, &first).expect("写回人格");
        // 落盘文件里必须真有这个键：只验「再读一次还在」会被读取路径的兜底糊过去。
        // 写盘要把外部智能体分流到 `config/external_agents/`，所以这里读的是那份。
        let written = std::fs::read_to_string(app_layout_external_agent_file_path(
            &data_path,
            "agent-external",
        ))
        .expect("读回人格文件");
        assert!(
            !app_layout_agent_file_path(&data_path, "agent-external").exists(),
            "外部智能体不该留在 config/agents/ 里"
        );
        assert!(
            written.contains("\"external\""),
            "写回的人格文件里必须有 external：{written}"
        );
        assert!(
            written.contains("\"model\""),
            "写回的人格文件里必须带上 model：{written}"
        );
        assert!(
            written.contains("\"thinkingLevel\""),
            "写回的人格文件里必须带上 thinkingLevel：{written}"
        );

        let second = crate::read_agents_dir_outcome(&data_path).expect("再次读取");
        let agent = second
            .iter()
            .find(|agent| agent.id == "agent-external")
            .expect("写回后人格必须在");
        let spec = agent.external.as_ref().expect("写回后 external 不能丢");
        assert_eq!(spec.backend, "acp");
        assert_eq!(spec.program.as_deref(), Some("gemini"));
        assert_eq!(spec.model.as_deref(), Some("gemini-2.5-pro"));
        assert_eq!(spec.thinking_level.as_deref(), Some("high"));
        assert!(spec.cwd.is_none());
    }

    #[test]
    fn agent_external_should_appear_in_serialized_agent_json() {
        // 前端拿到的就是这份序列化输出：字段必须在，且内容完整。
        let agent: AgentProfile = serde_json::from_str(
            "{\"id\":\"a\",\"name\":\"A\",\"systemPrompt\":\"p\",\
             \"external\":{\"backend\":\"codex\",\"program\":\"codex.cmd\",\"cwd\":\"D:/work\",\
             \"model\":\"gpt-5-codex\",\"thinkingLevel\":\"medium\"}}",
        )
        .expect("parse agent");
        let value = serde_json::to_value(&agent).expect("serialize agent");
        let external = value
            .get("external")
            .expect("带外部智能体的人格，序列化输出里必须有 external");
        assert_eq!(external["backend"], "codex");
        assert_eq!(external["program"], "codex.cmd");
        assert_eq!(external["cwd"], "D:/work");
        assert_eq!(external["model"], "gpt-5-codex");
        assert_eq!(external["thinkingLevel"], "medium");

        // 没设 model / thinkingLevel 就不该写出这两个键：读盘的人靠「键在不在」
        // 判断是否覆盖外部智能体自己的默认，`null` 与「没写」的语义必须分得开。
        let without_overrides: AgentProfile = serde_json::from_str(
            "{\"id\":\"b\",\"name\":\"B\",\"systemPrompt\":\"p\",\
             \"external\":{\"backend\":\"codex\",\"program\":\"codex.cmd\"}}",
        )
        .expect("parse agent");
        let value = serde_json::to_value(&without_overrides).expect("serialize agent");
        let external = value.get("external").expect("external 必须在");
        assert!(
            external.get("model").is_none(),
            "model 为 None 时不该写出该键：{value}"
        );
        assert!(
            external.get("thinkingLevel").is_none(),
            "thinkingLevel 为 None 时不该写出该键：{value}"
        );
    }

    #[test]
    fn agent_without_external_should_not_serialize_that_key() {
        // 老文件一个字节不用改：内置人格的序列化输出里不该出现 external。
        let agent: AgentProfile =
            serde_json::from_str("{\"id\":\"a\",\"name\":\"A\",\"systemPrompt\":\"p\"}")
                .expect("parse agent");
        let value = serde_json::to_value(&agent).expect("serialize agent");
        assert!(
            value.get("external").is_none(),
            "内置人格不该写出 external 键：{value}"
        );
    }

    /// 目录里还剩几个 json 文件（目录不存在算 0）。
    fn json_file_count(dir: &PathBuf) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
            .count()
    }

    /// 测试用假程序：绝对路径 + 真实存在的文件，`resolve_program_path` 对显式路径判存在。
    fn fake_external_cli(name: &str) -> String {
        let path = std::env::temp_dir().join(format!("eca-fake-cli-{}-{name}.exe", Uuid::new_v4()));
        std::fs::write(&path, b"fake cli").expect("write fake cli");
        path.to_string_lossy().to_string()
    }

    /// 直接读盘，不读缓存：这里要断言的是「盘上留下了什么」。
    fn agents_by_program(state: &AppState, program: &str) -> Vec<AgentProfile> {
        crate::read_agents_dir_outcome(&state.data_path)
            .expect("读取人格")
            .into_iter()
            .filter(|agent| {
                agent.external.as_ref().and_then(|spec| spec.program.as_deref()) == Some(program)
            })
            .collect()
    }

    #[test]
    fn enabling_the_same_external_cli_twice_keeps_one_agent() {
        let state = config_test_state();
        let program = fake_external_cli("acp");
        let first_outcome = crate::set_external_agent_enabled_inner(
            &state,
            "acp",
            &program,
            "外部 A",
            Some("m-1"),
            Some("high"),
            true,
        )
        .expect("首次启用");
        crate::set_external_agent_enabled_inner(
            &state,
            "acp",
            &program,
            "外部 A",
            Some("m-2"),
            Some("low"),
            true,
        )
        .expect("再次启用");
        let agents = agents_by_program(&state, &program);
        assert_eq!(agents.len(), 1, "同一个 backend+program 只能有一份");
        assert_eq!(
            first_outcome.agent_id.as_deref(),
            Some(agents[0].id.as_str()),
            "启用回执要带回新建的智能体 id，前端立刻改模型才有目标"
        );
        // 已经存在时只更新 model 与思考档位；名字属于用户的编辑成果，不被覆盖。
        assert_eq!(
            agents[0]
                .external
                .as_ref()
                .and_then(|spec| spec.model.as_deref()),
            Some("m-2")
        );
        assert_eq!(
            agents[0]
                .external
                .as_ref()
                .and_then(|spec| spec.thinking_level.as_deref()),
            Some("low")
        );
        assert_eq!(agents[0].name, "外部 A");
    }

    #[test]
    fn discovered_models_should_land_in_the_agent_config() {
        // 清单存进配置文件：会话输入区直接读它渲染，不必每次开会话都起一次外部智能体。
        let state = config_test_state();
        let program = fake_external_cli("acp");
        crate::set_external_agent_enabled_inner(&state, "acp", &program, "外部 M", None, None, true)
            .expect("启用");

        let models = vec![
            crate::DiscoveredModel {
                id: "prov/m1".to_string(),
                label: "Prov / M1".to_string(),
                is_default: true,
                thinking_levels: Vec::new(),
            },
            crate::DiscoveredModel {
                id: "prov/m2".to_string(),
                label: "Prov / M2".to_string(),
                is_default: false,
                thinking_levels: Vec::new(),
            },
        ];
        crate::write_external_agent_models(&state, "acp", &program, &models).expect("写回清单");

        let agents = agents_by_program(&state, &program);
        assert_eq!(agents.len(), 1);
        let stored = agents[0]
            .external
            .as_ref()
            .expect("外部智能体有 external")
            .models
            .clone();
        assert_eq!(stored.len(), 2, "两条清单都要落盘");
        assert_eq!(stored[0].id, "prov/m1");
        assert!(stored[0].is_default, "默认项要保留标记");
        assert_eq!(stored[1].label, "Prov / M2");
    }

    #[test]
    fn enabling_external_agent_should_land_in_external_agents_dir() {
        // 外部智能体不能和内置/自定义人格住一个文件夹。
        let state = config_test_state();
        let program = fake_external_cli("codex");
        crate::set_external_agent_enabled_inner(
            &state, "codex", &program, "外部 B", None, None, true,
        )
        .expect("启用");
        let agent_id = agents_by_program(&state, &program)
            .first()
            .expect("启用后必须有一条")
            .id
            .clone();
        assert!(
            app_layout_external_agent_file_path(&state.data_path, &agent_id).is_file(),
            "外部智能体的文件必须在 config/external_agents/ 下"
        );
        assert!(
            !app_layout_agent_file_path(&state.data_path, &agent_id).exists(),
            "外部智能体不该出现在 config/agents/ 下"
        );
        // 启用会顺带把内置人格落盘（首次保存），记下此刻人格目录的文件数：
        // 停用只该动外部目录，人格目录的数不能变。
        let agents_dir_after_enable = json_file_count(&app_layout_agents_dir(&state.data_path));

        crate::set_external_agent_enabled_inner(
            &state, "codex", &program, "外部 B", None, None, false,
        )
        .expect("停用");
        assert!(
            !app_layout_external_agent_file_path(&state.data_path, &agent_id).exists(),
            "停用后 config/external_agents/ 不能留残留"
        );
        assert!(
            !app_layout_agent_file_path(&state.data_path, &agent_id).exists(),
            "停用后 config/agents/ 也不能留残留"
        );
        assert!(
            json_file_count(&app_layout_external_agents_dir(&state.data_path)) == 0,
            "停用后外部智能体目录里不该还剩任何 json"
        );
        assert_eq!(
            json_file_count(&app_layout_agents_dir(&state.data_path)),
            agents_dir_after_enable,
            "停用只该动外部目录，人格目录的文件数必须不变"
        );
    }

    #[test]
    fn read_agents_should_merge_built_in_custom_and_external() {
        // 存储分家、视图合一：三类人格要在同一次读取里都看到。
        let data_path = agents_test_data_path();
        write_agent_file(&data_path, "custom-plain", &agent_file_json("custom-plain", "自定义"));
        let external_path = app_layout_external_agent_file_path(&data_path, "agent-ext");
        std::fs::create_dir_all(external_path.parent().expect("external dir"))
            .expect("create external dir");
        std::fs::write(
            &external_path,
            "{\"id\":\"agent-ext\",\"name\":\"外部\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"acp\",\"program\":\"gemini\"}}",
        )
        .expect("写外部智能体");

        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格");
        assert!(
            agents.iter().any(|agent| agent.external.is_none() && agent.id == "custom-plain"),
            "自定义人格要从 config/agents/ 读到"
        );
        let external = agents
            .iter()
            .find(|agent| agent.id == "agent-ext")
            .expect("外部智能体要从 config/external_agents/ 读到");
        assert_eq!(
            external.external.as_ref().map(|spec| spec.backend.as_str()),
            Some("acp")
        );
        assert!(
            agents.iter().any(|agent| agent.id == "default-agent"),
            "内置人格必须仍然在名单里：{:?}",
            agents.iter().map(|agent| agent.id.as_str()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn external_agent_spec_should_reach_the_frontend() {
        // 界面靠 `external` 认「这是外部智能体」：序列化时丢了它，前端永远认不出来，
        // 表现就是外部会话照旧摆着内部模型选择器。
        let data_path = agents_test_data_path();
        let external_path = app_layout_external_agent_file_path(&data_path, "agent-ext");
        std::fs::create_dir_all(external_path.parent().expect("external dir"))
            .expect("create external dir");
        std::fs::write(
            &external_path,
            "{\"id\":\"agent-ext\",\"name\":\"外部\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"qoder\",\"program\":\"qodercli\",\"model\":\"q/claude\"}}",
        )
        .expect("写外部智能体");

        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格");
        let external = agents
            .iter()
            .find(|agent| agent.id == "agent-ext")
            .expect("外部智能体");
        let value = serde_json::to_value(external).expect("序列化人格");
        let spec = value.get("external").unwrap_or(&serde_json::Value::Null);
        assert_eq!(
            spec.get("backend").and_then(serde_json::Value::as_str),
            Some("qoder"),
            "external.backend 必须到前端：{value}"
        );
        assert_eq!(
            spec.get("program").and_then(serde_json::Value::as_str),
            Some("qodercli"),
            "external.program 必须到前端：{value}"
        );
    }

    #[test]
    fn external_agents_dir_should_survive_broken_and_foreign_files() {
        // 外部目录里放脏东西：坏 JSON、一条根本不是外部智能体的条目、一条 backend 被写空的
        // 条目（`normalize_agent` 会把它归一成 external=None）。三种都只跳过各自那一条，
        // 不能带走同一目录里正常的那些。
        let data_path = agents_test_data_path();
        let dir = app_layout_external_agents_dir(&data_path);
        std::fs::create_dir_all(&dir).expect("create external dir");
        let broken = dir.join("broken.json");
        std::fs::write(&broken, "{ 这不是 JSON").expect("写坏文件");
        let foreign = dir.join("foreign.json");
        std::fs::write(
            &foreign,
            "{\"id\":\"agent-foreign\",\"name\":\"放错地方的内置人格\",\"systemPrompt\":\"p\"}",
        )
        .expect("写放错的条目");
        let blank_backend = dir.join("blank-backend.json");
        std::fs::write(
            &blank_backend,
            "{\"id\":\"agent-blank-backend\",\"name\":\"backend 被写空\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"   \"}}",
        )
        .expect("写 backend 为空的条目");
        std::fs::write(
            dir.join("agent-good.json"),
            "{\"id\":\"agent-good\",\"name\":\"外部\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"acp\"}}",
        )
        .expect("写正常条目");

        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格");
        assert!(
            agents.iter().any(|agent| agent.id == "agent-good"),
            "坏文件与放错的条目都不能带走正常的外部智能体"
        );
        assert!(
            !agents.iter().any(|agent| agent.id == "agent-foreign"),
            "外部目录里没有 external 的条目必须被跳过"
        );
        let diagnostics = agents_load_diagnostics(&data_path);
        assert!(
            diagnostics.iter().any(|item| item.contains("broken.json")),
            "坏文件要记一条诊断：{diagnostics:?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|item| item.contains("foreign.json") && item.contains("外部智能体")),
            "放错的条目要记一条诊断：{diagnostics:?}"
        );

        // 读侧跳过之后紧接着写一轮：这三个文件都读不出来或不像外部智能体，id 自然不在
        // keep_ids 里。若清理按「id 不在名单里」判死，用户手改坏一个字段就换来一次静默删除。
        crate::write_agents_dir(&data_path, &agents).expect("写一轮");
        assert!(broken.is_file(), "解析不了的文件不能被写盘顺手删掉");
        assert!(foreign.is_file(), "不带 external 的条目不能被写盘顺手删掉");
        assert!(
            blank_backend.is_file(),
            "backend 被写空（external 归一成 None）的条目不能被写盘顺手删掉"
        );
        assert!(
            dir.join("agent-good.json").is_file(),
            "正常的外部智能体写盘后仍在"
        );
        // 人格目录里也不该冒出它：外部智能体只在外部目录。
        assert!(!app_layout_agent_file_path(&data_path, "agent-good").exists());
    }

    #[test]
    fn external_agents_dir_write_failure_should_keep_legacy_file_in_agents_dir() {
        // 顺序必须「先写外部目录、后写人格目录」：人格目录那趟会顺手清掉遗留的 external 文件，
        // 若它先跑，外部目录写失败时那份人格已经被删了，只剩内存缓存撑到重启。
        let data_path = agents_test_data_path();
        let legacy = write_agent_file(
            &data_path,
            "agent-legacy-external",
            "{\"id\":\"agent-legacy-external\",\"name\":\"旧位置\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"codex\"}}",
        );
        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格");
        assert!(agents.iter().any(|agent| agent.id == "agent-legacy-external"));

        // 用一个同名文件占住外部目录路径：`create_dir_all` 必失败，效果同「目录不可写」。
        let external_dir = app_layout_external_agents_dir(&data_path);
        std::fs::create_dir_all(external_dir.parent().expect("config dir")).expect("create config");
        std::fs::write(&external_dir, b"not a directory").expect("占住外部目录路径");

        crate::write_agents_dir(&data_path, &agents).expect_err("外部目录写不进去必须报错");
        assert!(
            legacy.is_file(),
            "外部目录写失败时，人格目录里那份遗留件必须原样留着"
        );
    }

    #[test]
    fn agent_with_external_in_agents_dir_should_move_to_external_on_write() {
        // 历史数据或手改可能把外部智能体写在 config/agents/ 里：读到照收，写盘时自愈，
        // 把它挪到外部目录，不留两份。
        let data_path = agents_test_data_path();
        write_agent_file(
            &data_path,
            "agent-legacy-external",
            "{\"id\":\"agent-legacy-external\",\"name\":\"旧位置\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"codex\"}}",
        );
        let agents = crate::read_agents_dir_outcome(&data_path).expect("读取人格");
        assert!(
            agents.iter().any(|agent| agent.id == "agent-legacy-external"),
            "写在人格目录里的外部条目也要读得到"
        );

        crate::write_agents_dir(&data_path, &agents).expect("写回");
        assert!(
            app_layout_external_agent_file_path(&data_path, "agent-legacy-external").is_file(),
            "写盘时要把它挪到外部智能体目录"
        );
        assert!(
            !app_layout_agent_file_path(&data_path, "agent-legacy-external").exists(),
            "人格目录里那份要被清掉，不能留两份"
        );
    }

    #[test]
    fn agents_cache_should_follow_external_agent_dir_changes() {
        // 外部智能体的启停不改人格目录的 mtime；缓存时间戳只看人格目录的话，
        // 盘上变了缓存也不失效，界面上点了开关没反应。
        let state = config_test_state();
        // 先放一份自定义人格：让 config/agents/ 真的存在、mtime 有值。目录不存在时
        // 时间戳是 None，缓存永不命中，这条用例会变成假绿。
        write_agent_file(
            &state.data_path,
            "agent-plain",
            &agent_file_json("agent-plain", "自定义"),
        );
        let before = crate::state_read_agents_cached(&state).expect("首次读取");
        assert!(!before.iter().any(|agent| agent.id == "agent-ext-cache"));
        // mtime 精度有限，等一帧再改盘，否则「变了」可能看不出来。
        std::thread::sleep(std::time::Duration::from_millis(30));

        let path = app_layout_external_agent_file_path(&state.data_path, "agent-ext-cache");
        std::fs::create_dir_all(path.parent().expect("external dir")).expect("create dir");
        std::fs::write(
            &path,
            "{\"id\":\"agent-ext-cache\",\"name\":\"外部\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"acp\"}}",
        )
        .expect("写外部智能体");

        let after = crate::state_read_agents_cached(&state).expect("再次读取");
        assert!(
            after.iter().any(|agent| agent.id == "agent-ext-cache"),
            "外部目录变了，人格缓存必须失效"
        );
    }

    #[test]
    fn disabling_then_enabling_external_agent_rebuilds_it() {
        let state = config_test_state();
        let program = fake_external_cli("codex");
        crate::set_external_agent_enabled_inner(&state, "codex", &program, "外部 B", None, None, true)
            .expect("启用");
        let first = agents_by_program(&state, &program);
        assert_eq!(first.len(), 1);
        let first_file = app_layout_external_agent_file_path(&state.data_path, &first[0].id);
        assert!(first_file.is_file(), "启用后人格文件必须在盘上");
        assert!(
            !app_layout_agent_file_path(&state.data_path, &first[0].id).exists(),
            "外部智能体的文件不该落在 config/agents/ 下"
        );

        crate::set_external_agent_enabled_inner(&state, "codex", &program, "外部 B", None, None, false)
            .expect("停用");
        assert!(
            agents_by_program(&state, &program).is_empty(),
            "停用后不该再有这份人格"
        );
        assert!(!first_file.is_file(), "停用要把人格文件一起删掉");
        // 再停一次也成功（幂等）。
        crate::set_external_agent_enabled_inner(&state, "codex", &program, "外部 B", None, None, false)
            .expect("重复停用幂等");

        crate::set_external_agent_enabled_inner(&state, "codex", &program, "外部 B", None, None, true)
            .expect("重建");
        let rebuilt = agents_by_program(&state, &program);
        assert_eq!(rebuilt.len(), 1, "重建后仍然只有一份");
        assert_eq!(rebuilt[0].name, "外部 B");
    }

    #[test]
    fn disabling_external_agent_in_use_is_allowed() {
        let state = config_test_state();
        let program = fake_external_cli("claude");
        crate::set_external_agent_enabled_inner(&state, "claude", &program, "外部 C", None, None, true)
            .expect("启用");
        let agent = agents_by_program(&state, &program).remove(0);
        let file_path = app_layout_external_agent_file_path(&state.data_path, &agent.id);
        assert!(file_path.is_file());

        let mut conversation = build_test_conversation("conv-uses-external", "用到外部智能体");
        conversation.agent_id = agent.id.clone();
        state_write_conversation_cached(&state, &conversation).expect("写会话");

        // 会话引用不再挡停用：会话端会自己显示「接管人不可用」并给出换人入口，
        // 拦住只会让会话删不掉、智能体也永远停不掉。
        crate::set_external_agent_enabled_inner(
            &state, "claude", &program, "外部 C", None, None, false,
        )
        .expect("有会话引用也要能停用");
        assert!(!file_path.is_file(), "停用后人格文件应当一起删掉");
        assert!(
            agents_by_program(&state, &program).is_empty(),
            "停用后不该再有这份人格"
        );
    }

    #[test]
    fn migration_backup_should_cover_both_agent_dirs() {
        // 只备人格目录的话，迁移失败按备份回滚时外部智能体会全没。
        let state = config_test_state();
        write_agent_file(
            &state.data_path,
            "agent-plain",
            &agent_file_json("agent-plain", "自定义"),
        );
        let external_path = app_layout_external_agent_file_path(&state.data_path, "agent-ext");
        std::fs::create_dir_all(external_path.parent().expect("external dir"))
            .expect("create external dir");
        std::fs::write(
            &external_path,
            "{\"id\":\"agent-ext\",\"name\":\"外部\",\"systemPrompt\":\"\",\
             \"external\":{\"backend\":\"acp\"}}",
        )
        .expect("写外部智能体");

        let backup_dir = std::env::temp_dir().join(format!("eca-backup-{}", Uuid::new_v4()));
        crate::backup_agent_dirs(&state, &backup_dir).expect("备份两个目录");
        let backup_root = backup_dir.join("layout").join("config");
        assert!(
            backup_root.join("agents").join("agent-plain.json").is_file(),
            "人格目录要被备份"
        );
        assert!(
            backup_root
                .join("external_agents")
                .join("agent-ext.json")
                .is_file(),
            "外部智能体目录也要被备份"
        );
    }

    #[test]
    fn enabling_should_match_hand_written_agent_with_path_and_other_case() {
        // 手写的人格常把 program 存成完整路径、backend 大小写也不固定；扫描给的却是裸
        // 文件名、小写 backend。两套口径必须认成同一条，否则开关一开就多出一份重复人格。
        let state = config_test_state();
        let program_path = fake_external_cli("codex");
        let program_name = std::path::Path::new(&program_path)
            .file_name()
            .expect("假程序有文件名")
            .to_string_lossy()
            .to_string();
        let hand_written: AgentProfile = serde_json::from_value(serde_json::json!({
            "id": "agent-hand-written",
            "name": "手写的 Codex",
            "systemPrompt": "",
            "external": { "backend": "CODEX", "program": program_name },
        }))
        .expect("构造手写人格");
        crate::write_agents_dir(&state.data_path, &[hand_written]).expect("写盘");

        // 启用时传的是解析后的绝对路径（扫描就是这么给的），人格里存的是裸文件名。
        crate::set_external_agent_enabled_inner(
            &state,
            "codex",
            &program_path,
            "扫描给的 Codex",
            Some("m-match"),
            Some("high"),
            true,
        )
        .expect("启用应当命中手写那条");

        let agents = crate::read_agents_dir_outcome(&state.data_path).expect("读取人格");
        let externals: Vec<&AgentProfile> = agents
            .iter()
            .filter(|agent| {
                agent
                    .external
                    .as_ref()
                    .is_some_and(|spec| spec.backend.eq_ignore_ascii_case("codex"))
            })
            .collect();
        assert_eq!(externals.len(), 1, "同一个外部智能体不该被认成两条");
        assert_eq!(externals[0].id, "agent-hand-written", "命中的必须是原来那份");
        assert_eq!(externals[0].name, "手写的 Codex", "名字是用户的编辑成果，不能被覆盖");
        // 命中后要把 program 换成这次传入的那个：同一个外部智能体装两份时，不换就一直拉起旧的。
        assert_eq!(
            externals[0]
                .external
                .as_ref()
                .and_then(|spec| spec.program.as_deref()),
            Some(program_path.as_str()),
            "命中后 program 必须回写成本次传入的路径"
        );
        assert_eq!(
            externals[0]
                .external
                .as_ref()
                .and_then(|spec| spec.model.as_deref()),
            Some("m-match")
        );
    }

    #[test]
    fn enabling_unknown_external_cli_is_reported_as_not_found() {
        let state = config_test_state();
        let err = crate::set_external_agent_enabled_inner(
            &state,
            "acp",
            "p-ai-no-such-cli-8f21",
            "外部 D",
            None,
            None,
            true,
        )
        .expect_err("找不到外部智能体必须报错");
        assert!(
            matches!(err, crate::ExternalAgentToggleError::CliNotFound { .. }),
            "实际 {err:?}"
        );
        assert!(agents_by_program(&state, "p-ai-no-such-cli-8f21").is_empty());
    }

    #[test]
    fn merge_should_keep_built_in_text_when_file_overrides_with_empty_fields() {
        let data_path = agents_test_data_path();
        // 语法完全合法，只是把名字与提示词写成空串：不该把内置人格的作用清空。
        write_agents_json(
            &data_path,
            &format!("{{\"agents\": [{{\"id\": \"{DEFAULT_AGENT_ID}\", \"name\": \"\", \"systemPrompt\": \"\"}}]}}"),
        );
        let agents = read_agents_shard(&data_path).expect("读取人格");
        let built_in = built_in_agents();
        let default = built_in
            .iter()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("built-in pai");
        let pai = agents
            .iter()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("内置 Pai 必须在");
        assert_eq!(pai.name, default.name, "空名字要用代码默认值兜底");
        assert_eq!(
            pai.system_prompt, default.system_prompt,
            "空提示词要用代码默认值兜底"
        );
    }

    #[test]
    fn state_read_agents_cached_should_recover_after_file_fixed() {
        let state = config_test_state();
        let file_path = write_agent_file(
            &state.data_path,
            "agent-live",
            &agent_file_json("agent-live", "旧的"),
        );
        let first = crate::state_read_agents_cached(&state).expect("首次读取");
        assert!(first.iter().any(|agent| agent.id == "agent-live"));

        // 改坏：这个文件丢掉，读仍然成功
        std::thread::sleep(std::time::Duration::from_millis(30));
        write_agent_file(&state.data_path, "agent-live", "{\"id\": \"agent-live\",");
        let during = crate::state_read_agents_cached(&state).expect("坏文件期间读取");
        assert!(
            !during.iter().any(|agent| agent.id == "agent-live"),
            "坏掉的文件必须被跳过"
        );

        // 修好：mtime 变了就必须读到新内容，不能一直停在旧缓存
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&file_path, agent_file_json("agent-live", "新的")).expect("写回人格文件");
        let after = crate::state_read_agents_cached(&state).expect("修好后读取");
        let live = after
            .iter()
            .find(|agent| agent.id == "agent-live")
            .expect("修好后必须能读到");
        assert_eq!(live.name, "新的", "修好后必须换成磁盘上的新内容");
        assert!(
            agents_load_diagnostics(&state.data_path).is_empty(),
            "修好之后不该再留诊断"
        );
    }

        #[test]
    fn app_data_migration_should_advance_version_even_when_agents_file_is_corrupt() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES,
        )
        .expect("set migration version");
        // 人格文件坏到读不出来：迁移不许因此失败，只跳过这一档、照常推进版本。
        let original = "{
  \"agents\": [ oops
}
";
        write_agents_json(&state.data_path, original);

        let config = AppConfig::default();
        run_app_data_migrations_with_state(&state, &config);

        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_CURRENT_VERSION,
            "坏数据不许把用户卡在旧版本上，版本必须推进到当前"
        );
        assert_eq!(
            std::fs::read_to_string(app_layout_agents_path(&state.data_path)).expect("读人格文件"),
            original,
            "跳过时不许改写旧人格文件"
        );
    }


    /// 只有旧的 `config.toml`：`requestFormat = "grok"` 在内存里改写成 `xai` 后落成 JSON 多文件。
    /// 版本推进到 11，旧 TOML 留在原地不删不改，第二次启动不再进入这一档。
    #[test]
    fn v11_should_write_json_files_and_leave_legacy_toml() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let legacy_path = state.config_path.with_file_name("config.toml");
        let legacy_text = "hotkey = \"Alt+·\"\n\n[[apiProviders]]\nid = \"p1\"\nname = \"旧供应商\"\nrequestFormat = \"grok\"\nbaseUrl = \"https://example.com/v1\"\n\n[[apiProviders.models]]\nid = \"m1\"\nmodel = \"grok-4\"\n";
        std::fs::write(&legacy_path, legacy_text).expect("写旧配置");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
            "版本必须推进到 12"
        );

        let provider_path = state
            .config_path
            .with_file_name("providers")
            .join("p1.json");
        let migrated = std::fs::read_to_string(&provider_path).expect("读供应商文件");
        assert!(
            migrated.contains("\"requestFormat\": \"xai\""),
            "grok 请求格式必须改写：\n{migrated}"
        );
        assert!(
            migrated.contains("\"loginProvider\": \"grok\""),
            "必须补上 loginProvider：\n{migrated}"
        );
        assert_eq!(
            std::fs::read_to_string(&legacy_path).expect("读旧 TOML"),
            legacy_text,
            "旧 TOML 留在原地：一个字节都不许改、不许删、不许改名"
        );
        let backups = std::fs::read_dir(state.config_path.parent().expect("config parent"))
            .expect("读配置目录")
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("app_config.toml.bak-"))
            .collect::<Vec<_>>();
        assert!(
            backups.is_empty(),
            "迁移不备份旧数据，也不制造 .bak 文件：{backups:?}"
        );

        // 第二次启动：版本已到 12，这一步不再进入，磁盘一个字节不动。
        let before = std::fs::read_to_string(&provider_path).expect("读供应商文件");
        assert!(!run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            std::fs::read_to_string(&provider_path).expect("再读供应商文件"),
            before,
            "第二次启动不许再改配置"
        );
    }

    /// grok 逐行改写必须保住原行尾：CRLF 文件改写完仍是全 CRLF。
    /// 用 `lines()` + `join("\n")` 会把整份文件归一成 LF——只该动两行，却重写了每一行。
    #[test]
    fn grok_rewrite_should_preserve_crlf_line_endings() {
        let content = "hotkey = \"Alt+·\"\r\n\r\n[[apiProviders]]\r\nid = \"p1\"\r\nrequestFormat = \"grok\"\r\nbaseUrl = \"https://example.com/v1\"\r\n";
        let migrated = crate::migration_v11_rewrite_grok_lines(content);

        assert!(
            migrated.contains("requestFormat = \"xai\"\r\nloginProvider = \"grok\"\r\n"),
            "两行都要用 CRLF：{migrated:?}"
        );
        assert!(
            !migrated.replace("\r\n", "").contains('\n'),
            "不许出现裸 LF（行尾被归一）：{migrated:?}"
        );
        assert_eq!(
            migrated.matches("\r\n").count(),
            content.matches("\r\n").count() + 1,
            "只新增一行：{migrated:?}"
        );
        assert!(
            migrated.starts_with("hotkey = \"Alt+·\"\r\n"),
            "未命中的行连行尾一起原样保留：{migrated:?}"
        );
    }

    /// 文件末尾没有换行时：新行插在它后面，文件仍然不以换行结束。
    #[test]
    fn grok_rewrite_should_keep_missing_final_newline() {
        let migrated = crate::migration_v11_rewrite_grok_lines("requestFormat = \"grok\"");
        assert_eq!(
            migrated, "requestFormat = \"xai\"\nloginProvider = \"grok\"",
            "末尾不许凭空补换行"
        );

        let migrated_lf = crate::migration_v11_rewrite_grok_lines("requestFormat = \"grok\"\n");
        assert_eq!(
            migrated_lf, "requestFormat = \"xai\"\nloginProvider = \"grok\"\n",
            "原本有换行才补换行"
        );
    }

    /// 迁移内的原子写：替换失败时返回错误，且不留下临时文件（半截配置比没搬更糟）。
    #[test]
    fn migration_atomic_write_should_clean_tmp_on_failure() {
        let dir = std::env::temp_dir().join(format!(
            "pai-mig-atomic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let target = dir.join("app_config.toml");
        // 用目录占住目标路径：rename 到目录必失败，且不受文件占用这类瞬时状态影响。
        std::fs::create_dir_all(&target).expect("用目录占住目标");

        let err = crate::migration_write_bytes_atomic(&target, b"hotkey = \"Ctrl+K\"\n")
            .expect_err("目标被目录占住时必须失败");
        assert!(err.contains("替换目标文件失败"), "错误要说清是替换失败：{err}");

        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".mig.tmp"))
            .collect();
        assert!(leftovers.is_empty(), "失败后不许留临时文件：{leftovers:?}");
    }

    /// 配置 JSON 化：单份 TOML → `app_config.json` + `providers/` + `remote_contacts/`，
    /// 并把存量里的模型 id 引用改写成语义等价的三段式端点 id。
    #[test]
    fn config_json_should_convert_toml_into_provider_files_and_rewrite_refs() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let toml_text = r#"hotkey = "Alt+·"
expertApiConfigId = "p1::m1"
visionApiConfigId = "p1::m1"
toolReviewApiConfigId = "gone::nope"

[[apiProviders]]
id = "p1"
name = "P1"
requestFormat = "openai"
baseUrl = "https://example.com/v1"
apiKeys = ["k1", "k2"]

[[apiProviders.models]]
id = "m1"
model = "grok-4"
enableImage = true
reasoningEffort = "high"

[[apiProviders.models]]
id = "m2"
model = "grok-5"

[[imageProviders]]
id = "ip"
name = "IP"
providerType = "comfyui"
baseUrl = "https://image.example.com/v1"

[[imageProviders.models]]
id = "im1"
name = "comfy-flow"
model = ""

[[searchEngines]]
id = "tavily"
apiKeys = ["tvly-key"]

[[remoteImChannels]]
id = "ch1"
name = "飞书群"
platform = "feishu"
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写旧 TOML");

        // 人格分片里的引用也要一起改写。
        let agents_dir = app_layout_agents_dir(&state.data_path);
        std::fs::create_dir_all(&agents_dir).expect("create agents dir");
        std::fs::write(
            agents_dir.join("a.json"),
            r#"{"id":"a","name":"A","systemPrompt":"p","apiConfigIds":["p1::m1"],"apiConfigId":"p1::m2"}"#,
        )
        .expect("write agent file");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES
        );

        let providers = state.config_path.with_file_name("providers");
        assert!(providers.join("p1.json").is_file(), "对话供应商要各自成文件");
        assert!(providers.join("ip.json").is_file(), "图像供应商要各自成文件");
        assert!(providers.join("tavily.json").is_file(), "搜索引擎要各自成文件");
        assert!(
            state
                .config_path
                .with_file_name("remote_contacts")
                .join("ch1.json")
                .is_file(),
            "远程联系人要各自成文件"
        );
        assert!(
            state.config_path.with_file_name("app_config.toml").exists(),
            "旧 TOML 留在原地，迁移不删不改"
        );
        assert!(
            !std::fs::read_dir(state.config_path.parent().expect("config parent"))
                .expect("read config dir")
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .any(|name| name.starts_with("app_config.toml.bak-")),
            "迁移不备份旧数据"
        );

        // 读回逐字段等价：供应商 / 模型 / 联系人都在，内容不变。
        let config = read_config(&state.config_path).expect("读迁移后的配置");
        assert_eq!(config.api_providers.len(), 1);
        let provider = &config.api_providers[0];
        assert_eq!(provider.id, "p1");
        assert_eq!(provider.base_url, "https://example.com/v1");
        assert_eq!(provider.api_keys, vec!["k1".to_string(), "k2".to_string()]);
        assert_eq!(provider.models.len(), 2, "两个模型都要在");
        assert_eq!(
            provider
                .models
                .iter()
                .find(|model| model.model == "grok-4")
                .expect("grok-4 模型")
                .reasoning_efforts,
            vec![
                "none".to_string(),
                "low".to_string(),
                "medium".to_string(),
                "high".to_string(),
                "xhigh".to_string(),
                "max".to_string(),
            ],
            "模型还在；思考等级读回时按协议派生全量档位"
        );
        assert_eq!(config.image_providers.len(), 1);
        assert_eq!(config.image_providers[0].models.len(), 1);
        assert_eq!(config.image_providers[0].models[0].name, "comfy-flow");
        assert_eq!(
            config.image_providers[0].models[0].model, "",
            "空模型名（ComfyUI 工作流）必须原样保留，它是语义不是缺值"
        );
        assert!(
            config
                .search_engines
                .iter()
                .any(|engine| engine.id == "tavily" && engine.api_keys == vec!["tvly-key".to_string()]),
            "搜索引擎的密钥要逐字段保留"
        );
        assert_eq!(config.remote_im_channels.len(), 1);

        // 引用改写：旧 id → 三段式端点；指向已删除模型的引用原样留着。
        assert_eq!(config.expert_api_config_id, "p1::grok-4::high");
        assert_eq!(config.vision_api_config_id.as_deref(), Some("p1::grok-4::high"));
        assert_eq!(
            config.tool_review_api_config_id.as_deref(),
            Some("gone::nope"),
            "指向不存在的引用保持原样，不因此中止迁移"
        );

        let agent: Value = serde_json::from_str(
            &std::fs::read_to_string(agents_dir.join("a.json")).expect("读人格文件"),
        )
        .expect("人格文件是 JSON");
        assert_eq!(
            agent.get("apiConfigIds").and_then(Value::as_array).expect("apiConfigIds"),
            &vec![Value::String("p1::grok-4::high".to_string())]
        );
        assert_eq!(
            agent.get("apiConfigId").and_then(Value::as_str),
            Some("p1::grok-5::medium"),
            "没写思考等级的旧模型按 medium 一档派生"
        );

        // 第二次启动：版本已到 12，不再迁移、磁盘一个字节不动。
        let before = std::fs::read_to_string(providers.join("p1.json")).expect("读供应商文件");
        assert!(!run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            std::fs::read_to_string(providers.join("p1.json")).expect("再读供应商文件"),
            before
        );
    }

    /// 配置 JSON 化：同一供应商内同名模型合并成一条（保留第一条的字段，思考等级不再取并集），
    /// 引用按各自旧 id 改写，端点按协议派生。
    #[test]
    fn config_json_should_merge_same_name_models_and_derive_endpoints_from_protocol() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let toml_text = r#"hotkey = "Alt+·"
expertApiConfigId = "p1::d2"

[[apiProviders]]
id = "p1"
name = "P1"
baseUrl = "https://example.com/v1"

[[apiProviders.models]]
id = "d1"
model = "dup-model"
reasoningEffort = "low"

[[apiProviders.models]]
id = "d2"
model = "dup-model"
reasoningEffort = "high"
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写同名的旧 TOML");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let provider_file: Value = serde_json::from_str(
            &std::fs::read_to_string(
                state.config_path.with_file_name("providers").join("p1.json"),
            )
            .expect("读供应商文件"),
        )
        .expect("供应商文件是 JSON");
        let models = provider_file
            .get("models")
            .and_then(Value::as_object)
            .expect("models 是 map");
        assert_eq!(models.len(), 1, "同名模型只能剩一条：{provider_file}");
        let efforts = models
            .get("dup-model")
            .and_then(|model| model.get("reasoningEfforts"))
            .and_then(Value::as_array)
            .expect("合并后要有 reasoningEfforts");
        assert_eq!(
            efforts,
            &vec![Value::String("low".to_string())],
            "合并同名模型保留第一条的字段，思考等级不再取并集"
        );

        let config = read_config(&state.config_path).expect("读迁移后的配置");
        assert_eq!(
            config.expert_api_config_id, "p1::dup-model::high",
            "引用按它自己那条旧 id 的等级改写"
        );
        let ids = config
            .api_configs
            .iter()
            .map(|api| api.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec![
                "p1::dup-model::none",
                "p1::dup-model::low",
                "p1::dup-model::medium",
                "p1::dup-model::high",
                "p1::dup-model::xhigh",
                "p1::dup-model::max",
            ],
            "端点按协议派生全量档位，不再按模型的旧等级列表展开"
        );
    }

    /// 配置 JSON 化：会话库里的存量引用也要一起改写——
    /// `conversation_metadata.metadata_json.preferredApiConfigId` 改成三段式，
    /// `usage_trail.api_config_id` 改成两段（用量不区分思考等级），
    /// 指向已删除模型的引用原样保留。合成库，不碰真实数据。
    #[test]
    fn config_json_should_rewrite_chat_db_references() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        // 旧 TOML：p1 下两个模型，引用从旧模型 id 起算。
        let toml_text = r#"hotkey = "Alt+·"

[[apiProviders]]
id = "p1"
name = "P1"
baseUrl = "https://example.com/v1"
apiKeys = ["k"]

[[apiProviders.models]]
id = "m1"
model = "grok-4"
reasoningEffort = "high"

[[apiProviders.models]]
id = "m2"
model = "grok-5"
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写旧 TOML");

        let chat_dir = crate::app_layout_chat_dir(&state.data_path);
        std::fs::create_dir_all(&chat_dir).expect("create chat dir");
        let db_path = chat_dir.join("chat_metadata.sqlite");
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open metadata db");
            conn.execute_batch(
                "CREATE TABLE conversation_metadata (
                   conversation_id TEXT PRIMARY KEY,
                   metadata_json TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE usage_trail (
                   bucket TEXT NOT NULL,
                   conversation_id TEXT NOT NULL,
                   api_config_id TEXT NOT NULL,
                   provider_key TEXT NOT NULL,
                   model_name TEXT NOT NULL,
                   total_tokens INTEGER NOT NULL DEFAULT 0,
                   PRIMARY KEY (bucket, conversation_id, provider_key, model_name)
                 );",
            )
            .expect("create tables");
            let insert_meta = |id: &str, meta: serde_json::Value| {
                conn.execute(
                    "INSERT INTO conversation_metadata (conversation_id, metadata_json, updated_at) VALUES (?1, ?2, ?3)",
                    rusqlite::params![
                        id,
                        serde_json::to_string(&meta).expect("serialize meta"),
                        "2026-01-01T00:00:00Z"
                    ],
                )
                .expect("insert metadata row");
            };
            insert_meta(
                "c-old-model",
                serde_json::json!({ "id": "c-old-model", "preferredApiConfigId": "p1::m1" }),
            );
            insert_meta(
                "c-missing-model",
                serde_json::json!({ "id": "c-missing-model", "preferredApiConfigId": "gone::nope" }),
            );
            // 供应商 p1 存在，但它下面没有 m9 这个旧模型 id（真实数据里被删掉的模型）。
            insert_meta(
                "c-deleted-model",
                serde_json::json!({ "id": "c-deleted-model", "preferredApiConfigId": "p1::m9" }),
            );
            insert_meta("c-no-model", serde_json::json!({ "id": "c-no-model" }));
            let insert_trail = |bucket: &str, api_config_id: &str, model_name: &str| {
                conn.execute(
                    "INSERT INTO usage_trail (bucket, conversation_id, api_config_id, provider_key, model_name, total_tokens) VALUES (?1, ?2, ?3, ?4, ?5, 10)",
                    rusqlite::params![bucket, "c-old-model", api_config_id, "p1", model_name],
                )
                .expect("insert usage row");
            };
            insert_trail("2026-01-01T10:00:00", "p1::m1", "grok-4");
            insert_trail("2026-01-01T11:00:00", "p1::m2", "grok-5");
            insert_trail("2026-01-01T12:00:00", "gone::nope", "gone");
            // 同上：供应商在、模型已被删的用量行也不许被改写或丢弃。
            insert_trail("2026-01-01T12:30:00", "p1::m9", "m9");
        }

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let conn = rusqlite::Connection::open(&db_path).expect("reopen metadata db");
        let read_meta = |id: &str| -> serde_json::Value {
            let raw: String = conn
                .query_row(
                    "SELECT metadata_json FROM conversation_metadata WHERE conversation_id=?1",
                    [id],
                    |row| row.get(0),
                )
                .expect("read metadata row");
            serde_json::from_str(&raw).expect("parse metadata json")
        };
        assert_eq!(
            read_meta("c-old-model")["preferredApiConfigId"],
            serde_json::json!("p1::grok-4::high"),
            "会话的模型选择要改成三段式，等级取那条旧模型原本的档位"
        );
        assert_eq!(
            read_meta("c-missing-model")["preferredApiConfigId"],
            serde_json::json!("gone::nope"),
            "指向已删模型的引用原样保留"
        );
        assert_eq!(
            read_meta("c-deleted-model")["preferredApiConfigId"],
            serde_json::json!("p1::m9"),
            "供应商还在、只是那个旧模型 id 已被删，引用同样原样保留，不许清空也不许猜"
        );
        assert!(
            read_meta("c-no-model")
                .get("preferredApiConfigId")
                .is_none(),
            "本来没配模型选择的会话不许被凭空塞一个值"
        );

        let trail_ids = {
            let mut statement = conn
                .prepare("SELECT api_config_id FROM usage_trail ORDER BY bucket")
                .expect("prepare usage query");
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .expect("query usage rows");
            rows.filter_map(Result::ok).collect::<Vec<_>>()
        };
        assert_eq!(
            trail_ids,
            vec![
                "p1::grok-4".to_string(),
                "p1::grok-5".to_string(),
                "gone::nope".to_string(),
                "p1::m9".to_string()
            ],
            "用量台账只记两段「供应商::模型名」，不区分思考等级；已删模型原样保留"
        );

        // 其余列不许被这条 UPDATE 带走。
        let (provider_key, model_name, total): (String, String, i64) = conn
            .query_row(
                "SELECT provider_key, model_name, total_tokens FROM usage_trail WHERE bucket='2026-01-01T10:00:00'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("read usage row");
        assert_eq!(provider_key, "p1");
        assert_eq!(model_name, "grok-4");
        assert_eq!(total, 10);
    }

    /// 旧文件读不出来（非 UTF-8）：迁移跳过这一档，**版本照常推进**，旧文件留在原地。
    ///
    /// 这是 `pai迁移规范` 的硬要求：迁移没有失败状态，也不为「读不懂」设计重试——版本停在 10
    /// 会让用户每次启动都撞同一堵墙，而推进之后这份旧数据就永久退出视野，不再被读。
    #[test]
    fn unreadable_legacy_config_should_advance_version_and_leave_files_alone() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let legacy_path = state.config_path.with_file_name("config.toml");
        let raw = [0xFFu8, 0xFE, 0x00, 0x41, 0x0A];
        std::fs::write(&legacy_path, raw).expect("写非 UTF-8 旧配置");

        let _ = run_app_data_migrations_with_state(&state, &AppConfig::default());

        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
            "读不出来也照常推进版本：迁移不允许失败，也没有『下次重试』这条出路"
        );
        assert_eq!(
            std::fs::read(&legacy_path).expect("读旧配置字节"),
            raw,
            "旧文件不许被改写、也不许被删"
        );
        assert!(
            !state.config_path.exists(),
            "读不出来就没东西可写，不许凭空造出新布局"
        );
        assert!(
            !state.config_path.with_file_name("providers").exists(),
            "读不出来时不许生成供应商目录"
        );
        assert!(
            !state.config_path.with_file_name("app_config.toml").exists(),
            "迁移不做文件名中间跳，也不许留下 app_config.toml"
        );

        // 下次启动：版本已到 11，不会再进这一档，也不会再去读那份坏掉的旧文件。
        let _ = run_app_data_migrations_with_state(&state, &AppConfig::default());
        assert_eq!(
            std::fs::read(&legacy_path).expect("再读旧配置字节"),
            raw,
            "旧文件仍然一个字节都不动"
        );
        assert!(!state.config_path.exists());
    }

    /// 现行配置被外部写坏、旧 TOML 还在、版本停在 10 时：迁移按 TOML 写新布局，把坏文件换掉。
    ///
    /// 迁移不看现有 JSON 是否读得出来——它只做「把旧 TOML 按新布局写出去」。旧 TOML 留在原地。
    #[test]
    fn config_json_should_overwrite_broken_current_config_from_toml() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let toml_text = r#"hotkey = "Alt+·"

[[apiProviders]]
id = "p1"
name = "P1"
baseUrl = "https://example.com/v1"
apiKeys = ["k"]

[[apiProviders.models]]
id = "m1"
model = "grok-4"
"#;
        let legacy_toml = state.config_path.with_file_name("app_config.toml");
        std::fs::write(&legacy_toml, toml_text).expect("写旧 TOML");
        // 现行配置被外部写坏：不是合法 JSON。
        std::fs::write(&state.config_path, "{ 这不是 JSON").expect("写坏现行配置");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let config = read_config(&state.config_path).expect("现行配置要能被读回来");
        assert_eq!(
            config.api_providers.len(),
            1,
            "从 TOML 写出的供应商要在，坏文件要被换掉"
        );
        assert!(legacy_toml.exists(), "旧 TOML 留在原地，迁移不删不改");
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES
        );
    }

    /// 旧 TOML 里思考等级是单数字段 `reasoningEffort`（字符串），新结构是数组
    /// `reasoningEfforts`。这条钉住反序列化：单数、复数、缺失三种写法都要落到对的值上。
    #[test]
    fn legacy_singular_reasoning_effort_should_deserialize_into_list() {
        let cfg: AppConfig = toml::from_str(
            r#"
hotkey = "Alt+·"

[[apiProviders]]
id = "p1"
name = "P1"
baseUrl = "https://example.com/v1"

[[apiProviders.models]]
model = "m-singular"
reasoningEffort = "low"

[[apiProviders.models]]
model = "m-plural"
reasoningEfforts = ["high", "max"]

[[apiProviders.models]]
model = "m-missing"
"#,
        )
        .expect("解析旧 TOML");

        let models = &cfg.api_providers[0].models;
        assert_eq!(
            models[0].reasoning_efforts,
            vec!["low".to_string()],
            "单数 reasoningEffort 必须进数组，不许取默认值"
        );
        assert_eq!(
            models[1].reasoning_efforts,
            vec!["high".to_string(), "max".to_string()],
            "复数 reasoningEfforts 原样保留"
        );
        assert_eq!(
            models[2].reasoning_efforts,
            vec!["medium".to_string()],
            "缺失时才取默认值"
        );
    }

    /// 同一份形状走 JSON 也要对：读盘那次反序列化用的是 JSON，不能只有 TOML 对。
    #[test]
    fn legacy_singular_reasoning_effort_should_deserialize_from_json_too() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{
  "hotkey": "Alt+·",
  "apiProviders": [
    { "id": "p1", "name": "P1", "baseUrl": "https://example.com/v1",
      "models": [{ "model": "m1", "reasoningEffort": "xhigh" }] }
  ]
}"#,
        )
        .expect("解析 JSON");
        assert_eq!(
            cfg.api_providers[0].models[0].reasoning_efforts,
            vec!["xhigh".to_string()]
        );
    }

    /// 读路径忽略供应商文件里旧的 `reasoningEfforts`：思考等级只由请求协议决定。
    #[test]
    fn provider_file_should_ignore_stale_reasoning_efforts_on_read() {
        let state = config_test_state();
        let providers_dir = state.config_path.with_file_name("providers");
        std::fs::create_dir_all(&providers_dir).expect("create providers dir");
        std::fs::write(
            providers_dir.join("p1.json"),
            r#"{
  "kind": "api",
  "id": "p1",
  "name": "P1",
  "baseUrl": "https://example.com/v1",
  "models": {
    "grok-4": { "reasoningEfforts": ["low", "medium", "high"] },
    "grok-5": { "reasoningEfforts": ["xhigh"] },
    "grok-6": {}
  }
}"#,
        )
        .expect("write provider file");
        std::fs::write(&state.config_path, "{\n  \"hotkey\": \"Alt+·\"\n}\n").expect("write main");

        let config = crate::read_app_config_from_files(&state.config_path).expect("读配置");
        let efforts = config.api_providers[0]
            .models
            .iter()
            .map(|model| (model.model.clone(), model.reasoning_efforts.clone()))
            .collect::<Vec<_>>();
        let full = vec![
            "none".to_string(),
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "xhigh".to_string(),
            "max".to_string(),
        ];
        assert_eq!(
            efforts,
            vec![
                ("grok-4".to_string(), full.clone()),
                ("grok-5".to_string(), full.clone()),
                ("grok-6".to_string(), full),
            ],
            "旧的 reasoningEfforts 一律忽略，按协议派生全量档位"
        );
    }

    /// 写路径：迁移用的 `migration_v11_provider_file_value` 序列化结果里，
    /// `reasoningEfforts` 必须是内存里的那份数组。
    #[test]
    fn provider_file_value_should_serialize_reasoning_efforts() {
        let provider = test_provider_with_models("p1", &["grok-4"]);
        let mut provider = provider;
        provider.models[0].reasoning_efforts =
            vec!["low".to_string(), "medium".to_string(), "high".to_string()];
        let value = crate::migration_v11_provider_file_value("api", &provider)
            .expect("序列化供应商文件");
        assert_eq!(
            value
                .get("models")
                .and_then(Value::as_object)
                .and_then(|models| models.get("grok-4"))
                .and_then(|model| model.get("reasoningEfforts")),
            Some(&serde_json::json!(["low", "medium", "high"])),
            "写盘必须保住等级：{value}"
        );
    }

    /// 写→读完整往返：内存里的旧等级落盘再读回，按协议派生全量档位。
    #[test]
    fn config_roundtrip_should_derive_reasoning_efforts_from_request_format() {
        let state = config_test_state();
        let mut config = AppConfig::default();
        let mut provider = test_provider_with_models("p1", &["grok-4", "grok-5"]);
        provider.models[0].reasoning_efforts =
            vec!["low".to_string(), "medium".to_string(), "high".to_string()];
        provider.models[1].reasoning_efforts = vec!["xhigh".to_string()];
        config.api_providers = vec![provider];

        crate::write_config(&state.config_path, &config).expect("写盘");
        let read_back = crate::read_config(&state.config_path).expect("读回");
        let full = vec![
            "none".to_string(),
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "xhigh".to_string(),
            "max".to_string(),
        ];
        assert_eq!(
            read_back.api_providers[0]
                .models
                .iter()
                .map(|model| model.reasoning_efforts.clone())
                .collect::<Vec<_>>(),
            vec![full.clone(), full],
            "读回时按协议派生全量档位，旧字段不再决定等级"
        );
    }

    /// 端到端：迁移写出的文件 → 读回内存 → 再保存一次 → 再读回。
    ///
    /// 写盘仍保留旧的 `reasoningEfforts` 字段（兼容旧文件），读回内存后一律按协议派生全量档位。
    #[test]
    fn migration_then_read_then_save_should_derive_reasoning_efforts_from_request_format() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let toml_text = r#"hotkey = "Alt+·"

[[apiProviders]]
id = "p1"
name = "P1"
baseUrl = "https://example.com/v1"
apiKeys = ["k"]

[[apiProviders.models]]
model = "m-single"
reasoningEffort = "low"

[[apiProviders.models]]
model = "m-multi"
reasoningEfforts = ["high", "xhigh"]

[[apiProviders.models]]
model = "m-default"
reasoningEffort = "default"

[[apiProviders]]
id = "p2"
name = "P2"
baseUrl = "https://example.com/v2"

[[apiProviders.models]]
model = "m-none"
reasoningEffort = "none"
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写旧 TOML");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let expected = vec![
            ("p1", "m-single", vec!["low".to_string()]),
            ("p1", "m-multi", vec!["high".to_string(), "xhigh".to_string()]),
            ("p1", "m-default", vec!["default".to_string()]),
            ("p2", "m-none", vec!["none".to_string()]),
        ];

        // 第一段：迁移写出的文件里必须是对的（读原始 JSON，不经过结构体）。
        for (provider_id, model_name, efforts) in &expected {
            let value: Value = serde_json::from_str(
                &std::fs::read_to_string(
                    state
                        .config_path
                        .with_file_name("providers")
                        .join(format!("{provider_id}.json")),
                )
                .expect("读供应商文件"),
            )
            .expect("供应商文件是 JSON");
            assert_eq!(
                value
                    .get("models")
                    .and_then(Value::as_object)
                    .and_then(|models| models.get(*model_name))
                    .and_then(|model| model.get("reasoningEfforts")),
                Some(&serde_json::json!(efforts)),
                "迁移写出的 {provider_id}/{model_name} 等级必须对：{value}"
            );
        }

        let collect = |config: &AppConfig| {
            config
                .api_providers
                .iter()
                .flat_map(|provider| {
                    provider
                        .models
                        .iter()
                        .map(move |model| (model.model.clone(), model.reasoning_efforts.clone()))
                })
                .collect::<Vec<_>>()
        };
        let full = vec![
            "none".to_string(),
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "xhigh".to_string(),
            "max".to_string(),
        ];
        let expected_in_memory = expected
            .iter()
            .map(|(_, model, _)| (model.to_string(), full.clone()))
            .collect::<Vec<_>>();

        // 第二段：读回内存。
        let mut config = crate::read_config(&state.config_path).expect("读回配置");
        assert_eq!(collect(&config), expected_in_memory, "读回按协议派生全量档位");

        // 第三段：再保存一次（这正是真机上被覆盖的那一步），然后再读回。
        config.hotkey = "Ctrl+J".to_string();
        crate::write_config(&state.config_path, &config).expect("再保存");
        let read_back = crate::read_config(&state.config_path).expect("再读回");
        assert_eq!(
            collect(&read_back),
            expected_in_memory,
            "保存一次之后等级还在"
        );
    }

    /// 旧 `apiConfigs`（一个配置 = 一个模型）摊成 `apiProviders`（一个供应商 = 多个模型）：
    /// 迁移把它写成 `providers/<配置id>.json`，引用按旧 id 落到该供应商的第一个端点上。
    ///
    /// 写盘只留 `apiProviders`（`apiConfigs` 由它重算），所以这一步不摊就等于把这些供应商
    /// 连同用户选的模型一起丢掉。
    #[test]
    fn config_json_should_convert_legacy_api_configs_into_provider_files() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let toml_text = r#"hotkey = "Alt+·"
assistantDepartmentApiConfigId = "legacy-openai"

[[apiConfigs]]
id = "legacy-openai"
name = "Legacy OpenAI"
requestFormat = "openai"
enableText = true
enableImage = false
enableAudio = false
enableTools = true
baseUrl = "https://api.openai.com/v1"
apiKey = "legacy-key"
model = "gpt-4.1"
reasoningEffort = "high"
temperature = 0.7
contextWindowTokens = 256000
maxOutputTokens = 8192
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写旧 TOML");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let provider_path = state
            .config_path
            .with_file_name("providers")
            .join("legacy-openai.json");
        let provider_file: Value =
            serde_json::from_str(&std::fs::read_to_string(&provider_path).expect("读供应商文件"))
                .expect("供应商文件是 JSON");
        assert_eq!(
            provider_file.get("kind").and_then(Value::as_str),
            Some("api")
        );
        assert!(
            provider_file
                .get("models")
                .and_then(Value::as_object)
                .is_some_and(|models| models.contains_key("gpt-4.1")),
            "旧配置里的模型必须落成模型名做键的条目：{provider_file}"
        );

        let config = read_config(&state.config_path).expect("读迁移后的配置");
        assert_eq!(
            config.expert_api_config_id,
            "legacy-openai::gpt-4.1::medium",
            "按旧配置 id 写的引用落到默认端点（medium），不许被归一清空"
        );
        assert_eq!(config.api_providers[0].api_keys, vec!["legacy-key".to_string()]);
    }

    /// 手改坏的供应商文件不许被写盘当成「已删除」清掉。
    ///
    /// 新布局正是开放给人手改的位置；删除判据如果比读判据宽，一次语法错误加一次
    /// 保存就等于把用户的配置永久删掉，而且没有备份。
    #[test]
    fn write_config_should_keep_unparsable_provider_files() {
        let state = config_test_state();
        let path = state.config_path.clone();
        let providers_dir = path.with_file_name("providers");
        std::fs::create_dir_all(&providers_dir).expect("create providers dir");

        // 用户手改时多了一个尾逗号：连 JSON 都解析不了。
        let broken = providers_dir.join("broken.json");
        std::fs::write(
            &broken,
            "{\n  \"kind\": \"api\",\n  \"id\": \"broken\",\n  \"name\": \"Broken\",\n}\n",
        )
        .expect("写坏文件");

        let mut config = AppConfig::default();
        config.api_providers = vec![
            test_provider_with_models("provider-a", &["model-a"]),
            test_provider_with_models("provider-b", &["model-b"]),
        ];
        write_config(&path, &config).expect("write config");
        let stale = providers_dir.join("provider-b.json");
        assert!(stale.exists(), "两条供应商各自成文件");

        // 用户删掉 provider-b 再保存：它是真正失效的条目，该删。
        config.api_providers.retain(|provider| provider.id == "provider-a");
        write_config(&path, &config).expect("write config again");

        assert!(
            !stale.exists(),
            "解析成功但已从配置里移除的条目，文件要清掉"
        );
        assert!(
            broken.exists(),
            "解析失败的文件读不进内存，它不是「已删除」，不许被写盘清掉"
        );
        assert!(providers_dir.join("provider-a.json").exists());
    }

    /// 旧模型 `reasoningEfforts` 里的未知值/大小写不再成为端点：端点集合只由协议派生，
    /// 指向未知档位的存量引用按协议档位降级，不许因为对不上被清空。
    #[test]
    fn stale_reasoning_effort_case_should_fall_back_to_protocol_levels() {
        let state = config_test_state();
        let path = state.config_path.clone();
        let providers_dir = path.with_file_name("providers");
        std::fs::create_dir_all(&providers_dir).expect("create providers dir");
        std::fs::write(
            &path,
            "{\n  \"hotkey\": \"Alt+·\",\n  \"expertApiConfigId\": \"provider-a::grok-4::High\"\n}\n",
        )
        .expect("写主配置");
        std::fs::write(
            providers_dir.join("provider-a.json"),
            r#"{
  "kind": "api",
  "id": "provider-a",
  "name": "Provider A",
  "baseUrl": "https://api.example.com/v1",
  "enableText": true,
  "models": {
    "grok-4": { "reasoningEfforts": ["High"] }
  }
}
"#,
        )
        .expect("写供应商文件");

        let config = read_config(&path).expect("read config");
        let ids = config
            .api_configs
            .iter()
            .map(|api| api.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec![
                "provider-a::grok-4::none",
                "provider-a::grok-4::low",
                "provider-a::grok-4::medium",
                "provider-a::grok-4::high",
                "provider-a::grok-4::xhigh",
                "provider-a::grok-4::max",
            ],
            "端点只由协议派生，旧模型里的 High 不再产生端点"
        );
        assert_eq!(
            config.expert_api_config_id, "provider-a::grok-4::none",
            "未知档位引用降级到协议最低档，不许被清空"
        );
    }

    /// V11：旧「专家模型」键 `assistantDepartmentApiConfigId` 搬到 `expertApiConfigId`。
    /// 这一步只看磁盘原始字节（`AppConfig` 已不认识旧键，靠它判断等于永远为空），
    /// 且用户已经配过新键时不许覆盖。搬完由同一号里的 JSON 化把它连同模型引用一起改写成三段式端点。
    #[test]
    fn v11_should_carry_legacy_expert_model_key() {
        let seed_toml = |state: &AppState, extra: &str| {
            state_service_set_message_store_migration_version(
                state,
                MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
            )
            .expect("mark message store migration complete");
            state_service_set_data_migration_version(
                state,
                DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
            )
            .expect("set migration version");
            std::fs::write(
                state.config_path.with_file_name("app_config.toml"),
                format!(
                    "{extra}hotkey = \"Alt+·\"\n\n[[apiProviders]]\nid = \"p1\"\nname = \"旧供应商\"\nbaseUrl = \"https://example.com/v1\"\napiKeys = [\"k\"]\n\n[[apiProviders.models]]\nid = \"m1\"\nmodel = \"grok-4\"\n\n[[apiProviders.models]]\nid = \"m2\"\nmodel = \"grok-5\"\n"
                ),
            )
            .expect("写含旧键的配置");
        };

        let state = config_test_state();
        seed_toml(&state, "assistantDepartmentApiConfigId = \"p1::m1\"\n");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
            "版本必须推进到 12"
        );

        let migrated: Value = serde_json::from_str(
            &std::fs::read_to_string(&state.config_path).expect("读迁移后主配置"),
        )
        .expect("主配置必须是 JSON");
        assert_eq!(
            migrated.get("expertApiConfigId").and_then(Value::as_str),
            Some("p1::grok-4::medium"),
            "旧键的值必须搬到新键，并随 JSON 化改写成语义等价的模型名引用：{migrated}"
        );

        assert!(
            migrated.get("assistantDepartmentApiConfigId").is_none(),
            "旧键不许出现在新配置里：{migrated}"
        );
        // 旧 TOML 一个字节都不动：迁移只读它，不改、不删、不备份。
        let legacy_text =
            std::fs::read_to_string(state.config_path.with_file_name("app_config.toml"))
                .expect("读旧 TOML");
        assert!(
            legacy_text.contains("assistantDepartmentApiConfigId = \"p1::m1\""),
            "旧数据不删不改，旧键照旧留在 TOML 里：\n{legacy_text}"
        );

        // 第二次启动：版本已到 12，磁盘一个字节不动。
        let before = std::fs::read_to_string(&state.config_path).expect("读迁移后配置");
        assert!(!run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(
            std::fs::read_to_string(&state.config_path).expect("再读配置"),
            before,
            "第二次启动不许再改配置"
        );

        // 新键已有值时不许覆盖：旧键有值但用户早已配过新的，以用户的为准。
        let other = config_test_state();
        seed_toml(
            &other,
            "assistantDepartmentApiConfigId = \"p1::m1\"\nexpertApiConfigId = \"p1::m2\"\n",
        );

        let _ = run_app_data_migrations_with_state(&other, &AppConfig::default());
        let kept: Value = serde_json::from_str(
            &std::fs::read_to_string(&other.config_path).expect("读配置"),
        )
        .expect("主配置必须是 JSON");
        assert_eq!(
            kept.get("expertApiConfigId").and_then(Value::as_str),
            Some("p1::grok-5::medium"),
            "用户已配的新键不许被旧键盖掉：{kept}"
        );
    }

    /// V11 之后旧文件对业务不可见：残留一个 `config.toml` 不影响读取结果，也不会被改写。
    #[test]
    fn legacy_config_file_should_be_invisible_after_v11() {
        let state = config_test_state();
        let current_text = "{\n  \"hotkey\": \"Ctrl+K\"\n}\n";
        std::fs::write(&state.config_path, current_text).expect("写现行配置");
        let expected = read_config(&state.config_path).expect("读现行配置");

        let legacy_path = state.config_path.with_file_name("config.toml");
        let legacy_text = "hotkey = \"Alt+·\"\n";
        std::fs::write(&legacy_path, legacy_text).expect("写残留旧配置");

        let actual = read_config(&state.config_path).expect("再读现行配置");
        assert_eq!(actual.hotkey, expected.hotkey, "旧文件不许影响读取结果");
        assert_eq!(
            std::fs::read_to_string(&legacy_path).expect("读旧配置"),
            legacy_text,
            "读取路径不许改写旧文件"
        );
    }

    /// 全新安装（新旧两个配置文件名都不存在）时必须允许写盘：归一生成的 Web 访问密码要落定，
    /// 否则用户每次重启密码都变。这与「旧文件还在、现行文件没就位时禁写」是同一判据的两面。
    #[test]
    fn load_config_should_create_config_file_on_fresh_install() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        assert!(!state.config_path.exists(), "初始状态不许有配置文件");
        assert!(!state.config_path.with_file_name("config.toml").exists());

        let first = crate::load_config_inner(&state).expect("首次加载配置");
        assert!(
            state.config_path.exists(),
            "全新安装首读必须创建配置文件，否则 Web 访问密码每次重启都变"
        );
        let written: Value = serde_json::from_str(
            &std::fs::read_to_string(&state.config_path).expect("读配置文件"),
        )
        .expect("落盘的必须是 JSON");
        assert_eq!(
            written.get("webAccessPassword").and_then(Value::as_str),
            Some(first.web_access_password.as_str()),
            "密码必须落盘固定：{written}"
        );

        let second = crate::load_config_inner(&state).expect("再次加载配置");
        assert_eq!(
            first.web_access_password, second.web_access_password,
            "落盘之后密码不许再变"
        );
    }

    /// 旧数据对业务不可见（`pai迁移规范` 第二条验收）：磁盘上只剩一份读不出来的旧 TOML 时，
    /// 普通读取给出的结果与「一个旧文件都没有」完全相同——不报错、不去读它、不因此改写它。
    #[test]
    fn load_config_should_ignore_legacy_config_file() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        // 旧文件名被一个目录占住：读它必然失败。迁移读到它会跳过，版本照常推进。
        let legacy_path = state.config_path.with_file_name("config.toml");
        std::fs::create_dir_all(&legacy_path).expect("用目录占住旧文件名");

        let _ = run_app_data_migrations_with_state(&state, &AppConfig::default());
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
            "读不出来也照常推进版本"
        );
        assert!(legacy_path.is_dir(), "迁移不许动旧数据");
        assert!(
            !state.config_path.exists(),
            "读不出来时不许凭空造出 app_config.json"
        );

        // 业务侧读配置：完全不看旧文件，给出默认配置并照常补写新文件。
        let config = crate::load_config_inner(&state).expect("旧数据不可见，读配置不许报错");
        assert!(state.config_path.exists(), "读路径照常补写新布局文件");

        // 与「一个旧文件都没有」的对照结果相同（密码是随机生成的，只比业务字段）。
        let fresh = config_test_state();
        state_service_set_message_store_migration_version(
            &fresh,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        let expected = crate::load_config_inner(&fresh).expect("无旧文件的对照");
        assert_eq!(config.hotkey, expected.hotkey, "旧数据不许影响读取结果");
        assert_eq!(config.ui_language, expected.ui_language);
        assert_eq!(
            config.simple_setup_mode, expected.simple_setup_mode,
            "旧数据不许影响可用性判断"
        );
    }

    /// 只有旧 `config.toml` 的用户：迁移直接按名字找到它，一次落成 JSON 多文件，
    /// 不存在 `config.toml → app_config.toml` 的中间跳。
    #[test]
    fn migration_should_read_legacy_config_toml_directly() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES,
        )
        .expect("set migration version");

        let legacy_path = state.config_path.with_file_name("config.toml");
        let legacy_text = "hotkey = \"Alt+·\"\n";
        std::fs::write(&legacy_path, legacy_text).expect("写旧配置");

        let _ = run_app_data_migrations_with_state(&state, &AppConfig::default());

        let migrated: Value = serde_json::from_str(
            &std::fs::read_to_string(&state.config_path).expect("读迁移后的主配置"),
        )
        .expect("主配置必须是 JSON");
        assert_eq!(
            migrated.get("hotkey").and_then(Value::as_str),
            Some("Alt+·"),
            "迁移后的 JSON 必须来自旧配置的真实内容：{migrated}"
        );
        assert_eq!(
            std::fs::read_to_string(&legacy_path).expect("读旧 TOML"),
            legacy_text,
            "旧 TOML 留在原地：一个字节都不许改、不许删、不许改名"
        );
        let backups = std::fs::read_dir(state.config_path.parent().expect("config parent"))
            .expect("读配置目录")
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("app_config.toml.bak-"))
            .collect::<Vec<_>>();
        assert!(
            backups.is_empty(),
            "迁移不备份旧数据，也不制造 .bak 文件：{backups:?}"
        );
        assert!(
            !state.config_path.with_file_name("app_config.toml").exists(),
            "迁移不经过 app_config.toml 这个中间名"
        );
    }

    /// 主配置写不进去时：引用改写不会发生，版本照常推进，旧 TOML 留在原地。
    ///
    /// 顺序是「先写新结构，再改引用」——写失败就返回，人格里的引用保持旧形态，不会被改成
    /// 指向一堆根本没落盘的端点。而迁移没有失败状态：这一档出问题只记日志，版本照样推进。
    ///
    /// 构造方式：用同名目录占住 `app_config.json` 的位置，替换主配置必失败（不依赖文件占用
    /// 这类瞬时状态）。
    #[test]
    fn config_json_should_advance_version_even_when_write_fails() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        let legacy_text = "hotkey = \"Alt+·\"\n\n[[apiProviders]]\nid = \"p1\"\nname = \"P1\"\nbaseUrl = \"https://example.com/v1\"\napiKeys = [\"k\"]\n\n[[apiProviders.models]]\nid = \"m1\"\nmodel = \"grok-4\"\nreasoningEffort = \"high\"\n";
        let legacy_path = state.config_path.with_file_name("config.toml");
        std::fs::write(&legacy_path, legacy_text).expect("写旧配置");

        let agents_dir = crate::app_layout_agents_dir(&state.data_path);
        std::fs::create_dir_all(&agents_dir).expect("create agents dir");
        let agent_path = agents_dir.join("p-researcher.json");
        std::fs::write(
            &agent_path,
            "{\n  \"id\": \"p-researcher\",\n  \"apiConfigIds\": [\"p1::m1\"]\n}\n",
        )
        .expect("写人格分片");

        // 让「写主配置」这一步稳定失败：主配置位置被一个目录占住。
        std::fs::create_dir_all(&state.config_path).expect("用目录占住主配置位置");

        let _ = run_app_data_migrations_with_state(&state, &AppConfig::default());

        let agent_text = std::fs::read_to_string(&agent_path).expect("读人格分片");
        assert!(
            agent_text.contains("\"p1::m1\""),
            "配置没写成就没有可指向的端点，引用必须原样保留：{agent_text}"
        );
        assert!(state.config_path.is_dir(), "写失败时主配置仍是那个占位目录");
        assert_eq!(
            std::fs::read_to_string(&legacy_path).expect("读旧配置"),
            legacy_text,
            "旧 TOML 留在原地，一个字节都不动"
        );
        assert_eq!(
            state_service_get_data_migration_version(&state).expect("读迁移版本"),
            DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
            "写失败也照常推进版本：迁移不允许失败，也没有『下次重试』"
        );
    }

    #[test]
    fn load_agents_should_never_return_err_for_bad_agents_file() {
        let state = config_test_state();
        let cases = [
            ("尾逗号", "{\"agents\": [{\"id\": \"a\", \"name\": \"A\"},]}"),
            ("括号不闭合", "{\"agents\": [ oops\n}\n"),
            ("坏条", "{\"agents\": [{\"name\": 123}]}"),
            ("全是注释", "// 只有注释\n"),
        ];
        for (label, content) in cases {
            write_agents_json(&state.data_path, content);
            let agents = crate::load_agents_inner(&state)
                .unwrap_or_else(|err| panic!("{label} 不该让 load_agents 报错：{err}"));
            assert!(!agents.is_empty(), "{label} 之后也要有人格可用");
        }

        // 非 UTF-8 同样不报错
        let path = app_layout_agents_path(&state.data_path);
        std::fs::write(&path, [0xFFu8, 0xFE, 0x00, 0x41]).expect("write non utf8");
        let agents = crate::load_agents_inner(&state).expect("非 UTF-8 也不该报错");
        assert!(agents.iter().any(|agent| agent.id == DEFAULT_AGENT_ID));
    }

    #[test]
    fn write_agents_shard_should_persist_only_custom_and_modified_built_in() {
        let data_path = agents_test_data_path();
        let mut agents = built_in_agents();
        // 未改动的内置：不落盘
        // 被改过的内置：落盘
        let pai = agents
            .iter_mut()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("built-in pai");
        pai.name = "改名后的 Pai".to_string();
        // 自定义：落盘
        agents.push(AgentProfile {
            short_id: None,
            id: "agent-custom".to_string(),
            name: "自定义".to_string(),
            system_prompt: "p".to_string(),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: default_global_scope(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        });

        write_agents_shard(&data_path, &agents).expect("写入人格");
        let written: Value = serde_json::from_str(
            &std::fs::read_to_string(app_layout_agents_path(&data_path)).expect("read agents file"),
        )
        .expect("parse agents file");
        let written_ids = written
            .get("agents")
            .and_then(Value::as_array)
            .expect("agents array")
            .iter()
            .filter_map(|item| item.get("id").and_then(Value::as_str))
            .collect::<Vec<_>>();

        assert!(written_ids.contains(&DEFAULT_AGENT_ID), "改过的内置要落盘");
        assert!(written_ids.contains(&"agent-custom"), "自定义要落盘");
        assert!(
            !written_ids.contains(&DEPUTY_AGENT_ID),
            "未改动的内置不该写进文件：{written_ids:?}"
        );
        assert!(
            !written_ids.contains(&"reviewer"),
            "内置组织人格没改就不该写进文件：{written_ids:?}"
        );

        // 读回仍然完整：内置由代码补齐
        let reloaded = read_agents_shard(&data_path).expect("读回人格");
        assert_eq!(reloaded.len(), agents.len(), "读回人格数应与写入前一致");
        let pai_reloaded = reloaded
            .iter()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("pai");
        assert_eq!(pai_reloaded.name, "改名后的 Pai", "改过的内置要持久生效");
    }

    // ==================== 思考等级失配的自动降级 ====================
    // 口径：等级集合只由请求协议决定（其余协议全量六档、codex 五档）；引用等级不在协议档位里时
    // 降到该协议的最低档，两段式引用补 medium；供应商/模型不存在才叫不可用。
    // 等级序 none → low → medium → high → xhigh → max，
    // 未知等级排在已知档位之后并保持原有相对顺序。

    fn provider_for_effort_tests(provider_id: &str, model: &str) -> ApiProviderConfig {
        let mut provider = test_provider_with_models(provider_id, &[model]);
        provider.api_keys = vec!["k1".to_string()];
        provider
    }

    fn config_with_single_provider(provider: ApiProviderConfig) -> AppConfig {
        let mut config = AppConfig::default();
        config.api_providers = vec![provider];
        expand_api_configs_from_providers(&mut config);
        config
    }

    #[test]
    fn reasoning_effort_order_should_put_unknown_levels_after_known_ones() {
        assert_eq!(
            sorted_reasoning_efforts(&[
                "turbo".to_string(),
                "high".to_string(),
                "fast".to_string(),
                "default".to_string(),
            ]),
            vec![
                "medium".to_string(),
                "high".to_string(),
                "turbo".to_string(),
                "fast".to_string()
            ],
            "已废弃的 default 读作 medium；已知档位按固定序在前，未知档位保持原有相对顺序排在后面"
        );
        assert_eq!(
            lowest_reasoning_effort(&[]),
            default_reasoning_effort(),
            "等级列表为空时走既有兜底"
        );
    }

    #[test]
    fn remap_should_downgrade_unknown_reasoning_effort_to_lowest() {
        let config = config_with_single_provider(provider_for_effort_tests("p1", "grok-4"));

        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&config, "p1::grok-4::turbo"),
            "p1::grok-4::none",
            "等级不在协议档位里要降到最低档，而不是判整条引用无效"
        );

        let mut codex_provider = provider_for_effort_tests("p1", "grok-4");
        codex_provider.request_format = RequestFormat::Codex;
        let codex = config_with_single_provider(codex_provider);
        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&codex, "p1::grok-4::none"),
            "p1::grok-4::low",
            "codex 只有五档，none 失配降到 codex 的最低档 low"
        );
    }

    #[test]
    fn remap_should_keep_matching_reasoning_effort() {
        let config = config_with_single_provider(provider_for_effort_tests("p1", "grok-4"));

        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&config, "p1::grok-4::high"),
            "p1::grok-4::high",
            "等级命中时必须原样返回，防过度降级"
        );
    }

    #[test]
    fn remap_should_fill_missing_reasoning_effort() {
        let config = config_with_single_provider(provider_for_effort_tests("p1", "grok-4"));

        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&config, "p1::grok-4"),
            "p1::grok-4::medium",
            "两段式引用补 medium（旧的默认档），模型在就不能说它不可用"
        );
    }

    #[test]
    fn remap_should_leave_reference_when_model_or_provider_missing() {
        let config = config_with_single_provider(provider_for_effort_tests("p1", "grok-4"));

        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&config, "p1::ghost::max"),
            "p1::ghost::max",
            "模型不存在时不猜一个端点出来，原样留给下游判「模型不可用」"
        );
        assert_eq!(
            remap_legacy_api_config_id_to_endpoint(&config, "px::grok-4::max"),
            "px::grok-4::max",
            "供应商不存在同样原样返回"
        );
    }

    #[test]
    fn normalize_should_downgrade_expert_slot_instead_of_clearing_it() {
        let mut config = config_with_single_provider(provider_for_effort_tests("p1", "grok-4"));
        config.expert_api_config_id = "p1::grok-4::turbo".to_string();

        normalize_app_config(&mut config);

        assert_eq!(
            config.expert_api_config_id, "p1::grok-4::none",
            "等级失配只降级，不能把专家槽清空（清空等于会话变成没有模型）"
        );
    }

    /// 迁移期就要把等级转好：存量引用（人格分片、会话首选模型）等级失配时降到该模型最低档，
    /// 等级命中时不动。读回再归一一次不许二次改写。
    #[test]
    fn config_json_should_downgrade_misplaced_reasoning_effort_refs() {
        let state = config_test_state();
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");
        state_service_set_data_migration_version(
            &state,
            DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
        )
        .expect("set migration version");

        // 旧 TOML 用 codex 协议（只有五档，没有 none）；模型里的旧 reasoningEfforts 一律忽略。
        let toml_text = r#"hotkey = "Alt+·"
expertApiConfigId = "p1::m1"

[[apiProviders]]
id = "p1"
name = "P1"
requestFormat = "codex"
baseUrl = "https://example.com/v1"
apiKeys = ["k1"]

[[apiProviders.models]]
id = "m1"
model = "grok-4"
reasoningEfforts = ["low", "high"]
"#;
        std::fs::write(state.config_path.with_file_name("app_config.toml"), toml_text)
            .expect("写旧 TOML");

        let agents_dir = app_layout_agents_dir(&state.data_path);
        std::fs::create_dir_all(&agents_dir).expect("create agents dir");
        std::fs::write(
            agents_dir.join("a.json"),
            r#"{"id":"a","name":"A","systemPrompt":"p","apiConfigIds":["p1::grok-4::none","p1::m1"],"apiConfigId":"p1::grok-4::high"}"#,
        )
        .expect("write agent file");

        let chat_dir = crate::app_layout_chat_dir(&state.data_path);
        std::fs::create_dir_all(&chat_dir).expect("create chat dir");
        {
            let conn = rusqlite::Connection::open(chat_dir.join("chat_metadata.sqlite"))
                .expect("open metadata db");
            conn.execute_batch(
                "CREATE TABLE conversation_metadata (
                   conversation_id TEXT PRIMARY KEY,
                   metadata_json TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE usage_trail (
                   bucket TEXT NOT NULL,
                   conversation_id TEXT NOT NULL,
                   api_config_id TEXT NOT NULL,
                   provider_key TEXT NOT NULL,
                   model_name TEXT NOT NULL,
                   total_tokens INTEGER NOT NULL DEFAULT 0,
                   PRIMARY KEY (bucket, conversation_id, provider_key, model_name)
                 );",
            )
            .expect("create tables");
            conn.execute(
                "INSERT INTO conversation_metadata (conversation_id, metadata_json, updated_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    "c-misplaced",
                    r#"{"id":"c-misplaced","preferredApiConfigId":"p1::grok-4::none"}"#,
                    "2026-01-01T00:00:00Z"
                ],
            )
            .expect("insert metadata row");
        }

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));

        let config = read_config(&state.config_path).expect("读迁移后的配置");
        assert_eq!(
            config.expert_api_config_id, "p1::grok-4::medium",
            "旧模型 id 改写后补 medium，codex 有这一档所以命中"
        );

        let agent: Value = serde_json::from_str(
            &std::fs::read_to_string(agents_dir.join("a.json")).expect("读人格文件"),
        )
        .expect("人格文件是 JSON");
        assert_eq!(
            agent.get("apiConfigIds").and_then(Value::as_array).expect("apiConfigIds"),
            &vec![
                Value::String("p1::grok-4::low".to_string()),
                Value::String("p1::grok-4::medium".to_string()),
            ],
            "人格引用：none 在 codex 失配降到 low；旧模型 id 改名后补 medium"
        );
        assert_eq!(
            agent.get("apiConfigId").and_then(Value::as_str),
            Some("p1::grok-4::high"),
            "等级命中的引用必须原样不动"
        );

        let conn = rusqlite::Connection::open(chat_dir.join("chat_metadata.sqlite"))
            .expect("open metadata db");
        let stored: String = conn
            .query_row(
                "SELECT metadata_json FROM conversation_metadata WHERE conversation_id = 'c-misplaced'",
                [],
                |row| row.get(0),
            )
            .expect("读会话元数据");
        let stored: Value = serde_json::from_str(&stored).expect("元数据是 JSON");
        assert_eq!(
            stored.get("preferredApiConfigId").and_then(Value::as_str),
            Some("p1::grok-4::low"),
            "会话首选模型等级失配要在迁移期就转好，不能等打开会话才发现"
        );

        // 幂等：再读一次（读路径会再归一）+ 再跑一次迁移，引用都不再被改写第二次。
        assert_eq!(
            read_config(&state.config_path)
                .expect("再读配置")
                .expert_api_config_id,
            "p1::grok-4::medium",
            "已命中的引用不许被再改一次"
        );
        assert!(!run_app_data_migrations_with_state(&state, &AppConfig::default()));
        let stored_after: String = conn
            .query_row(
                "SELECT metadata_json FROM conversation_metadata WHERE conversation_id = 'c-misplaced'",
                [],
                |row| row.get(0),
            )
            .expect("再读会话元数据");
        assert_eq!(
            stored_after,
            r#"{"id":"c-misplaced","preferredApiConfigId":"p1::grok-4::low"}"#,
            "版本已到位，第二次迁移不许再动会话库"
        );
    }

    // ==================== 远程 IM 渠道短 ID ====================

    fn test_remote_im_channel(id: &str, short_id: Option<u64>) -> RemoteImChannelConfig {
        RemoteImChannelConfig {
            id: id.to_string(),
            short_id,
            name: id.to_string(),
            platform: RemoteImPlatform::Feishu,
            enabled: true,
            credentials: serde_json::json!({}),
            receive_files: false,
            streaming_send: false,
            show_tool_calls: false,
            filter_markdown: false,
            allow_send_files: false,
            behavior_settings: RemoteImChannelBehaviorSettings::default(),
        }
    }

    /// 读配置不许把渠道编号抹掉：归零等于每次读配置都让所有渠道重新进待补号队列。
    /// 顺带钉住现存行为：渠道 id 重复时后出现的整条被丢弃。
    #[test]
    fn normalize_should_keep_remote_im_channel_short_ids() {
        let mut config = AppConfig::default();
        config.remote_im_channels = vec![
            test_remote_im_channel("ch-a", Some(3)),
            test_remote_im_channel("ch-b", Some(7)),
            test_remote_im_channel("ch-c", None),
            // id 重复的后来者：`normalize_remote_im_channels` 会整条丢掉，它的编号也不该混进结果。
            test_remote_im_channel("ch-a", Some(9)),
        ];

        normalize_app_config(&mut config);

        assert_eq!(
            config
                .remote_im_channels
                .iter()
                .map(|channel| (channel.id.as_str(), channel.short_id))
                .collect::<Vec<_>>(),
            vec![("ch-a", Some(3)), ("ch-b", Some(7)), ("ch-c", None)],
            "已有编号必须原样保留，没编号的保持为空（补号是 backfill 的事，不是归一的事）；\
             重复 id 仍然整条丢弃"
        );
    }

    /// 补号只发给没有编号的渠道，且必须跳开已占用的号；补完再补一次不应再发号。
    #[test]
    fn backfill_should_assign_short_id_only_to_channel_without_one() {
        let state = config_test_state();
        let mut config = AppConfig::default();
        // 用 0 与 1 占位：待补号渠道必须拿到 2。跳过逻辑一旦失效，它会拿到已占用的 0，当场红。
        config.remote_im_channels = vec![
            test_remote_im_channel("ch-a", Some(0)),
            test_remote_im_channel("ch-b", Some(1)),
            test_remote_im_channel("ch-c", None),
        ];
        // 直接写盘、不经缓存：让 backfill 内部走真实读路径（读盘 → 归一），
        // 这样「归一是否保留编号」才会被这条用例覆盖到。
        write_config(&state.config_path, &config).expect("write config");

        // 这里不断言补号总数：默认配置自带一条 api 配置，它也会计入同一个返回值，
        // 与本用例无关；渠道侧的结果下面逐条断言。
        let assigned = backfill_app_config_short_ids(&state).expect("backfill");
        assert!(assigned >= 1, "没编号的渠道要被补号：assigned={assigned}");

        let config = state_read_config_cached(&state).expect("read config");
        let ids = config
            .remote_im_channels
            .iter()
            .map(|channel| (channel.id.as_str(), channel.short_id))
            .collect::<Vec<_>>();
        assert_eq!(ids[0], ("ch-a", Some(0)), "已有编号不许被重算");
        assert_eq!(ids[1], ("ch-b", Some(1)), "已有编号不许被重算");
        assert_eq!(
            ids[2],
            ("ch-c", Some(2)),
            "补号要挑当前没被占用的最小号（0 与 1 已占用，所以是 2），不许与已有编号撞号"
        );

        // 幂等：都带上编号之后不该再发号，也不该触发写盘。
        assert_eq!(
            backfill_app_config_short_ids(&state).expect("backfill again"),
            0,
            "已有编号的渠道不该再进待补号队列"
        );
    }

    /// 老磁盘文件挡不住子智能体升级：文件里没有 `isSubagent` 字段（读出来是 false）、
    /// 还躺着改过的旧提示词，合并后必须回到内置静默口径，白名单字段（名字/头像/模型）保留。
    #[test]
    fn subagent_merge_should_ignore_stale_file_prompt_and_lock_fields() {
        let mut stale = default_deputy_agent();
        stale.is_subagent = false;
        stale.system_prompt = "你是谁：你是副手，这是用户改过的旧提示词".to_string();
        stale.summary = "用户改过的旧摘要".to_string();
        stale.name = "我的小工".to_string();
        stale.avatar_path = Some("avatars/worker.png".to_string());
        stale.api_config_ids = vec!["api-x".to_string()];
        stale.permission_control = AgentPermissionControl::default();
        stale.private_memory_enabled = true;
        stale.resident_skill_names = vec!["不该生效的技能".to_string()];

        let merged = merge_agents_with_built_in(vec![stale]);
        let worker = merged
            .iter()
            .find(|agent| agent.id == DEPUTY_AGENT_ID)
            .expect("worker 必须在合并结果里");
        let builtin = default_deputy_agent();

        assert!(worker.is_subagent, "文件缺字段也不能把内置标记盖成 false");
        assert_eq!(worker.system_prompt, builtin.system_prompt);
        assert_eq!(worker.summary, builtin.summary);
        assert_eq!(worker.permission_control, builtin.permission_control);
        assert_eq!(worker.private_memory_enabled, builtin.private_memory_enabled);
        assert_eq!(worker.memory_recall_mode, builtin.memory_recall_mode);
        assert_eq!(worker.resident_skill_names, builtin.resident_skill_names);
        assert_eq!(worker.optional_skill_names, builtin.optional_skill_names);
        assert_eq!(worker.include_system_rules, builtin.include_system_rules);
        assert_eq!(worker.name, "我的小工");
        assert_eq!(worker.avatar_path.as_deref(), Some("avatars/worker.png"));
        assert_eq!(worker.api_config_ids, vec!["api-x".to_string()]);
    }

    /// 写侧白名单：子智能体只有名字/头像/缺省模型差异才算改动过；
    /// 锁定字段被整份 POST 带回差异也不落盘，白名单差异则正常落盘对比。
    #[test]
    fn subagent_persist_should_only_consider_whitelisted_fields() {
        let builtin = default_deputy_agent();

        let mut locked_only = builtin.clone();
        locked_only.system_prompt = "你是谁：你是副手，被整份保存带回来的旧文本".to_string();
        locked_only.summary = "被整份保存带回来的旧摘要".to_string();
        assert!(
            !subagent_whitelist_changed(&locked_only, &builtin),
            "只有锁定字段不同不算改动"
        );

        let mut renamed = builtin.clone();
        renamed.name = "新名字".to_string();
        assert!(
            subagent_whitelist_changed(&renamed, &builtin),
            "改名必须算改动并落盘"
        );

        let persisted = agents_to_persist(&[locked_only]);
        assert!(
            persisted.iter().all(|agent| agent.id != DEPUTY_AGENT_ID),
            "锁定字段差异不能触发落盘: {persisted:?}"
        );
    }

    /// 写缓存也必须过同一道闸门：前端整份 personas 提交上来时，被锁的提示词 / 权限
    /// 不能因为「没写进文件」就在内存缓存里生效——那等于闸门只挡了磁盘、没挡运行。
    #[test]
    fn agents_write_cache_should_not_let_locked_fields_leak_through() {
        let state = config_test_state();
        let mut stale = default_deputy_agent();
        stale.is_subagent = false;
        stale.system_prompt = "你是谁：你是副手，用户改过的旧提示词".to_string();
        stale.permission_control = AgentPermissionControl::default();
        stale.private_memory_enabled = true;
        stale.name = "我的小工".to_string();

        crate::state_write_agents_cached(&state, &[stale]).expect("写入人格");
        let cached = crate::state_read_agents_cached(&state).expect("读缓存");
        let worker = cached
            .iter()
            .find(|agent| agent.id == DEPUTY_AGENT_ID)
            .expect("worker 必须在缓存里");
        let builtin = default_deputy_agent();

        assert!(worker.is_subagent, "文件缺字段不能让缓存里的标记变 false");
        assert_eq!(
            worker.system_prompt, builtin.system_prompt,
            "被锁的提示词不能在缓存里生效"
        );
        assert_eq!(worker.permission_control, builtin.permission_control);
        assert_eq!(worker.private_memory_enabled, builtin.private_memory_enabled);
        assert_eq!(worker.name, "我的小工", "白名单字段仍要保住用户那份");
    }


