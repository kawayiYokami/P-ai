fn build_genai_message_state(
    prepared: &PreparedPrompt,
) -> Result<(Option<String>, Vec<genai::chat::ChatMessage>), String> {
    let request = build_genai_chat_request(prepared)?;
    Ok((request.system, request.messages))
}

/// 本轮新增工具结果的内容估算：取最后一个带 `tool_calls` 的 assistant 事件之后、
/// 所有 `role == "tool"` 事件的 `content`，逐个用 `estimated_tokens_for_text` 累加。
///
/// 只算「最新一组」，不是全量：上一组工具结果已经进过某次请求，它们的 token 已经在
/// 共享槽的 base 里，重复累加等于把上下文算大两遍。
///
/// `estimated_tokens_for_text` 是真 BPE tokenizer（初始化失败才回退字符密度启发式），
/// 不要换成「字符数 / 4」：中文与代码在这种粗估下会偏出好几倍，阈值判断跟着失真。
fn estimate_latest_tool_result_content_tokens(events: &[Value]) -> u64 {
    let start = events
        .iter()
        .rposition(|event| {
            event
                .get("role")
                .and_then(Value::as_str)
                .is_some_and(|role| role.trim().eq_ignore_ascii_case("assistant"))
                && event
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .is_some_and(|items| !items.is_empty())
        })
        .map(|index| index + 1)
        .unwrap_or(0);
    let mut total = 0.0f64;
    let mut count = 0usize;
    for event in events.iter().skip(start) {
        if !event
            .get("role")
            .and_then(Value::as_str)
            .is_some_and(|role| role.trim().eq_ignore_ascii_case("tool"))
        {
            continue;
        }
        let Some(content) = event.get("content").and_then(Value::as_str) else {
            continue;
        };
        count += 1;
        total += estimated_tokens_for_text(content);
    }
    let tokens = total.ceil().max(0.0).min(u64::MAX as f64) as u64;
    if tokens > 0 {
        runtime_log_debug(format!(
            "[估算Token] 工具结果增量 tool_result_count={} estimated_tokens={}",
            count, tokens
        ));
    }
    tokens
}

/// 状态 5 续调前的用量口径：base + 本轮工具结果增量。
///
/// 分支依据是 base 的来源，不是 `usage.source` 字符串：
/// - base 来自共享槽（上一次请求的用量）→ 里面没有本轮工具结果，必须加上增量；
/// - base 是整包估算（槽里没值，`prepared_before` 已含工具结果）→ 加增量就是重复计算。
///
/// 返回 `(base, 合计, 增量, base 是否来自共享槽)`，让调用方能把三个数字都打进日志。
fn resolve_tool_continue_prompt_usage(
    trusted_prompt_usage: &std::sync::Mutex<Option<TrustedPromptUsage>>,
    prepared_before: &PreparedPrompt,
    selected_api: &ApiConfig,
    tool_definitions: &[ProviderToolDefinition],
    transient_tool_history: &[Value],
) -> (PromptUsageResolution, PromptUsageResolution, u64, bool) {
    let (base_usage, base_from_shared_slot) = conversation_prompt_service()
        .resolve_shared_trusted_prompt_usage_or_estimate_tagged(
            trusted_prompt_usage,
            prepared_before,
            selected_api,
            tool_definitions,
        );
    let tool_result_tokens = if base_from_shared_slot {
        estimate_latest_tool_result_content_tokens(transient_tool_history)
    } else {
        0
    };
    let usage = conversation_prompt_service().add_estimated_prompt_tokens_to_usage(
        base_usage,
        tool_result_tokens,
        selected_api,
        "prompt_usage_plus_estimated_tool_results",
    );
    (base_usage, usage, tool_result_tokens, base_from_shared_slot)
}

