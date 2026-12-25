    #[test]
    fn fetch_models_openai_should_read_models_from_base_url() {
        let server = MockServer::start();
        let model_mock = server.mock(|when, then| {
            when.method(GET).path("/models");
            then.status(200).json_body(serde_json::json!({
              "data": [
                { "id": "gpt-4o-mini" },
                { "id": "gpt-4.1-mini" }
              ]
            }));
        });

        let input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: server.base_url(),
            api_key: "test-key".to_string(),
            request_format: RequestFormat::OpenAI,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };

        let rt = test_runtime();
        let models = rt
            .block_on(fetch_models_openai(&input))
            .expect("fetch models from mock");

        model_mock.assert();
        assert_eq!(
            models,
            vec!["gpt-4.1-mini".to_string(), "gpt-4o-mini".to_string()]
        );
    }

    #[test]
    fn fetch_models_openai_should_fallback_to_v1_models() {
        let server = MockServer::start();
        let base_404_mock = server.mock(|when, then| {
            when.method(GET).path("/models");
            then.status(404).body("not found");
        });
        let v1_ok_mock = server.mock(|when, then| {
            when.method(GET).path("/v1/models");
            then.status(200).json_body(serde_json::json!({
              "data": [{ "id": "moonshot-v1-8k" }]
            }));
        });

        let input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: server.base_url(),
            api_key: "test-key".to_string(),
            request_format: RequestFormat::OpenAI,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };

        let rt = test_runtime();
        let models = rt
            .block_on(fetch_models_openai(&input))
            .expect("fallback /v1/models should succeed");

        base_404_mock.assert();
        v1_ok_mock.assert();
        assert_eq!(models, vec!["moonshot-v1-8k".to_string()]);
    }

    #[test]
    fn model_refresh_strategies_should_prefer_native_provider_from_format() {
        let input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: "https://generativelanguage.googleapis.com".to_string(),
            api_key: "test-key".to_string(),
            request_format: RequestFormat::Gemini,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };

        assert_eq!(
            model_refresh_strategies(&input),
            vec![
                ModelRefreshStrategy::GeminiNative,
                ModelRefreshStrategy::OpenAi,
                ModelRefreshStrategy::AnthropicNative,
                ModelRefreshStrategy::GenaiAdapter(genai::adapter::AdapterKind::Gemini),
            ]
        );
    }

    #[test]
    fn model_refresh_strategies_should_infer_native_provider_for_auto_base_url() {
        let input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: "https://api.anthropic.com".to_string(),
            api_key: "test-key".to_string(),
            request_format: RequestFormat::Auto,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };

        assert_eq!(
            model_refresh_strategies(&input),
            vec![
                ModelRefreshStrategy::AnthropicNative,
                ModelRefreshStrategy::OpenAi,
                ModelRefreshStrategy::GeminiNative,
            ]
        );
    }

    #[test]
    fn model_refresh_strategies_should_only_use_codex_builtin_when_selected_or_inferred() {
        let codex_input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: DEFAULT_CODEX_BASE_URL.to_string(),
            api_key: String::new(),
            request_format: RequestFormat::Auto,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };
        let openai_input = RefreshModelsInput {
            login_provider: String::new(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: "test-key".to_string(),
            request_format: RequestFormat::OpenAI,
            provider_id: None,
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
        };

        assert!(
            model_refresh_strategies(&codex_input).contains(&ModelRefreshStrategy::CodexBuiltin)
        );
        assert!(
            !model_refresh_strategies(&openai_input).contains(&ModelRefreshStrategy::CodexBuiltin)
        );
    }

    fn test_codex_jwt(payload: serde_json::Value) -> String {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
        let body = URL_SAFE_NO_PAD.encode(payload.to_string());
        format!("{header}.{body}.signature")
    }

    #[test]
    fn codex_parse_local_auth_file_should_read_nested_tokens() {
        let temp_root = std::env::temp_dir().join(format!("easy-call-ai-codex-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_root).expect("create temp dir");
        let path = temp_root.join("auth.json");
        let access_token = test_codex_jwt(serde_json::json!({
            "exp": 2000000000,
            "email": "access@example.com",
            "chatgpt_account_id": "acc-from-access"
        }));
        let id_token = test_codex_jwt(serde_json::json!({
            "email": "id@example.com",
            "chatgpt_account_id": "acc-from-id"
        }));
        std::fs::write(
            &path,
            serde_json::json!({
                "tokens": {
                    "access_token": access_token,
                    "refresh_token": "refresh-nested",
                    "id_token": id_token
                }
            })
            .to_string(),
        )
        .expect("write auth file");

        let credential =
            codex_parse_local_auth_file(path.to_string_lossy().as_ref()).expect("parse nested auth");

        let _ = std::fs::remove_dir_all(&temp_root);
        assert_eq!(credential.refresh_token, "refresh-nested");
        assert_eq!(credential.account_id, "acc-from-id");
        assert_eq!(credential.email, "id@example.com");
        assert_eq!(credential.expires_at_ms, 2_000_000_000_000);
    }

    #[test]
    fn codex_parse_local_auth_file_should_read_flat_tokens() {
        let temp_root = std::env::temp_dir().join(format!("easy-call-ai-codex-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_root).expect("create temp dir");
        let path = temp_root.join("auth.json");
        let access_token = test_codex_jwt(serde_json::json!({
            "exp": 1990000000,
            "email": "access@example.com",
            "chatgpt_account_id": "acc-from-access"
        }));
        std::fs::write(
            &path,
            serde_json::json!({
                "access_token": access_token,
                "refresh_token": "refresh-flat",
                "account_id": "acc-flat",
                "email": "flat@example.com",
                "expired": "2033-05-18T03:33:20Z",
                "type": "codex"
            })
            .to_string(),
        )
        .expect("write auth file");

        let credential =
            codex_parse_local_auth_file(path.to_string_lossy().as_ref()).expect("parse flat auth");

        let _ = std::fs::remove_dir_all(&temp_root);
        assert_eq!(credential.refresh_token, "refresh-flat");
        assert_eq!(credential.account_id, "acc-flat");
        assert_eq!(credential.email, "flat@example.com");
        assert_eq!(credential.expires_at_ms, 2_000_000_000_000);
    }

    #[test]
    fn update_guard_release_should_drop_cancel_token() {
        {
            let _guard =
                UpdateInProgressGuard::acquire().expect("测试前提：没有其他更新任务在跑");
            request_update_cancel();
            assert!(is_update_cancel_requested(), "置位后应读到取消中");
        }
        assert!(
            !is_update_cancel_requested(),
            "更新任务结束后不应还认为在取消中"
        );
        assert!(
            UpdateInProgressGuard::acquire().is_ok(),
            "任务结束后应能重新开始下一次更新"
        );
    }

    #[test]
    fn verify_staging_files_should_accept_when_target_exe_present() {
        let temp_root = std::env::temp_dir().join(format!("easy-call-ai-updater-{}", Uuid::new_v4()));
        let staging_dir = temp_root.join("staging");
        std::fs::create_dir_all(staging_dir.join("config")).expect("create staging dir");
        std::fs::write(staging_dir.join("P-ai.exe"), b"exe").expect("write exe");
        std::fs::write(staging_dir.join("config").join("app.json"), b"{}")
            .expect("write config");

        let relative_files = vec![PathBuf::from("P-ai.exe"), PathBuf::from("config/app.json")];

        let result = verify_staging_files(&staging_dir, &relative_files, "P-ai.exe");

        let _ = std::fs::remove_dir_all(&temp_root);
        assert!(result.is_ok());
    }

    #[test]
    fn verify_staging_files_should_reject_missing_target_exe() {
        let temp_root = std::env::temp_dir().join(format!("easy-call-ai-updater-{}", Uuid::new_v4()));
        let staging_dir = temp_root.join("staging");
        std::fs::create_dir_all(&staging_dir).expect("create staging dir");
        std::fs::write(staging_dir.join("README.txt"), b"missing exe").expect("write readme");

        let relative_files = vec![PathBuf::from("README.txt")];

        let result = verify_staging_files(&staging_dir, &relative_files, "P-ai.exe");

        let _ = std::fs::remove_dir_all(&temp_root);
        assert_eq!(
            result.expect_err("missing target exe should fail"),
            "更新包缺少主程序文件：P-ai.exe"
        );
    }

    #[test]
    fn cleanup_portable_update_temp_artifacts_should_keep_backups_and_log() {
        let temp_root = std::env::temp_dir().join(format!("easy-call-ai-updater-{}", Uuid::new_v4()));
        let backups_dir = temp_root.join("backups");
        let staging_dir = temp_root.join("staging-0.9.9");
        std::fs::create_dir_all(&backups_dir).expect("create backups dir");
        std::fs::create_dir_all(&staging_dir).expect("create staging dir");
        std::fs::write(temp_root.join("p-ai-portable-0.9.9.zip"), b"zip").expect("write zip");
        std::fs::write(temp_root.join("portable-helper-test.exe"), b"helper").expect("write helper");
        std::fs::write(temp_root.join("portable-plan-test.json"), b"{}").expect("write plan");
        std::fs::write(temp_root.join("portable-update.log"), b"log").expect("write log");
        std::fs::write(temp_root.join("other-file.tmp"), b"tmp").expect("write other file");

        cleanup_portable_update_temp_artifacts(&temp_root);

        assert!(backups_dir.exists());
        assert!(temp_root.join("portable-update.log").exists());
        assert!(temp_root.join("other-file.tmp").exists());
        assert!(!staging_dir.exists());
        assert!(!temp_root.join("p-ai-portable-0.9.9.zip").exists());
        assert!(!temp_root.join("portable-helper-test.exe").exists());
        assert!(!temp_root.join("portable-plan-test.json").exists());

        let _ = std::fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn github_auto_update_cooldown_active_should_only_block_within_window() {
        let now = now_utc();
        assert!(!github_auto_update_cooldown_active(None, now));
        assert!(github_auto_update_cooldown_active(
            Some(now - time::Duration::hours(GITHUB_AUTO_UPDATE_COOLDOWN_HOURS - 1)),
            now,
        ));
        assert!(!github_auto_update_cooldown_active(
            Some(now - time::Duration::hours(GITHUB_AUTO_UPDATE_COOLDOWN_HOURS)),
            now,
        ));
    }

    #[test]
    fn skipped_auto_update_result_should_use_current_version_and_report_no_update() {
        let result = build_skipped_auto_update_result(UpdateRuntimeKind::Portable);

        assert_eq!(result.current_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(result.latest_version, env!("CARGO_PKG_VERSION"));
        assert!(!result.has_update);
        assert_eq!(result.update_source, "cooldown");
        assert_eq!(result.runtime_kind, "portable");
    }

    #[test]
    fn conversation_todo_replace_should_store_next_step_and_clear_when_done() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-todo-a".to_string();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: conversation_id.clone(),
            title: "todo".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now,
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
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let stored = conversation_todo_replace(
            &state,
            &conversation_id,
            vec![
                ConversationTodoItem {
                    content: "Add todo MCP server".to_string(),
                    status: "in_progress".to_string(),
                },
                ConversationTodoItem {
                    content: "Run cargo check".to_string(),
                    status: "pending".to_string(),
                },
            ],
        )
        .expect("store todos");

        assert_eq!(stored.len(), 2);
        let receipt = todo_response_text(&stored, true, true);
        assert_eq!(receipt, "任务清单已展示（共 2 步）。");
        assert!(!receipt.contains("Add todo MCP server"));
        assert_eq!(
            conversation_todo_list(&state, &conversation_id)
                .expect("read todos")
                .len(),
            2
        );

        let cleared = conversation_todo_replace(
            &state,
            &conversation_id,
            vec![
                ConversationTodoItem {
                    content: "Add todo MCP server".to_string(),
                    status: "completed".to_string(),
                },
                ConversationTodoItem {
                    content: "Run cargo check".to_string(),
                    status: "completed".to_string(),
                },
            ],
        )
        .expect("clear todos");

        assert!(cleared.is_empty());
        let done_receipt = todo_response_text(
            &[
                ConversationTodoItem {
                    content: "Add todo MCP server".to_string(),
                    status: "completed".to_string(),
                },
                ConversationTodoItem {
                    content: "Run cargo check".to_string(),
                    status: "completed".to_string(),
                },
            ],
            false,
            true,
        );
        assert!(done_receipt.contains("清单已全部完成（2/2），界面已收起"));
        assert!(done_receipt.contains("wrap_up"));
        assert!(
            conversation_todo_list(&state, &conversation_id)
                .expect("read cleared todos")
                .is_empty()
        );
    }

    #[test]
    fn builtin_todo_should_support_create_advance_done_start_and_finish_receipts() {
        let state = test_chat_runtime_state();
        let conversation_id = "conv-todo-lifecycle".to_string();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: conversation_id.clone(),
            title: "todo-lifecycle".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now,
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
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None,
            team: TeamState::default(),
            last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let session_id = format!("{DEFAULT_AGENT_ID}::{conversation_id}");
        let empty_advance_err = builtin_todo(
            &state,
            &session_id,
            TodoWriteRequest {
                todos: None,
                advance: Some(true),
                done: None,
                start: None,
            },
        )
        .expect_err("advance without list must fail");
        assert!(empty_advance_err.contains("请先传入 todos"));

        let create_receipt = builtin_todo(
            &state,
            &session_id,
            TodoWriteRequest {
                todos: Some(vec![
                    TodoWireItem {
                        content: "读取配置".to_string(),
                        status: "in_progress".to_string(),
                    },
                    TodoWireItem {
                        content: "修改逻辑".to_string(),
                        status: "pending".to_string(),
                    },
                    TodoWireItem {
                        content: "运行测试".to_string(),
                        status: "pending".to_string(),
                    },
                ]),
                advance: None,
                done: None,
                start: None,
            },
        )
        .expect("create todo list");
        assert_eq!(create_receipt, "任务清单已展示（共 3 步）。");

        let advance_receipt = builtin_todo(
            &state,
            &session_id,
            TodoWriteRequest {
                todos: None,
                advance: Some(true),
                done: None,
                start: None,
            },
        )
        .expect("advance to step 2");
        assert_eq!(advance_receipt, "清单已更新：第 2/3 步进行中（已完成 1/3）。");

        let stored_step2 = get_conversation_runtime_todos(&state, &conversation_id)
            .expect("read step 2 todos");
        assert_eq!(stored_step2[0].status, "completed");
        assert_eq!(stored_step2[1].status, "in_progress");
        assert_eq!(stored_step2[2].status, "pending");

        let jump_receipt = builtin_todo(
            &state,
            &session_id,
            TodoWriteRequest {
                todos: None,
                advance: None,
                done: Some(vec![2]),
                start: Some(3),
            },
        )
        .expect("jump to step 3");
        assert_eq!(jump_receipt, "清单已更新：第 3/3 步进行中（已完成 2/3）。");

        let finish_receipt = builtin_todo(
            &state,
            &session_id,
            TodoWriteRequest {
                todos: None,
                advance: Some(true),
                done: None,
                start: None,
            },
        )
        .expect("advance final step to completion");
        assert!(finish_receipt.contains("清单已全部完成（3/3），界面已收起"));
        assert!(
            get_conversation_runtime_todos(&state, &conversation_id)
                .expect("read completed todos")
                .is_empty()
        );
    }

    #[test]
    fn builtin_wrap_up_should_clear_runtime_todos_and_return_card_receipt() {
        let state = test_chat_runtime_state();
        let conversation_id = "conv-wrap-up".to_string();
        let now = now_iso();
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: conversation_id.clone(),
            title: "wrap_up".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now,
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
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None,
            team: TeamState::default(),
            last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        set_conversation_runtime_todos(
            &state,
            &conversation_id,
            vec![ConversationTodoItem {
                content: "检查改动".to_string(),
                status: "in_progress".to_string(),
            }],
        )
        .expect("seed runtime todos");

        let session_id = format!("{DEFAULT_AGENT_ID}::{conversation_id}");
        let card_receipt = builtin_wrap_up(
            &state,
            &session_id,
            WrapUpRequest {
                recap: "已完成检查，还有 2 条分支待处理。".to_string(),
                ask: Some("先处理哪一条？".to_string()),
                actions: Some(vec!["先看 A".to_string(), "先看 B".to_string()]),
            },
        )
        .expect("wrap_up with card");
        assert!(card_receipt.contains("已展示在下一步卡片中"));
        assert!(card_receipt.contains("不要在正文里重复提问或复述选项"));
        assert!(card_receipt.contains("最后一段话写出它"));
        assert!(
            get_conversation_runtime_todos(&state, &conversation_id)
                .expect("read todos after wrap_up")
                .is_empty()
        );

        let status_only_receipt = builtin_wrap_up(
            &state,
            &session_id,
            WrapUpRequest {
                recap: "全部完成并验证通过。".to_string(),
                ask: None,
                actions: None,
            },
        )
        .expect("wrap_up without card");
        assert!(status_only_receipt.contains("界面不绘制下一步卡片"));
        assert!(status_only_receipt.contains("最后一段话写出它"));
    }

    #[test]
    fn builtin_mark_chapter_should_validate_persist_metadata_and_load_until_target() {
        let state = test_chat_runtime_state();
        let conversation_id = "conv-mark-chapter".to_string();
        let mut data = AppData::default();
        let messages = (1..=6)
            .map(|idx| ChatMessage {
                id: format!("msg-{idx}"),
                role: if idx % 2 == 1 { "user" } else { "assistant" }.to_string(),
                created_at: format!("2026-04-16T00:00:0{idx}Z"),
                speaker_agent_id: None,
                parts: vec![MessagePart::Text {
                    text: format!("message {idx}"),
                    reasoning_content: None,
                }],
                extra_text_blocks: Vec::new(),
                provider_meta: None,
                tool_call: None,
                mcp_call: None,
                meme_annotations: None,
            })
            .collect::<Vec<_>>();
        data.conversations.push(Conversation {
            id: conversation_id.clone(),
            short_id: None,
            title: "mark_chapter".to_string(),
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
            shell_workspaces: Vec::new(),
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages,
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            active_goal: None,
            team: TeamState::default(),
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            last_error: None,
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let session_id = format!("{DEFAULT_AGENT_ID}::{conversation_id}");
        let ok = builtin_mark_chapter(
            &state,
            &session_id,
            MarkChapterRequest {
                title: "代码调研".to_string(),
                summary: Some("定位时间线与元数据读写路径".to_string()),
            },
        )
        .expect("valid mark_chapter");
        assert_eq!(ok, "ok");

        assert!(builtin_mark_chapter(
            &state,
            &session_id,
            MarkChapterRequest {
                title: "   ".to_string(),
                summary: None,
            },
        )
        .is_err());

        assert!(builtin_mark_chapter(
            &state,
            &session_id,
            MarkChapterRequest {
                title: "a".repeat(41),
                summary: None,
            },
        )
        .is_err());

        let persisted = conversation_service_v2()
            .append_conversation_chapter_mark(
                &state,
                &conversation_id,
                ConversationChapterMark {
                    id: "call-ch-4".to_string(),
                    message_id: "msg-4".to_string(),
                    title: "收口验证".to_string(),
                    summary: None,
                    created_at: "2026-04-16T00:00:04Z".to_string(),
                    message_sequence: None,
                },
            )
            .expect("append later chapter mark first");
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].message_sequence, Some(3));

        let persisted = conversation_service_v2()
            .append_conversation_chapter_mark(
                &state,
                &conversation_id,
                ConversationChapterMark {
                    id: "call-ch-1".to_string(),
                    message_id: "msg-2".to_string(),
                    title: "代码调研".to_string(),
                    summary: Some("定位时间线与元数据读写路径".to_string()),
                    created_at: "2026-04-16T00:00:02Z".to_string(),
                    message_sequence: None,
                },
            )
            .expect("append earlier chapter mark second");
        assert_eq!(persisted.len(), 2);
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read meta");
        assert_eq!(meta.chapters.len(), 2);
        assert_eq!(meta.chapters[0].title, "代码调研");
        assert_eq!(meta.chapters[0].message_id, "msg-2");
        assert_eq!(meta.chapters[0].message_sequence, Some(1));
        assert_eq!(meta.chapters[1].title, "收口验证");
        assert_eq!(meta.chapters[1].message_id, "msg-4");
        assert_eq!(meta.chapters[1].message_sequence, Some(3));

        let page = conversation_service_v2()
            .get_messages_before_until_target(&state, &conversation_id, "msg-5", "msg-2")
            .expect("load until msg-2");
        let loaded_ids: Vec<&str> = page.messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(loaded_ids, vec!["msg-2", "msg-3", "msg-4"]);
        assert!(page.has_more);

        let page_to_first = conversation_service_v2()
            .get_messages_before_until_target(&state, &conversation_id, "msg-5", "msg-1")
            .expect("load until msg-1");
        let first_ids: Vec<&str> = page_to_first.messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(first_ids, vec!["msg-1", "msg-2", "msg-3", "msg-4"]);
        assert!(!page_to_first.has_more);

        // 压缩消息自动生成指向压缩条的章节标记，摘要正文作为 summary
        let compaction_msg = ChatMessage {
            id: "msg-compaction-1".to_string(),
            role: "user".to_string(),
            created_at: "2026-04-16T00:01:00Z".to_string(),
            speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "## 摘要说明\n\n- 自动整理\n\n## 摘要正文\n\n已完成时间线与章节目录接入。".to_string(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: Some(serde_json::json!({
                "message_meta": {
                    "kind": "context_compaction",
                    "title": "阶段一整理"
                }
            })),
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };
        let extracted = extract_chapter_marks_from_message(&compaction_msg);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].message_id, "msg-compaction-1");
        assert_eq!(extracted[0].title, "阶段一整理");
        assert_eq!(
            extracted[0].summary.as_deref(),
            Some("已完成时间线与章节目录接入。")
        );

        // 撤回 msg-2 及之后的消息后，锚定在 msg-2 的章节标记应被清理
        let _ = conversation_service_v2()
            .rewind_conversation_from_message(
                &state,
                &RewindConversationInput {
                    session: SessionSelector {
                        api_config_id: None,
                        agent_id: DEFAULT_AGENT_ID.to_string(),
                        conversation_id: Some(conversation_id.clone()),
                    },
                    message_id: "msg-2".to_string(),
                    undo_apply_patch: false,
                },
                "msg-2",
                &std::time::Instant::now(),
            )
            .expect("rewind from msg-2");
        let meta_after_rewind = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read meta after rewind");
        assert!(meta_after_rewind.chapters.is_empty());
    }

    #[test]
    fn todo_items_normalized_from_tool_args_should_trim_and_validate() {
        let items = todo_items_normalized_from_tool_args(
            r#"{
                "todos": [
                    { "content": "  第一步  ", "status": "IN_PROGRESS" },
                    { "content": " 第二步 ", "status": "pending" }
                ]
            }"#,
        )
        .expect("normalize todo args");

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].content, "第一步");
        assert_eq!(items[0].status, "in_progress");
        assert_eq!(items[1].content, "第二步");
        assert_eq!(items[1].status, "pending");
    }

    #[test]
    fn todo_items_normalized_from_tool_args_should_reject_multiple_in_progress() {
        let err = todo_items_normalized_from_tool_args(
            r#"{
                "todos": [
                    { "content": "第一步", "status": "in_progress" },
                    { "content": "第二步", "status": "in_progress" }
                ]
            }"#,
        )
        .expect_err("multiple in_progress should fail");

        assert_eq!(err, "todo 同时只能有一个 in_progress");
    }

    #[test]
    fn rewind_conversation_should_not_replay_todo_tool_history() {
        let state = test_chat_runtime_state();
        let conversation_id = "conv-rewind-todo-history".to_string();
        let now = now_iso();
        let mut mixed_call_message = test_text_message("assistant", "", "2026-04-16T00:00:02Z");
        mixed_call_message.id = "msg-2".to_string();
        mixed_call_message.tool_call = Some(vec![serde_json::json!({
            "role": "assistant",
            "content": "",
            "tool_calls": [{
                "id": "call-mixed",
                "type": "function",
                "function": {
                    "name": "update_todo",
                    "arguments": "{\"todos\":[{\"content\":\"重排\",\"status\":\"in_progress\"}],\"advance\":true}"
                }
            }]
        })]);
        let mut first_message = test_text_message("user", "先做一步", "2026-04-16T00:00:01Z");
        first_message.id = "msg-1".to_string();
        let mut target_message = test_text_message("user", "重来", "2026-04-16T00:00:03Z");
        target_message.id = "msg-3".to_string();
        let mut tail_message = test_text_message("assistant", "收到", "2026-04-16T00:00:04Z");
        tail_message.id = "msg-4".to_string();

        let mut conversation = test_active_conversation_with_messages(
            vec![first_message, mixed_call_message, target_message, tail_message],
            Some(now),
        );
        conversation.id = conversation_id.clone();
        conversation.current_todos = vec![ConversationTodoItem {
            content: "旧步骤".to_string(),
            status: "in_progress".to_string(),
        }];
        let mut data = AppData::default();
        data.conversations.push(conversation);
        state_write_app_data_cached(&state, &data).expect("write app data");

        let result = conversation_service_v2()
            .rewind_conversation_from_message(
                &state,
                &RewindConversationInput {
                    session: SessionSelector {
                        api_config_id: None,
                        agent_id: DEFAULT_AGENT_ID.to_string(),
                        conversation_id: Some(conversation_id.clone()),
                    },
                    message_id: "msg-3".to_string(),
                    undo_apply_patch: false,
                },
                "msg-3",
                &std::time::Instant::now(),
            )
            .expect("历史里的坏 update_todo 调用不应阻塞撤回");

        assert_eq!(result.removed_count, 2);
        let meta = conversation_service_v2()
            .get_conversation_meta(&state, &conversation_id)
            .expect("read meta after rewind");
        assert!(meta.current_todos.is_empty(), "撤回后遗留待办应清空");
    }

    #[test]
    fn build_compaction_message_should_not_include_todo_snapshot_or_user_profile_section() {
        let message = build_compaction_message(
            "这里是压缩摘要",
            Some("当前标题"),
            "manual",
            Some("用户：继续推进\n助手甲：我来接着处理"),
            &[],
        );
        let text = message
            .parts
            .iter()
            .find_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .expect("compaction text");

        assert!(!text.contains("当前会话标题："));
        assert!(!text.contains("当前标题"));
        assert!(!text.contains("## 用户画像"));
        assert!(text.contains("## 摘要说明"));
        assert!(text.contains("## 摘要正文"));
        assert!(text.contains("## 保留对话"));
        assert!(!text.contains("## Current Todo List"));
        assert!(text.contains("用户：继续推进\n助手甲：我来接着处理"));
    }

    #[test]
    fn build_compaction_message_should_keep_blank_line_before_active_plans() {
        let message = build_compaction_message(
            "这里是压缩摘要\n\n<active_plans>\n<active_plan index=\"1\">\n执行计划\n</active_plan>\n</active_plans>",
            Some("计划标题"),
            "manual",
            None,
            &[],
        );
        let text = message
            .parts
            .iter()
            .find_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .expect("compaction text");

        assert!(text.contains("这里是压缩摘要\n\n<active_plans>"));
        let provider_meta = message.provider_meta.expect("provider meta");
        let schema_version = provider_meta
            .get("message_meta")
            .and_then(|value| value.get("schemaVersion"))
            .and_then(Value::as_u64);
        assert_eq!(schema_version, Some(SUMMARY_CONTEXT_MESSAGE_SCHEMA_VERSION));
    }

    #[test]
    fn build_compaction_preserved_dialogue_block_should_use_token_budget_and_skip_compaction() {
        let now = now_iso();
        let long_middle = "中间消息".repeat(200);
        let latest_user = "最后一条用户消息";
        let latest_assistant = "最后一条助手消息";
        let latest_user_line = format!("用户：{latest_user}");
        let latest_assistant_line = format!("助手：{latest_assistant}");
        let budget = estimated_tokens_for_text(&latest_user_line).ceil() as usize
            + estimated_tokens_for_text(&latest_assistant_line).ceil() as usize
            + estimated_tokens_for_text("\n").ceil() as usize;
        let conversation = Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conversation-token-budget".to_string(),
            title: "token budget".to_string(),
            agent_id: DEFAULT_AGENT_ID.to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now.clone(),
            updated_at: now.clone(),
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
            messages: vec![
                ChatMessage {
                    id: Uuid::new_v4().to_string(),
                    role: "user".to_string(),
                    created_at: now.clone(),
                    speaker_agent_id: Some(SYSTEM_PERSONA_ID.to_string()),
                    parts: vec![MessagePart::Text {
                        text: "[上下文整理]\n旧摘要".to_string(),
                reasoning_content: None,
            }],
                    extra_text_blocks: Vec::new(),
                    provider_meta: Some(serde_json::json!({
                        "message_meta": {
                            "kind": "context_compaction",
                            "scene": "compaction",
                            "reason": "manual"
                        }
                    })),
                    tool_call: None,
                    mcp_call: None,
                meme_annotations: None,
                },
                ChatMessage {
                    id: Uuid::new_v4().to_string(),
                    role: "user".to_string(),
                    created_at: now.clone(),
                    speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
                    parts: vec![MessagePart::Text {
                        text: long_middle.clone(),
                reasoning_content: None,
            }],
                    extra_text_blocks: Vec::new(),
                    provider_meta: None,
                    tool_call: None,
                    mcp_call: None,
                meme_annotations: None,
                },
                ChatMessage {
                    id: Uuid::new_v4().to_string(),
                    role: "user".to_string(),
                    created_at: now.clone(),
                    speaker_agent_id: Some(USER_PERSONA_ID.to_string()),
                    parts: vec![MessagePart::Text {
                        text: latest_user.to_string(),
                reasoning_content: None,
            }],
                    extra_text_blocks: Vec::new(),
                    provider_meta: None,
                    tool_call: None,
                    mcp_call: None,
                meme_annotations: None,
                },
                ChatMessage {
                    id: Uuid::new_v4().to_string(),
                    role: "assistant".to_string(),
                    created_at: now,
                    speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
                    parts: vec![MessagePart::Text {
                        text: latest_assistant.to_string(),
                reasoning_content: None,
            }],
                    extra_text_blocks: Vec::new(),
                    provider_meta: None,
                    tool_call: None,
                    mcp_call: None,
                meme_annotations: None,
                },
            ],
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        };

        let preserved = collect_block_preserved_dialogue(
            &conversation.messages,
            "用户",
            "助手",
            PreservedDialogueBudget::Tokens(budget),
        );

        assert!(preserved.contains("用户：最后一条用户消息"));
        assert!(preserved.contains("助手：最后一条助手消息"));
        assert!(!preserved.contains(&long_middle));
        assert!(!preserved.contains("旧摘要"));
    }

    #[test]
    fn compaction_message_plain_text_should_keep_assistant_tool_round_text_before_final_text() {
        let now = now_iso();
        let message = ChatMessage {
            id: "assistant-with-tool-round-text".to_string(),
            role: "assistant".to_string(),
            created_at: now,
            speaker_agent_id: Some(DEFAULT_AGENT_ID.to_string()),
            parts: vec![MessagePart::Text {
                text: "问题出在默认配置没有同步更新。".to_string(),
                reasoning_content: Some("这是最终答复思维内容，不应进入保留对话。".to_string()),
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: Some(vec![
                serde_json::json!({
                    "role": "assistant",
                    "content": "我先读取配置文件。",
                    "reasoning_content": "先检查配置文件。",
                    "tool_calls": [{
                        "id": "call-1",
                        "type": "function",
                        "function": {
                            "name": "read_file",
                            "arguments": "{\"path\":\"config.toml\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call-1",
                    "content": "不应保留的配置文件工具结果"
                }),
                serde_json::json!({
                    "role": "assistant",
                    "content": "接着检查默认值。",
                    "reasoning_content": "继续搜索默认实现。",
                    "tool_calls": [{
                        "id": "call-2",
                        "type": "function",
                        "function": {
                            "name": "search",
                            "arguments": "{\"query\":\"Default\"}"
                        }
                    }]
                }),
                serde_json::json!({
                    "role": "tool",
                    "tool_call_id": "call-2",
                    "content": "不应保留的搜索工具结果"
                }),
            ]),
            mcp_call: None,
            meme_annotations: None,
        };

        let text = archive_pipeline_message_plain_text(&message);

        assert_eq!(
            text,
            "我先读取配置文件。 接着检查默认值。 问题出在默认配置没有同步更新。"
        );
        assert!(!text.contains("工具结果"));
        assert!(!text.contains("思维内容"));
        assert!(!text.contains("read_file"));
    }

    #[test]
    fn native_notification_text_excerpt_should_trim_blank_lines_and_limit_length() {
        let text = "\n  第一行  \n\n 第二行 \n";
        assert_eq!(native_notification_text_excerpt(text, 80), "第一行\n第二行");

        let truncated = native_notification_text_excerpt("123456", 4);
        assert_eq!(truncated, "1234...");
    }

    #[test]
    fn read_avatar_data_url_should_return_svg_bytes_without_decoding() {
        let state = config_test_state();
        let avatars_dir = avatar_storage_dir(&state).expect("avatar dir");
        std::fs::create_dir_all(&avatars_dir).expect("create avatars dir");
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 96 96\"><circle cx=\"48\" cy=\"48\" r=\"36\" fill=\"#3355ff\"/></svg>";
        std::fs::write(avatars_dir.join("agent-svg.svg"), svg.as_bytes()).expect("write svg avatar");

        let output = read_avatar_data_url_inner(
            AvatarDataPathInput {
                path: "avatars/agent-svg.svg".to_string(),
            },
            &state,
        )
        .expect("read svg avatar");

        let encoded = output
            .data_url
            .strip_prefix("data:image/svg+xml;base64,")
            .expect("svg avatar should keep svg mime");
        let decoded = B64.decode(encoded).expect("decode avatar base64");
        assert_eq!(decoded, svg.as_bytes(), "SVG 头像必须按原始字节返回");
    }

    #[test]
    fn read_avatar_data_url_should_reject_unknown_extension() {
        let state = config_test_state();
        let avatars_dir = avatar_storage_dir(&state).expect("avatar dir");
        std::fs::create_dir_all(&avatars_dir).expect("create avatars dir");
        std::fs::write(avatars_dir.join("agent-photo.jpg"), b"not an avatar").expect("write jpg avatar");

        let error = read_avatar_data_url_inner(
            AvatarDataPathInput {
                path: "avatars/agent-photo.jpg".to_string(),
            },
            &state,
        )
        .expect_err("jpg avatar should be rejected");
        assert!(
            error.contains("only .webp/.png/.svg"),
            "报错文案应带新的合法类型：{error}"
        );
    }

    #[test]
    fn config_tool_agent_save_should_enqueue_avatar_generation_for_agent_without_avatar() {
        let state = config_test_state();
        let agent_id = format!("agent-avatar-hook-{}", Uuid::new_v4());
        let command = format!("agent new {agent_id} 我是设定");
        let agent_payload = serde_json::json!({ "id": agent_id, "avatarPath": null });

        config_tool_agent_avatar_schedule(&state, &command, &agent_payload);
        assert!(
            agent_avatar_generation_test_queued()
                .lock()
                .expect("lock queued")
                .iter()
                .any(|id| id == &agent_id),
            "config 工具写出的无人像人格应该入队"
        );

        let with_avatar_id = format!("agent-avatar-existing-{}", Uuid::new_v4());
        config_tool_agent_avatar_schedule(
            &state,
            "agent update whatever agent.json",
            &serde_json::json!({ "id": with_avatar_id, "avatarPath": "avatars/agent-x.webp" }),
        );
        assert!(
            !agent_avatar_generation_test_queued()
                .lock()
                .expect("lock queued")
                .iter()
                .any(|id| id == &with_avatar_id),
            "已有头像的人格不入队"
        );

        let readonly_id = format!("agent-avatar-readonly-{}", Uuid::new_v4());
        config_tool_agent_avatar_schedule(
            &state,
            "agent get whoever",
            &serde_json::json!({ "id": readonly_id }),
        );
        assert!(
            !agent_avatar_generation_test_queued()
                .lock()
                .expect("lock queued")
                .iter()
                .any(|id| id == &readonly_id),
            "只读命令不入队"
        );
    }

    #[test]
    fn save_agents_should_enqueue_avatar_generation_only_for_agents_without_avatar() {
        let state = config_test_state();
        let with_avatar_id = format!("agent-save-existing-{}", Uuid::new_v4());
        let without_avatar_id = format!("agent-save-missing-{}", Uuid::new_v4());
        let make_agent = |id: &str, avatar: Option<String>, is_built_in_user: bool| AgentProfile {
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "我是设定".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: avatar,
            is_built_in_user,
            ..Default::default()
        };

        save_agents_inner(
            SaveAgentsInput {
                agents: vec![
                    make_agent(&with_avatar_id, Some("avatars/agent-x.webp".to_string()), false),
                    make_agent(&without_avatar_id, None, false),
                    make_agent(USER_PERSONA_ID, None, true),
                ],
            },
            &state,
        )
        .expect("save agents");

        let queued = agent_avatar_generation_test_queued()
            .lock()
            .expect("lock queued");
        assert!(
            queued.contains(&without_avatar_id),
            "保存后没人像的人格应该入队"
        );
        assert!(
            !queued.contains(&with_avatar_id),
            "已有头像的人格不入队"
        );
        assert!(
            !queued.iter().any(|id| id.as_str() == USER_PERSONA_ID),
            "内置用户人格永不入队"
        );
    }

    #[test]
    fn save_agents_should_only_enqueue_avatars_touched_by_this_save() {
        // 前端提交的是全量人格列表。保存一个人格，不能顺带把库里所有缺头像的老人格拉起来，
        // 否则它们逐个串行失败，卡片一张盖一张。
        let state = config_test_state();
        let with_avatar_id = format!("agent-touched-has-avatar-{}", Uuid::new_v4());
        let stale_missing_id = format!("agent-touched-stale-missing-{}", Uuid::new_v4());
        let new_missing_id = format!("agent-touched-new-missing-{}", Uuid::new_v4());
        let make_agent = |id: &str, avatar: Option<String>| AgentProfile {
            id: id.to_string(),
            name: id.to_string(),
            system_prompt: "我是设定".to_string(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            avatar_path: avatar,
            ..Default::default()
        };

        // 先造一版旧库：一个已带头像，一个本来就缺头像。
        save_agents_inner(
            SaveAgentsInput {
                agents: vec![
                    make_agent(&with_avatar_id, Some("avatars/agent-x.webp".to_string())),
                    make_agent(&stale_missing_id, None),
                ],
            },
            &state,
        )
        .expect("seed agents");

        // 第一次保存排出来的那一张，当作已经跑完了。
        agent_avatar_generation_test_finish(&stale_missing_id);

        // 第二次只新增一个人格：那个老缺头像的人格不该被这次保存带起来。
        save_agents_inner(
            SaveAgentsInput {
                agents: vec![
                    make_agent(&with_avatar_id, Some("avatars/agent-x.webp".to_string())),
                    make_agent(&stale_missing_id, None),
                    make_agent(&new_missing_id, None),
                ],
            },
            &state,
        )
        .expect("save agents");

        let queued = agent_avatar_generation_test_queued()
            .lock()
            .expect("lock queued");
        // 按次数断言：队列是进程级共享的，其他用例也在往里写，不能拿全局长度切片。
        let count_of = |id: &str| queued.iter().filter(|entry| **entry == *id).count();
        assert_eq!(
            count_of(&new_missing_id),
            1,
            "这次新增的人格要排队"
        );
        assert_eq!(
            count_of(&stale_missing_id),
            1,
            "老缺头像的人格只在第一次保存时排过一次，这次保存不该再把它拉起来"
        );
        assert_eq!(
            count_of(&with_avatar_id),
            0,
            "已有头像的人格任何时候都不排"
        );
    }

    fn summary_test_agent(id: &str, system_prompt: &str, summary: &str) -> AgentProfile {
        let mut agent = default_agent();
        agent.id = id.to_string();
        agent.name = id.to_string();
        agent.system_prompt = system_prompt.to_string();
        agent.summary = summary.to_string();
        agent
    }

    fn scheduled_summary_generations(agent_id: &str) -> Vec<(String, String, u64)> {
        agent_summary_generation_test_scheduled()
            .lock()
            .expect("lock summary queue")
            .iter()
            .filter(|(entry_id, _, _)| entry_id == agent_id)
            .cloned()
            .collect()
    }

    fn saved_agent_summary(state: &AppState, agent_id: &str) -> String {
        state_read_agents_cached(state)
            .expect("read agents")
            .into_iter()
            .find(|agent| agent.id == agent_id)
            .expect("agent exists")
            .summary
    }

    #[test]
    fn save_agents_should_schedule_summary_generation_only_when_prompt_changes() {
        let state = config_test_state();
        let agent_id = format!("agent-summary-trigger-{}", Uuid::new_v4());

        save_agents_inner(
            SaveAgentsInput {
                agents: vec![summary_test_agent(&agent_id, "旧提示词", "旧摘要")],
            },
            &state,
        )
        .expect("seed agent");
        let queued = scheduled_summary_generations(&agent_id);
        assert_eq!(queued.len(), 1, "新增智能体要排一次摘要生成");
        assert_eq!(queued[0].1, "旧提示词");

        save_agents_inner(
            SaveAgentsInput {
                agents: vec![summary_test_agent(&agent_id, "旧提示词", "旧摘要")],
            },
            &state,
        )
        .expect("save unchanged agent");
        assert_eq!(
            scheduled_summary_generations(&agent_id).len(),
            1,
            "提示词没变不该再排"
        );

        save_agents_inner(
            SaveAgentsInput {
                agents: vec![summary_test_agent(&agent_id, "新提示词", "旧摘要")],
            },
            &state,
        )
        .expect("save changed agent");
        let queued = scheduled_summary_generations(&agent_id);
        assert_eq!(queued.len(), 2, "提示词变了要再排一次");
        assert_eq!(queued[1].1, "新提示词");
    }

    #[test]
    fn agent_summary_generation_should_skip_within_24_hours() {
        let state = config_test_state();
        let agent_id = format!("agent-summary-throttle-recent-{}", Uuid::new_v4());
        state_write_agents_cached(
            &state,
            &[summary_test_agent(&agent_id, "提示词", "旧摘要")],
        )
        .expect("seed agent");
        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_reset_request_count();
        agent_summary_generation_test_set_last_generated(
            &agent_id,
            std::time::Instant::now() - std::time::Duration::from_secs(60 * 60),
        );
        agent_summary_generation_test_set_response(Ok("不该出现的摘要".to_string()));

        let token = agent_summary_generation_next_token(&agent_id).expect("token");
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "提示词",
            token,
        ));

        assert_eq!(
            agent_summary_generation_test_request_count(),
            0,
            "24 小时内连请求都不发"
        );
        assert_eq!(saved_agent_summary(&state, &agent_id), "旧摘要");

        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_clear_last_generated(&agent_id);
    }

    #[test]
    fn agent_summary_generation_should_send_after_24_hours() {
        let state = config_test_state();
        let agent_id = format!("agent-summary-throttle-expired-{}", Uuid::new_v4());
        state_write_agents_cached(
            &state,
            &[summary_test_agent(&agent_id, "提示词", "旧摘要")],
        )
        .expect("seed agent");
        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_reset_request_count();
        agent_summary_generation_test_set_last_generated(
            &agent_id,
            std::time::Instant::now() - std::time::Duration::from_secs(25 * 60 * 60),
        );
        agent_summary_generation_test_set_response(Ok(
            "负责整理文档并生成目录".to_string()
        ));

        let token = agent_summary_generation_next_token(&agent_id).expect("token");
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "提示词",
            token,
        ));

        assert_eq!(
            agent_summary_generation_test_request_count(),
            1,
            "超过 24 小时要重新请求"
        );
        assert_eq!(
            saved_agent_summary(&state, &agent_id),
            "负责整理文档并生成目录"
        );
        assert!(
            agent_summary_generation_test_last_generated(&agent_id).is_some(),
            "成功写回后要记节流时间"
        );

        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_clear_last_generated(&agent_id);
    }

    #[test]
    fn agent_summary_generation_failure_should_keep_old_summary_and_retry() {
        let state = config_test_state();
        let agent_id = format!("agent-summary-failure-{}", Uuid::new_v4());
        save_agents_inner(
            SaveAgentsInput {
                agents: vec![summary_test_agent(&agent_id, "旧提示词", "旧摘要")],
            },
            &state,
        )
        .expect("seed agent");
        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_reset_request_count();
        agent_summary_generation_test_clear_last_generated(&agent_id);
        agent_summary_generation_test_set_response(Err("模拟模型失败".to_string()));

        // 提示词改了，保存本身必须成功；模型失败只发生在后台摘要生成。
        save_agents_inner(
            SaveAgentsInput {
                agents: vec![summary_test_agent(&agent_id, "新提示词", "旧摘要")],
            },
            &state,
        )
        .expect("save must succeed even if summary generation fails");
        let token = scheduled_summary_generations(&agent_id)
            .last()
            .expect("changed prompt should be scheduled")
            .2;
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "新提示词",
            token,
        ));

        assert_eq!(agent_summary_generation_test_request_count(), 1);
        assert_eq!(
            saved_agent_summary(&state, &agent_id),
            "旧摘要",
            "失败必须保留旧摘要"
        );
        assert!(
            agent_summary_generation_test_last_generated(&agent_id).is_none(),
            "失败不记节流时间"
        );

        // 没有节流记录，下一次必须继续尝试。
        agent_summary_generation_test_set_response(Ok("新摘要".to_string()));
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "新提示词",
            token,
        ));

        assert_eq!(
            agent_summary_generation_test_request_count(),
            2,
            "失败后下一次保存要重试"
        );
        assert_eq!(saved_agent_summary(&state, &agent_id), "新摘要");
        assert!(
            agent_summary_generation_test_last_generated(&agent_id).is_some(),
            "成功后才记时间"
        );

        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_clear_last_generated(&agent_id);
    }

    #[test]
    fn agent_summary_generation_should_drop_stale_result_after_newer_save() {
        let state = config_test_state();
        let agent_id = format!("agent-summary-stale-{}", Uuid::new_v4());
        state_write_agents_cached(
            &state,
            &[summary_test_agent(&agent_id, "第二次提示词", "旧摘要")],
        )
        .expect("seed agent");
        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_reset_request_count();
        agent_summary_generation_test_clear_last_generated(&agent_id);
        agent_summary_generation_test_set_response(Ok("过期摘要".to_string()));

        let first_token = agent_summary_generation_next_token(&agent_id).expect("first token");
        let second_token = agent_summary_generation_next_token(&agent_id).expect("second token");

        // 第一次保存的请求晚回来：序号已被第二次保存顶掉，不许发请求、更不许落库。
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "第一次提示词",
            first_token,
        ));
        assert_eq!(
            agent_summary_generation_test_request_count(),
            0,
            "过期序号连请求都不发"
        );
        assert_eq!(saved_agent_summary(&state, &agent_id), "旧摘要");

        agent_summary_generation_test_set_response(Ok("最新摘要".to_string()));
        test_runtime().block_on(run_agent_summary_generation(
            &state,
            &agent_id,
            "第二次提示词",
            second_token,
        ));
        assert_eq!(agent_summary_generation_test_request_count(), 1);
        assert_eq!(saved_agent_summary(&state, &agent_id), "最新摘要");

        agent_summary_generation_test_clear_response();
        agent_summary_generation_test_clear_last_generated(&agent_id);
    }

    #[test]
    fn enqueue_should_drop_duplicate_while_still_running() {
        // 招募时工具排一次、随后的保存又排一次：第二次必须丢掉，
        // 否则它会在生成入口撞上在途凭证，被当成一次「生成失败」推给界面。
        let state = config_test_state();
        let agent_id = format!("agent-avatar-dedup-{}", Uuid::new_v4());
        let count_queued = || {
            agent_avatar_generation_test_queued()
                .lock()
                .expect("lock queued")
                .iter()
                .filter(|id| *id == &agent_id)
                .count()
        };
        enqueue_agent_avatar_generation(&state, &agent_id, AgentAvatarGenerationOrigin::Chat);
        enqueue_agent_avatar_generation(&state, &agent_id, AgentAvatarGenerationOrigin::Config);
        assert_eq!(
            count_queued(),
            1,
            "同一人格在队列或生成中时，后到的入队应该被丢掉"
        );
    }

    #[test]
    fn avatar_generation_should_enqueue_again_after_previous_failures() {
        // 判重只挡「同一时刻」，不作用于「失败之后」：拉黑不许以任何形式回来。
        let state = config_test_state();
        let agent_id = format!("agent-avatar-retry-{}", Uuid::new_v4());
        let count_queued = || {
            agent_avatar_generation_test_queued()
                .lock()
                .expect("lock queued")
                .iter()
                .filter(|id| *id == &agent_id)
                .count()
        };
        let before = count_queued();
        enqueue_agent_avatar_generation(&state, &agent_id, AgentAvatarGenerationOrigin::Chat);
        // 这一张跑完了，结果是一次失败：名额还回去，下一次必须还能真的重跑。
        agent_avatar_generation_test_finish(&agent_id);
        enqueue_agent_avatar_generation(&state, &agent_id, AgentAvatarGenerationOrigin::Config);
        assert_eq!(
            count_queued() - before,
            2,
            "失败结束之后再次入队仍然要真的 spawn，不能变成拉黑"
        );
    }

    #[test]
    fn agent_avatar_prompt_should_use_the_approved_wording() {
        // 三段定稿文案逐字锁定：改写或漏字单测就红。
        assert_eq!(
            AGENT_AVATAR_SVG_CONTENT_PROMPT,
            "请为自己画一张头像，用它来代表你。不用画人脸——一片叶子、一团光、一个符号都行，挑一个你觉得最像自己的东西，画到让人一眼能感到你的性情。"
        );
        assert_eq!(
            AGENT_AVATAR_SVG_FORMAT_PROMPT,
            "输出格式（严格遵守）：\n1. 只输出一个 <svg> 元素，不要 markdown 代码围栏，不要任何解释文字。\n2. viewBox=\"0 0 120 120\"；这是圆形头像，所有图形必须完整落在以 (60,60) 为圆心、半径 56 的圆内，圆外不得有内容。\n3. 这张头像在界面上以 40 像素显示，请按 40 像素的观感来决定形状与笔画粗细，缩小后仍要一眼认得出主体。\n4. 图形必须实心填充，不得只用描边线条。\n5. 不使用文字、不引用外部资源、不包含 script。\n6. 总长度不超过 8KB。"
        );

        // 人格必须进 system 且全文不截断：超出旧版 600 字摘录的长度也要一字不少。
        let persona = format!("我是设定。{}收尾句", "长".repeat(900));
        let prompt = agent_avatar_svg_prepared_prompt(&AgentProfile {
            id: "agent-avatar-prompt".to_string(),
            name: "被折叠的名字".to_string(),
            system_prompt: persona.clone(),
            created_at: "2026-04-15T00:00:00Z".to_string(),
            updated_at: "2026-04-15T00:00:00Z".to_string(),
            summary: "被折叠的简介".to_string(),
            ..Default::default()
        });
        assert_eq!(prompt.preamble, persona, "system 段应等于人格 systemPrompt 全文");
        assert!(
            !prompt.latest_user_text.contains("被折叠的名字")
                && !prompt.latest_user_text.contains("被折叠的简介"),
            "身份已在 system 里，user 段不该重复拼人格名称与简介：{}",
            prompt.latest_user_text
        );
        assert!(
            prompt.latest_user_text.starts_with(AGENT_AVATAR_SVG_CONTENT_PROMPT),
            "user 段应以引导段开头：{}",
            prompt.latest_user_text
        );
        assert!(
            prompt.latest_user_text.ends_with(AGENT_AVATAR_SVG_FORMAT_PROMPT),
            "user 段应以格式段结尾：{}",
            prompt.latest_user_text
        );
        assert_eq!(
            prompt.latest_user_text,
            format!("{AGENT_AVATAR_SVG_CONTENT_PROMPT}\n\n{AGENT_AVATAR_SVG_FORMAT_PROMPT}"),
            "引导在前、格式在后，中间只留一个空行"
        );
    }

    #[test]
    fn sanitize_agent_avatar_svg_should_strip_dangerous_markup() {
        let raw = "好的，这是头像：\n```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 96 96\">\n<defs><linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#ffffff\"/></linearGradient></defs>\n<rect width=\"96\" height=\"96\" fill=\"url(#g)\"/>\n<circle cx=\"48\" cy=\"40\" r=\"18\" fill=\"#3355ff\" onload=\"alert('boom')\"/>\n<script>alert('boom')</script>\n<foreignObject width=\"96\" height=\"96\"><div xmlns=\"http://www.w3.org/1999/xhtml\">x</div></foreignObject>\n<a href=\"https://evil.example/x\"><rect x=\"0\" y=\"0\" width=\"8\" height=\"8\"/></a>\n<image xlink:href=\"http://evil.example/p.png\"/>\n</svg>\n```";
        let sanitized = sanitize_agent_avatar_svg(raw).expect("sanitize svg avatar");

        assert!(sanitized.starts_with("<svg"), "结果必须以 <svg 开头：{sanitized}");
        assert!(sanitized.ends_with("</svg>"), "结果必须以 </svg> 结尾：{sanitized}");
        assert!(!sanitized.contains("script"), "script 应被剥掉：{sanitized}");
        assert!(!sanitized.contains("alert"), "脚本内容应被剥掉：{sanitized}");
        assert!(!sanitized.contains("onload"), "事件属性应被剥掉：{sanitized}");
        assert!(
            !sanitized.to_ascii_lowercase().contains("foreignobject"),
            "foreignObject 应被剥掉：{sanitized}"
        );
        assert!(!sanitized.contains("evil.example"), "外部引用应被剥掉：{sanitized}");
        assert!(sanitized.contains("url(#g)"), "页内渐变引用要保留：{sanitized}");
        assert!(sanitized.contains("id=\"g\""), "渐变定义要保留：{sanitized}");
    }

    #[test]
    fn sanitize_agent_avatar_svg_should_fill_missing_namespace() {
        let sanitized = sanitize_agent_avatar_svg(
            "<svg viewBox=\"0 0 96 96\"><rect width=\"96\" height=\"96\" fill=\"#3355ff\"/></svg>",
        )
        .expect("sanitize svg avatar without xmlns");
        assert!(
            sanitized.contains("xmlns=\"http://www.w3.org/2000/svg\""),
            "缺 xmlns 的 SVG 在 <img> 里渲染不出来，必须补齐：{sanitized}"
        );

        let kept = sanitize_agent_avatar_svg(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 96 96\"><rect width=\"96\" height=\"96\"/></svg>",
        )
        .expect("sanitize svg avatar with xmlns");
        assert_eq!(kept.matches("xmlns=").count(), 1, "已有 xmlns 不应重复添加：{kept}");
    }

    #[test]
    fn sanitize_agent_avatar_svg_should_reject_broken_input() {
        assert!(sanitize_agent_avatar_svg("这是一个人格头像，但我忘了画。").is_err());
        assert!(sanitize_agent_avatar_svg("<html><body>x</body></html>").is_err());
        assert!(sanitize_agent_avatar_svg("<svg><g></svg>").is_err());

        let oversized = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>",
            "<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\"/>".repeat(1000)
        );
        assert!(oversized.len() > AGENT_AVATAR_SVG_MAX_BYTES);
        assert!(sanitize_agent_avatar_svg(&oversized).is_err());
    }

    /// 计划读取通道只给前端卡片用：计划文件被清理掉之后算「没有计划」，
    /// 返回空内容让卡片落到灰色路径，不要把「文件没了」当失败报出去。
    fn plan_read_test_state_with_conversation() -> (AppState, String) {
        let state = test_chat_runtime_state();
        let conversation_id = format!("plan-read-{}", Uuid::new_v4());
        let mut conversation = test_active_conversation_with_messages(Vec::new(), None);
        conversation.id = conversation_id.clone();
        conversation.conversation_kind = CONVERSATION_KIND_CHAT.to_string();
        state_write_conversation_cached(&state, &conversation).expect("write conversation");
        (state, conversation_id)
    }

    #[test]
    fn read_plan_file_content_should_return_empty_when_plan_file_missing() {
        let (state, conversation_id) = plan_read_test_state_with_conversation();
        let missing_path = std::env::temp_dir()
            .join(format!("eca-missing-plan-{}.md", Uuid::new_v4()))
            .to_string_lossy()
            .to_string();

        let result = read_plan_file_content_inner(&conversation_id, &missing_path, &state);

        assert_eq!(result, Ok(String::new()), "计划文件不存在应返回空内容");
    }

    #[test]
    fn read_plan_file_content_should_still_error_on_invalid_plan_path() {
        let (state, conversation_id) = plan_read_test_state_with_conversation();

        // 相对路径不可判存在，维持原来的「plan.path 无效」报错
        let relative = read_plan_file_content_inner(&conversation_id, "plans/missing.md", &state);
        let relative_error = relative.expect_err("相对路径不该被当成文件不存在吞掉");
        assert!(
            relative_error.contains("plan.path"),
            "相对路径应在路径层报错：{relative_error}"
        );

        // 文件存在但不是 .md：扩展名校验照旧报错
        let text_path = std::env::temp_dir().join(format!("eca-plan-{}.txt", Uuid::new_v4()));
        std::fs::write(&text_path, "不是计划文件").expect("write temp file");
        let wrong_extension = read_plan_file_content_inner(
            &conversation_id,
            &text_path.to_string_lossy(),
            &state,
        );
        let _ = std::fs::remove_file(&text_path);
        let extension_error = wrong_extension.expect_err("非 Markdown 扩展名不该被吞掉");
        assert!(
            extension_error.contains(".md"),
            "扩展名错误应在扩展名层报出：{extension_error}"
        );
    }

    /// 事件常量与路由表必须一一对上：改名常量而不改表，会让查表落空、事件静默回退广播。
    /// 这条测试是唯一把「调度侧常量」和「路由侧声明」焊在一起的地方。
    #[test]
    fn chat_window_events_should_be_declared_in_routing_table() {
        for (constant_name, event) in [
            // 第 1 批：流式与轮次
            ("CHAT_ASSISTANT_DELTA_EVENT", CHAT_ASSISTANT_DELTA_EVENT),
            ("CHAT_STREAM_REBIND_REQUIRED_EVENT", CHAT_STREAM_REBIND_REQUIRED_EVENT),
            ("CHAT_QUEUE_SNAPSHOT_EVENT", CHAT_QUEUE_SNAPSHOT_EVENT),
            ("CHAT_ROUND_STARTED_EVENT", CHAT_ROUND_STARTED_EVENT),
            ("CHAT_ROUND_COMPLETED_EVENT", CHAT_ROUND_COMPLETED_EVENT),
            ("CHAT_ROUND_FAILED_EVENT", CHAT_ROUND_FAILED_EVENT),
            ("CHAT_HISTORY_FLUSHED_EVENT", CHAT_HISTORY_FLUSHED_EVENT),
            // 第 2 批：对话页中频事件
            ("MONITOR_CHANGED_EVENT", MONITOR_CHANGED_EVENT),
            ("GOAL_UPDATED_EVENT", GOAL_UPDATED_EVENT),
            ("KANBAN_UPDATED_EVENT", crate::kanban::KANBAN_UPDATED_EVENT),
            ("AGENT_WORK_EVENT_START", AGENT_WORK_EVENT_START),
            ("AGENT_WORK_EVENT_STOP", AGENT_WORK_EVENT_STOP),
            ("CHAT_CONVERSATION_MESSAGE_APPENDED_EVENT", CHAT_CONVERSATION_MESSAGE_APPENDED_EVENT),
            ("CHAT_REWIND_COMPLETED_EVENT", CHAT_REWIND_COMPLETED_EVENT),
        ] {
            assert_eq!(
                window_event_routing::audience_for_event(event),
                Some(window_event_routing::WindowAudience::Chat),
                "{constant_name}（{event}）没有在 window-event-routing 的事件表里声明 Chat 受众"
            );
        }
    }