/// 状态 5 续调前的压缩闸门结果。
///
/// 命中压缩不是「请求失败」：压缩已经把历史换成摘要并写库，这一轮必须闭口、
/// 由状态 5 钩子重开一次调度，用新上下文重新准备。所以它必须是显式的步结果，
/// 不能用哨兵错误串让上层的 `?` 顺手当失败处理。
enum ToolContinueCompactionGate {
    /// 不需要重开，正常发请求。
    Continue,
    /// 命中压缩：闭口，交还状态机重开。
    RestartAfterCompaction,
}

async fn maybe_apply_auto_compaction_before_tool_continue_genai(
    state: Option<&AppState>,
    context: Option<&ToolLoopAutoCompactionContext>,
    selected_api: &ApiConfig,
    resolved_api: &ResolvedApiConfig,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    transient_tool_history: &[Value],
    partial_assistant_text: &str,
    partial_activity_reasoning_text: &str,
    chat_session_key: &str,
    pending_tool_group_result_persists: &mut Vec<tauri::async_runtime::JoinHandle<Result<(), String>>>,
) -> Result<ToolContinueCompactionGate, String> {
    let Some(state) = state else {
        return Ok(ToolContinueCompactionGate::Continue);
    };
    let Some(context) = context else {
        return Ok(ToolContinueCompactionGate::Continue);
    };
    if context.remote_im_reply_delegate_id.is_some() {
        runtime_log_warn(format!(
            "[聊天] 跳过 任务=工具续调前自动整理 原因=frozen_delegate_snapshot"
        ));
        return Ok(ToolContinueCompactionGate::Continue);
    }
    if transient_tool_history.is_empty() {
        return Ok(ToolContinueCompactionGate::Continue);
    }

    let Some((source, prepared_before)) = build_tool_loop_prepared_for_continuation(
        state,
        context,
        selected_api,
        resolved_api,
        transient_tool_history,
    )?
    else {
        runtime_log_warn(format!(
            "[聊天] 工具续调前上下文整理检查 跳过 原因=会话不存在或已归档"
        ));
        return Ok(ToolContinueCompactionGate::Continue);
    };

    let (base_usage, usage, tool_result_tokens, base_from_shared_slot) =
        resolve_tool_continue_prompt_usage(
            &context.trusted_prompt_usage,
            &prepared_before,
            selected_api,
            &resolve_estimate_tool_definitions(
                selected_api,
                &context.agent,
                Some(state),
                chat_session_key,
            ),
            transient_tool_history,
        );
    let (decision, decision_source) = decide_archive_before_send_from_usage(
        &usage,
        archive_pipeline_has_assistant_reply(&source),
        context.round_after_context_compaction,
    );
    // 三个数一起打：只报「合计」时，看日志的人分不清「窗口不够」是上下文本来就大
    // 还是刚返回的工具结果撑起来的，而这决定了该改提示词还是该改工具输出。
    runtime_log_info(format!(
        "[聊天] 工具续调前上下文整理检查 是否归档={} 强制={} 使用率={:.4} 来源={} 原因={} base输入={} base来源={} 工具结果增量={} 合计输入={} 窗口={} 估算={}",
        decision.should_archive,
        decision.forced,
        decision.usage_ratio,
        decision_source,
        decision.reason,
        base_usage.effective_prompt_tokens,
        if base_from_shared_slot {
            "共享槽"
        } else {
            "整包估算"
        },
        tool_result_tokens,
        usage.effective_prompt_tokens,
        selected_api.context_window_tokens,
        usage.estimated_prompt_tokens.is_some(),
    ));
    if !decision.should_archive {
        conversation_prompt_service().store_shared_prompt_usage_resolution(
            &context.trusted_prompt_usage,
            &usage,
            selected_api,
        );
        return Ok(ToolContinueCompactionGate::Continue);
    }

    // Tool-result appends are spawned so ordinary tool loops do not pay an I/O
    // barrier on every call. Context compaction is a history boundary: before
    // creating the summary, wait for the spawned appends to update the message
    // store and conversation cache, then read the refreshed conversation below.
    await_pending_tool_group_result_persists(
        pending_tool_group_result_persists,
        chat_session_key,
        "auto_before_tool_continue",
    )
    .await?;

    let checkpoint = persist_tool_loop_compaction_checkpoint(
        state,
        context,
        on_delta,
        &[],
        partial_assistant_text,
        partial_activity_reasoning_text,
        chat_session_key,
        "auto_before_tool_continue",
    )?;
    let archive_res = run_context_compaction_pipeline(
        state,
        selected_api,
        resolved_api,
        &checkpoint.refreshed_source,
        &context.agent.id,
        &decision.reason,
        "COMPACTION-BEFORE-TOOL-CONTINUE",
        &checkpoint.boundary_messages,
        false,
    )
    .await;

    let archive_result = match archive_res {
        Ok(result) => result,
        Err(err) => {
            return Err(format!("自动整理失败：{err}"));
        }
    };

    if let Some(warning) = archive_result
        .warning
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        runtime_log_warn(format!(
            "[聊天] 工具续调前上下文整理 完成 警告={}",
            warning
        ));
    } else {
        runtime_log_info(format!(
            "[聊天] 工具续调前上下文整理 完成 使用率={:.4} 来源={} 原因={} 强制={} 有效输入={} 估算输入={}",
            usage.usage_ratio,
            decision_source,
            decision.reason,
            decision.forced,
            usage.effective_prompt_tokens,
            usage.estimated_prompt_tokens.unwrap_or(0)
        ));
    }

    Ok(ToolContinueCompactionGate::RestartAfterCompaction)
}

struct ToolLoopCompactionCheckpoint {
    refreshed_source: Conversation,
    boundary_messages: Vec<ChatMessage>,
}

fn persist_tool_loop_compaction_checkpoint(
    state: &AppState,
    context: &ToolLoopAutoCompactionContext,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    transient_tool_history: &[Value],
    partial_assistant_text: &str,
    partial_activity_reasoning_text: &str,
    chat_session_key: &str,
    reason: &str,
) -> Result<ToolLoopCompactionCheckpoint, String> {
    let history_for_checkpoint = transient_tool_history.to_vec();
    let should_persist = !partial_assistant_text.trim().is_empty()
        || !partial_activity_reasoning_text.trim().is_empty()
        || !history_for_checkpoint.is_empty();
    let persist_result = if should_persist {
        let persist_result = conversation_service_v2().persist_stop_chat_partial_message(
            state,
            Some(context.conversation_id.as_str()),
            &context.agent.id,
            partial_assistant_text,
            partial_activity_reasoning_text,
            "",
            &history_for_checkpoint,
            context.assistant_message_id.as_deref(),
        )?;
        runtime_log_info(format!(
            "[聊天] 完成 任务=interrupt_checkpoint 原因={} 已持久化={} 工具事件数={}",
            reason,
            persist_result.persisted,
            history_for_checkpoint.len()
        ));
        clear_inflight_completed_tool_history(state, chat_session_key)?;
        persist_result
    } else {
        runtime_log_warn(format!(
            "[聊天] 跳过 任务=打断检查点 原因={} 处置=无可落盘内容",
            reason
        ));
        StopChatPersistResult {
            persisted: false,
            conversation_id: Some(context.conversation_id.clone()),
            assistant_message: None,
        }
    };
    let _ = on_delta.send(round_completed_delta_event(
        &context.conversation_id,
        context.request_id.as_deref(),
        partial_assistant_text,
        persist_result.assistant_message.as_ref(),
    ));
    let boundary_messages = persist_result
        .assistant_message
        .clone()
        .into_iter()
        .collect::<Vec<_>>();
    if let Err(err) = clear_conversation_stream_runtime_cache(state, &context.conversation_id) {
        runtime_log_warn(format!(
            "[聊天] 压缩前清理失败 原因={} 错误={}",
            reason, err
        ));
    }
    let refreshed_source = tool_loop_active_conversation_snapshot(state, &context.conversation_id)?
        .ok_or_else(|| "上下文整理前重新读取会话失败：会话不存在或已归档。".to_string())?;
    Ok(ToolLoopCompactionCheckpoint {
        refreshed_source,
        boundary_messages,
    })
}

