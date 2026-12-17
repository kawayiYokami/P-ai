/// 需要做通用归一化的适配器：OpenAI 兼容系（含 DeepSeek/Kimi/WorkBuddy 等）。
/// Anthropic 与 Gemini 各有自己的 schema 契约，不在这里统一处理。
fn tool_schema_normalization_applies(adapter_kind: genai::adapter::AdapterKind) -> bool {
    matches!(
        adapter_kind,
        genai::adapter::AdapterKind::OpenAI
            | genai::adapter::AdapterKind::OpenAIResp
            | genai::adapter::AdapterKind::DeepSeek
            | genai::adapter::AdapterKind::Moonshot
            | genai::adapter::AdapterKind::Kimi
            | genai::adapter::AdapterKind::BigModel
            | genai::adapter::AdapterKind::MiniMax
            | genai::adapter::AdapterKind::Aliyun
            | genai::adapter::AdapterKind::Mimo
            | genai::adapter::AdapterKind::OpenCodeGo
            | genai::adapter::AdapterKind::OpenRouter
            | genai::adapter::AdapterKind::Groq
            | genai::adapter::AdapterKind::Together
            | genai::adapter::AdapterKind::Fireworks
            | genai::adapter::AdapterKind::Nebius
            | genai::adapter::AdapterKind::Baidu
            | genai::adapter::AdapterKind::Cohere
    )
}

pub async fn runtime_tool_definitions_for_genai(
    definitions: &[ProviderToolDefinition],
    adapter_kind: genai::adapter::AdapterKind,
) -> Result<Vec<genai::chat::Tool>, String> {
    let mut out = Vec::<genai::chat::Tool>::new();
    for definition in definitions {
        let mut genai_tool = genai::chat::Tool::new(definition.name.clone());
        if !definition.description.trim().is_empty() {
            genai_tool = genai_tool.with_description(definition.description.clone());
        }
        let mut parameters = definition.parameters.clone();
        if matches!(adapter_kind, genai::adapter::AdapterKind::Gemini | genai::adapter::AdapterKind::Vertex) {
            gemini_to_openapi_schema(&mut parameters);
        } else if tool_schema_normalization_applies(adapter_kind) {
            // OpenAI 兼容通道原样转发，上游校验器对 $schema、联合 type 这类超集写法
            // 容忍度不一；内置工具不带这些字段，第三方 MCP 的 schema 常带，统一收敛。
            normalize_tool_schema(&mut parameters);
        }
        genai_tool = genai_tool.with_schema(parameters);
        out.push(genai_tool);
    }
    Ok(out)
}

/// 没有 timeout_override 的工具也必须有一个上限。
///
/// `RuntimeToolDyn::timeout_override` 默认返回 None，只给少数内置工具实现，于是委托、MCP、
/// 以及其它第三方工具一直是裸 await：上游挂住就无限等，只能等用户手点停止。这条兜底不负责
/// 精细控制，只负责让「无限等」变成「有限等一次」；需要更紧的超时仍由各工具的 override 决定。
const DEFAULT_RUNTIME_TOOL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(900);

/// 调用方自己在参数里声明了 timeout_ms 时，兜底只作为「收尾余量」加在后面。
/// 终端类工具本来就允许模型显式传大值跑长构建，兜底若比它短，会把合法任务砍在半路。
const RUNTIME_TOOL_TIMEOUT_REQUESTED_SLACK_MS: u64 = 60_000;

/// 本次工具调用的兜底超时。
fn runtime_tool_fallback_timeout(tool_args: &str) -> std::time::Duration {
    let requested_ms = serde_json::from_str::<Value>(tool_args)
        .ok()
        .and_then(|args| args.get("timeout_ms").and_then(Value::as_u64))
        .filter(|ms| *ms > 0);
    match requested_ms.map(std::time::Duration::from_millis) {
        // 只在模型显式要的时间比兜底更长时才让路，并留出余量让工具自己的超时先报错。
        Some(requested) if requested > DEFAULT_RUNTIME_TOOL_TIMEOUT => requested
            .saturating_add(std::time::Duration::from_millis(
                RUNTIME_TOOL_TIMEOUT_REQUESTED_SLACK_MS,
            )),
        _ => DEFAULT_RUNTIME_TOOL_TIMEOUT,
    }
}

async fn call_runtime_tool_by_name(
    tools: &[Arc<dyn RuntimeToolDyn>],
    tool_name: &str,
    tool_args: &str,
) -> Result<ProviderToolResult, String> {
    call_runtime_tool_by_name_with_default_timeout(
        tools,
        tool_name,
        tool_args,
        runtime_tool_fallback_timeout(tool_args),
    )
    .await
}

/// 兜底超时可注入的版本：生产路径用 DEFAULT_RUNTIME_TOOL_TIMEOUT，
/// 测试需要一个能立刻到点的值才能证明「没有 override 的工具同样会被掐断」。
async fn call_runtime_tool_by_name_with_default_timeout(
    tools: &[Arc<dyn RuntimeToolDyn>],
    tool_name: &str,
    tool_args: &str,
    default_timeout: std::time::Duration,
) -> Result<ProviderToolResult, String> {
    let Some(tool) = tools.iter().find(|tool| {
        let name = tool.name();
        name == tool_name || (tool_name == "read_file" && name == READ_TOOL_NAME)
    }) else {
        // MCP 折叠后，未拿取或写错名都会走到这里：只建议不自动装，必须按精确名单重拿。
        let known: Vec<String> = read_global_tool_schema_cache(None)
            .into_iter()
            .filter(|tool| {
                matches!(tool.source, CachedRuntimeToolSource::Mcp { .. })
                    && tool.compatibility_error.is_none()
            })
            .map(|tool| tool.definition.name)
            .collect();
        let suggestions = suggest_similar_mcp_tool_names(tool_name, &known);
        let mut message = format!("没有匹配到工具：{tool_name}");
        if !suggestions.is_empty() {
            message.push_str(&format!("，你是否想要匹配{}？", suggestions.join("、")));
        }
        message.push_str("；请按目录中的精确工具名调 get_tool 拿取，下轮再用。");
        return Err(message);
    };
    // 走到这里代表工具确实要被调用：缺名工具的早退不算执行，不能污染重试决策。
    note_runtime_tool_executed();
    let timeout_override = tool.timeout_override(tool_args);
    let timeout = timeout_override.unwrap_or(default_timeout);
    match tokio::time::timeout(timeout, tool.call_json(tool_args.to_string())).await {
        Ok(Err(err)) if tool_name == READ_MEDIA_TOOL_NAME && err.trim() == "解析超时" => {
            Ok(ProviderToolResult::text("解析超时"))
        }
        Ok(result) => result,
        Err(_) => {
            runtime_log_warn(format!(
                "[工具] 工具执行超时 工具={} 类型={} 超时={} 超时来源={}",
                tool_name,
                if tool.is_mcp_tool() { "mcp" } else { "builtin" },
                timeout.as_millis(),
                if timeout_override.is_some() {
                    "override"
                } else {
                    "default"
                }
            ));
            if tool_name == READ_MEDIA_TOOL_NAME {
                return Ok(ProviderToolResult::text("解析超时"));
            }
            Ok(ProviderToolResult::error(tool_failure_result_text(
                tool_name,
                &format!("工具执行超时，timeout_ms={}", timeout.as_millis()),
            )))
        }
    }
}

fn normalize_runtime_tool_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn runtime_tool_by_name<'a>(
    tools: &'a [Arc<dyn RuntimeToolDyn>],
    tool_name: &str,
) -> Option<&'a Arc<dyn RuntimeToolDyn>> {
    tools.iter().find(|tool| {
        let name = tool.name();
        name == tool_name || (tool_name == "read_file" && name == READ_TOOL_NAME)
    })
}

fn runtime_tool_definition_by_name<'a>(
    definitions: &'a [ProviderToolDefinition],
    tool_name: &str,
) -> Option<&'a ProviderToolDefinition> {
    definitions.iter().find(|definition| {
        definition.name == tool_name || (tool_name == "read_file" && definition.name == READ_TOOL_NAME)
    })
}

fn text_contains_runtime_tool_keyword(text: &str, keyword: &str) -> bool {
    let keyword = keyword.trim().to_ascii_lowercase();
    if keyword.is_empty() {
        return false;
    }
    let text = text.to_ascii_lowercase();
    let mut start = 0usize;
    while let Some(offset) = text[start..].find(&keyword) {
        let idx = start + offset;
        let before = text[..idx]
            .chars()
            .next_back()
            .map(|ch| ch.is_ascii_alphanumeric())
            .unwrap_or(false);
        let after_idx = idx + keyword.len();
        let after = text[after_idx..]
            .chars()
            .next()
            .map(|ch| ch.is_ascii_alphanumeric())
            .unwrap_or(false);
        if !before && !after {
            return true;
        }
        start = after_idx;
    }
    false
}

fn mcp_tool_definition_looks_mutating(definition: Option<&ProviderToolDefinition>, tool_name: &str) -> bool {
    let mut haystacks = vec![tool_name.to_string()];
    if let Some(definition) = definition {
        haystacks.push(definition.description.clone());
        haystacks.push(definition.parameters.to_string());
    }
    let text = haystacks.join("\n");
    const SERIAL_WORDS: &[&str] = &[
        "shell", "exec", "terminal", "command", "edit", "write", "patch", "apply", "file",
        "filesystem", "fs", "delete", "remove", "move", "rename", "create", "save",
        "update", "replace", "insert", "append", "modify", "mkdir", "rmdir",
    ];
    SERIAL_WORDS
        .iter()
        .any(|keyword| text_contains_runtime_tool_keyword(&text, keyword))
}

fn runtime_tool_call_requires_serial_execution(
    tools: &[Arc<dyn RuntimeToolDyn>],
    definitions: &[ProviderToolDefinition],
    tool_name: &str,
) -> bool {
    let normalized = normalize_runtime_tool_name(tool_name);
        if matches!(
        normalized.as_str(),
            "exec"
            | "shell_exec"
            | "config"
            | "write"
            | "delete"
            | "update"
            | "move"
            | "update_todo"
            | "timer"
            | "progress"
            | "question"
            | "wrap_up"
            | "mark_chapter"
            | "remember"
            | "plan"
            | "image_generate"
            | "image_edit"
            | "image_to_video"
            | "remote_im_send"
            | "contact_send_files"
            | "team_recruit"
    ) {
        return true;
    }
    // 内置浏览器只有一个页面，全部 browser_* 工具必须串行执行，
    // 同一轮并行派发会互相踩页面与元素映射。
    if normalized.starts_with("browser_") {
        return true;
    }
    let Some(tool) = runtime_tool_by_name(tools, tool_name) else {
        return false;
    };
    if !tool.is_mcp_tool() {
        return false;
    }
    let definition = runtime_tool_definition_by_name(definitions, tool_name);
    mcp_tool_definition_looks_mutating(definition, tool_name)
}

fn prepared_tool_call_from_genai(tool_call: genai::chat::ToolCall) -> PreparedToolCall {
    let genai::chat::ToolCall {
        call_id,
        fn_name,
        fn_arguments,
        ..
    } = tool_call;
    let tool_args = unwrap_tool_call_arguments(&fn_arguments);
    PreparedToolCall {
        tool_call_id: call_id,
        tool_name: fn_name,
        tool_args,
    }
}

fn split_prepared_tool_calls_into_execution_batches(
    tools: &[Arc<dyn RuntimeToolDyn>],
    definitions: &[ProviderToolDefinition],
    tool_calls: Vec<PreparedToolCall>,
) -> Vec<PreparedToolCallBatch> {
    let mut batches = Vec::<PreparedToolCallBatch>::new();
    let mut pending_parallel_calls = Vec::<PreparedToolCall>::new();

    for call in tool_calls {
        if runtime_tool_call_requires_serial_execution(tools, definitions, &call.tool_name) {
            if !pending_parallel_calls.is_empty() {
                batches.push(PreparedToolCallBatch {
                    calls: std::mem::take(&mut pending_parallel_calls),
                });
            }
            batches.push(PreparedToolCallBatch { calls: vec![call] });
        } else {
            pending_parallel_calls.push(call);
        }
    }

    if !pending_parallel_calls.is_empty() {
        batches.push(PreparedToolCallBatch {
            calls: pending_parallel_calls,
        });
    }

    batches
}

async fn execute_prepared_tool_call(
    tools: &[Arc<dyn RuntimeToolDyn>],
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    call: PreparedToolCall,
) -> Result<ExecutedToolCall, String> {
    let tool_result = match call_runtime_tool_by_name(tools, &call.tool_name, &call.tool_args).await {
        Ok(output) => {
            let status_message = if output.is_error {
                format!("工具返回错误结果：{}", call.tool_name)
            } else {
                format!("工具调用完成：{}", call.tool_name)
            };
            send_tool_status_event(
                on_delta,
                &call.tool_name,
                if output.is_error { "failed" } else { "done" },
                Some(call.tool_args.as_str()),
                Some(call.tool_call_id.as_str()),
                &status_message,
            );
            output
        }
        Err(err) => {
            if err == CHAT_ABORTED_BY_USER_ERROR {
                return Err(err);
            }
            let err_text = err.to_string();
            send_tool_status_event(
                on_delta,
                &call.tool_name,
                "failed",
                Some(call.tool_args.as_str()),
                Some(call.tool_call_id.as_str()),
                &format!("工具调用失败：{} ({})", call.tool_name, err_text),
            );
            ProviderToolResult::error(tool_failure_result_text(&call.tool_name, &err_text))
        }
    };
    Ok(ExecutedToolCall {
        tool_call_id: call.tool_call_id,
        tool_name: call.tool_name,
        tool_args: call.tool_args,
        tool_result,
    })
}

/// 一组工具的执行结果：跑完的照常交付，被打断的只记 id。
///
/// 结果与错误是两件事，必须同时交付：组内出现错误时 `executed` 里已经跑完的调用
/// 仍然是真的执行结果，调用方要先落库、再把这个错误原样上抛。
struct ExecutedToolGroup {
    executed: Vec<ExecutedToolCall>,
    /// 没有结果可交付的调用：被打断的，或调用自身以错误结束的。
    aborted_call_ids: Vec<String>,
    /// 让整组无法继续的原始错误；已完成的调用结果不受影响。
    error: Option<String>,
}

/// 组内单个调用的结局。打断只作用于还没返回的调用，已完成的调用仍然交付结果。
enum GroupCallOutcome {
    Finished(Result<ExecutedToolCall, String>),
    Aborted,
}

/// 把组内逐个结局整理成可交付结果：完成的照常返回，被打断的只记 id。
/// 关键在于打断不会吞掉同一批里已经跑完的工具结果。
fn collect_group_outcomes(
    outcomes: Vec<GroupCallOutcome>,
    calls_snapshot: &[(String, String)],
) -> ExecutedToolGroup {
    let mut executed = Vec::<ExecutedToolCall>::new();
    let mut aborted_call_ids = Vec::<String>::new();
    let mut error: Option<String> = None;
    for (index, outcome) in outcomes.into_iter().enumerate() {
        match outcome {
            GroupCallOutcome::Finished(Ok(call)) => executed.push(call),
            GroupCallOutcome::Finished(Err(err)) => {
                // 这个调用没有结果可交付，但它的占位必须补上结束事实，
                // 否则历史里会一直停在「已发起调用，尚未返回结果」。
                if let Some((_, tool_call_id)) = calls_snapshot.get(index) {
                    aborted_call_ids.push(tool_call_id.clone());
                }
                if error.is_none() {
                    error = Some(err);
                }
            }
            GroupCallOutcome::Aborted => {
                if let Some((_, tool_call_id)) = calls_snapshot.get(index) {
                    aborted_call_ids.push(tool_call_id.clone());
                }
            }
        }
    }
    ExecutedToolGroup {
        executed,
        aborted_call_ids,
        error,
    }
}

/// 命中停止后给工具调用的收尾窗口。
///
/// 执行层的取消分支是同步的（杀树 + 返回 `Cancelled`），一次 poll 就够；这个窗口是给
/// 「压根不认令牌的工具」的上限——不能让用户点了停止还被它拖住。
const TOOL_CALL_CANCEL_WINDOW: std::time::Duration = std::time::Duration::from_millis(50);

/// 赛跑 Future 的调度节奏观测。
///
/// 停止链上有两种「点了停止没反应」：信号丢了，和 Future 压根没被 poll 到——两者在
/// 日志上长得一模一样。这里只记「两次 poll 之间隔了多久」：间隔小说明这段 Future 一直
/// 在被调度，问题在判据/状态；间隔大说明它被别处的同步段按住了，跟信号无关。
#[derive(Default)]
struct PollGapStats {
    polls: u32,
    max_gap_ms: u128,
}

/// 只在间隔够大时打日志：工具正常跑着的时候这段 Future 本来就该静默等待，
/// 只有「该被唤醒却没被唤醒」的长间隔才值得记一笔。
const RACE_POLL_GAP_LOG_MS: u128 = 100;

struct PollGapProbe<F> {
    inner: std::pin::Pin<Box<F>>,
    stats: std::sync::Arc<std::sync::Mutex<PollGapStats>>,
    last_poll: std::time::Instant,
}

impl<F: std::future::Future> std::future::Future for PollGapProbe<F> {
    type Output = F::Output;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<F::Output> {
        let this = self.get_mut();
        let now = std::time::Instant::now();
        let gap_ms = now.saturating_duration_since(this.last_poll).as_millis();
        this.last_poll = now;
        if let Ok(mut stats) = this.stats.lock() {
            stats.polls = stats.polls.saturating_add(1);
            stats.max_gap_ms = stats.max_gap_ms.max(gap_ms);
            // 长间隔说明这段 Future 在两次 poll 之间被按住过。带上 trace 时间戳才能和
            // 「停止受理」那一行对齐：停止后 X ms 才轮到这次 poll，是饥饿；停止后 1ms
            // 就 poll 到，那问题在判据，不在调度。
            if gap_ms >= RACE_POLL_GAP_LOG_MS {
                runtime_log_info(format!(
                    "[聊天][停止观测] 赛跑 poll 间隔 trace_ms={} gap_ms={} 第{}次",
                    stop_trace_ms(),
                    gap_ms,
                    stats.polls
                ));
            }
        }
        this.inner.as_mut().poll(cx)
    }
}

/// 让一次工具调用与「本轮已被停止」赛跑。
///
/// 判据是**状态**不是事件：`cancellation` 由本轮令牌派生（`child_token`），停止方把父令牌
/// 置成已取消，这里读 `cancelled()` 就收口——晚注册的等待方也立刻看得到，不存在「通知
/// 漏一拍就永久等下去」那类问题。
///
/// 命中后先给工作一个极短收尾窗口，让它真的在 `select!` 里认到取消、杀进程树并返回
/// `Cancelled`。**顺序不能反**：令牌必须在工作 Future 被丢弃之前点亮；先丢弃再点亮，
/// 执行层那条取消分支在生产上一次都跑不到，只剩 Drop 兜底——测试覆盖的路径与生产走的
/// 路径就分家了。窗口用完仍没结束的调用按「被打断」丢弃，Drop 仍然兜底杀树。
async fn race_tool_call_with_stop<T>(
    state: &AppState,
    request_ids: &[String],
    cancellation: &tokio_util::sync::CancellationToken,
    work: impl std::future::Future<Output = T>,
) -> Option<T> {
    // 兜底只用待停号：本轮令牌没拿到时（登记已收尾、或调用走了没有令牌的入口），
    // 「被要求停止」只剩这一个判据。命中就地把状态置位，下面那次 `cancelled()` 才会返回。
    if round_stop_requested(state, request_ids) {
        cancellation.cancel();
    }
    let stats = std::sync::Arc::new(std::sync::Mutex::new(PollGapStats::default()));
    let probe = PollGapProbe {
        inner: Box::pin(async move {
            let mut work = std::pin::pin!(work);
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => {
                    runtime_log_info(format!(
                        "[聊天][停止观测] 观察到取消 trace_ms={}",
                        stop_trace_ms()
                    ));
                    let _ = tokio::time::timeout(TOOL_CALL_CANCEL_WINDOW, &mut work).await;
                    None
                }
                value = &mut work => Some(value),
            }
        }),
        stats: stats.clone(),
        last_poll: std::time::Instant::now(),
    };
    let outcome = probe.await;
    if let Ok(guard) = stats.lock() {
        runtime_log_info(format!(
            "[聊天][停止观测] 赛跑收口 trace_ms={} 结果={} poll次数={} 最大poll间隔ms={}",
            stop_trace_ms(),
            if outcome.is_some() { "完成" } else { "被打断" },
            guard.polls,
            guard.max_gap_ms
        ));
    }
    outcome
}

/// 执行一组工具。返回结构里始终带着已经跑完的结果，错误只是其中一个字段。
async fn execute_prepared_tool_call_group(
    tool_abort_state: Option<&AppState>,
    chat_session_key: &str,
    stop_conversation_id: Option<&str>,
    tools: &[Arc<dyn RuntimeToolDyn>],
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    request_id: Option<&str>,
    calls: Vec<PreparedToolCall>,
) -> ExecutedToolGroup {
    if calls.is_empty() {
        return ExecutedToolGroup {
            executed: Vec::new(),
            aborted_call_ids: Vec::new(),
            error: None,
        };
    }
    for call in &calls {
        send_stream_rebind_required_event(on_delta, request_id, "tool_start");
        send_tool_status_event(
            on_delta,
            &call.tool_name,
            "running",
            Some(call.tool_args.as_str()),
            Some(call.tool_call_id.as_str()),
            &format!("正在调用工具：{}", call.tool_name),
        );
        // 调度事件：工具调用开始（全量，latest Run，elapsed 由 Store 内 Instant 推导，长度全量不裁剪）
        if let Some(state) = tool_abort_state {
            let arg_preview: String = call.tool_args.clone();
            let mut detail = serde_json::json!({
                "toolName": call.tool_name,
                "toolCallId": call.tool_call_id,
                "argLength": call.tool_args.chars().count(),
            });
            if !arg_preview.trim().is_empty() {
                if let Some(obj) = detail.as_object_mut() {
                    obj.insert("argPreview".to_string(), serde_json::json!(arg_preview));
                }
            }
            let _ = schedule_event_push_to_latest_run(
                state,
                chat_session_key,
                "tool_call",
                0,
                None,
                detail,
            );
        }
    }
    let calls_snapshot: Vec<(String, String)> = calls
        .iter()
        .map(|call| (call.tool_name.clone(), call.tool_call_id.clone()))
        .collect();
    // 本轮自己的号 + 派生工具令牌用的父令牌 + 进程树强杀集合：都从在跑轮次登记里取一次随身带走。
    // 取不到就当这一轮不会被打断（令牌仍是独立的空令牌、没有强杀集合，行为与从前一致）。
    let (stop_request_ids, round_stop_target) = match (tool_abort_state, stop_conversation_id) {
        (Some(state), Some(conversation_id)) => {
            inflight_round_stop_target_by_conversation(state, conversation_id)
        }
        _ => (Vec::new(), None),
    };
    // 结束信号：不取消整组，只用来给还没返回的调用交付「被用户打断」。
    // 已跑完的调用照常交付结果，不会因为同批有人被打断就整组丢掉。
    let group_outcomes = {
        let futures = calls
            .into_iter()
            .map(|call| {
                let stop_ids = stop_request_ids.clone();
                let round_target = round_stop_target.clone();
                async move {
                    // 取消令牌按调用作用域下发：执行层（前台 exec）用它在 select 里
                    // 立刻杀进程树，不必等外层把 Future 丢掉。
                    //
                    // 有本轮父令牌就派生子令牌——停止方 cancel 父令牌，这里读到的就是
                    // 已取消，晚派生的子令牌也一样（`child_token` 继承父的取消态）。
                    // 没有父令牌（这一轮没登记 / 走了不带会话的入口）才是独立空令牌。
                    let cancellation = match round_target.as_ref() {
                        Some(target) => target.tool_cancel.child_token(),
                        None => tokio_util::sync::CancellationToken::new(),
                    };
                    // 强杀集合与令牌同源、同进同出：停止侧不靠这两个协程被调度到，
                    // 直接 `terminate_all()` 就能让进程当场死。
                    let killer = round_target
                        .as_ref()
                        .map(|target| target.tool_killer.clone());
                    let execution = EXEC_CANCELLATION_TOKEN.scope(cancellation.clone(), async move {
                        match killer {
                            Some(killer) => {
                                EXEC_TOOL_KILLER
                                    .scope(killer, execute_prepared_tool_call(tools, on_delta, call))
                                    .await
                            }
                            None => execute_prepared_tool_call(tools, on_delta, call).await,
                        }
                    });
                    let Some(state) = tool_abort_state else {
                        return GroupCallOutcome::Finished(execution.await);
                    };
                    // 工具跑完交付结果；本轮被点名就交付「被用户打断」——
                    // 不等那个工具，它跑完跑不完都不关这一轮的事了。
                    match race_tool_call_with_stop(state, &stop_ids, &cancellation, execution).await {
                        Some(result) => {
                            runtime_log_info(format!(
                                "[聊天][停止观测] 工具调用收口 trace_ms={} 结果=完成",
                                stop_trace_ms()
                            ));
                            GroupCallOutcome::Finished(result)
                        }
                        None => {
                            runtime_log_info(format!(
                                "[聊天][停止观测] 工具调用收口 trace_ms={} 结果=被打断",
                                stop_trace_ms()
                            ));
                            GroupCallOutcome::Aborted
                        }
                    }
                }
            })
            .collect::<Vec<_>>();
        futures_util::future::join_all(futures).await
    };

    let group = collect_group_outcomes(group_outcomes, &calls_snapshot);
    runtime_log_info(format!(
        "[聊天][停止观测] 组关闭 trace_ms={} 已完成={} 被打断={}",
        stop_trace_ms(),
        group.executed.len(),
        group.aborted_call_ids.len()
    ));
    if !group.aborted_call_ids.is_empty() {
        runtime_log_info(format!(
            "[聊天] 工具组未全部返回 (已完成={} 被打断={} 原因={})",
            group.executed.len(),
            group.aborted_call_ids.len(),
            group.error.as_deref().unwrap_or("(none)")
        ));
    }
    if let Some(state) = tool_abort_state {
        for exec in &group.executed {
            let is_error = exec.tool_result.is_error;
            let text_len = match exec.tool_result.parts.iter().find_map(|part| match part {
                ProviderToolResultPart::Text { text } => Some(text.chars().count()),
                _ => None,
            }) {
                Some(len) => len,
                None => 0,
            };
            let text_preview: String = exec.tool_result.parts.iter().find_map(|part| match part {
                ProviderToolResultPart::Text { text } => Some(text.clone()),
                _ => None,
            }).unwrap_or_default();
            let mut detail = serde_json::json!({
                "toolName": exec.tool_name,
                "toolCallId": exec.tool_call_id,
                "isError": is_error,
                "textLength": text_len,
            });
            if !text_preview.trim().is_empty() {
                if let Some(obj) = detail.as_object_mut() {
                    obj.insert("textPreview".to_string(), serde_json::json!(text_preview));
                }
            }
            let _ = schedule_event_push_to_latest_run(
                state,
                chat_session_key,
                "tool_result",
                0,
                Some(!is_error),
                detail,
            );
        }
        // 没有结果可交付的调用只可能是被中止：单调用里其余失败都已转成工具错误结果，
        // 不会以 Err 结束整组。
        for aborted_call_id in &group.aborted_call_ids {
            let tool_name = calls_snapshot
                .iter()
                .find(|(_, tool_call_id)| tool_call_id == aborted_call_id)
                .map(|(tool_name, _)| tool_name.clone())
                .unwrap_or_default();
            let detail = serde_json::json!({
                "toolName": tool_name,
                "toolCallId": aborted_call_id,
                "isError": true,
                "isAborted": true,
                "error": CHAT_ABORTED_BY_USER_ERROR,
            });
            let _ = schedule_event_push_to_latest_run(
                state,
                chat_session_key,
                "tool_result",
                0,
                Some(false),
                detail,
            );
        }
    }
    group
}

fn runtime_tool_result_followup_message(
    tool_name: &str,
    tool_result: &ProviderToolResult,
    include_images: bool,
) -> Option<genai::chat::ChatMessage> {
    let mut forwarded_parts = Vec::<genai::chat::ContentPart>::new();

    for part in &tool_result.parts {
        match part {
            ProviderToolResultPart::Text { .. } => {}
            ProviderToolResultPart::Image { mime, data_base64, .. } => {
                if !include_images {
                    continue;
                }
                forwarded_parts.push(genai::chat::ContentPart::from_binary_base64(
                    mime.clone(),
                    data_base64.clone(),
                    None,
                ));
            }
            ProviderToolResultPart::Audio { mime, data_base64 } => {
                forwarded_parts.push(genai::chat::ContentPart::from_binary_base64(
                    mime.clone(),
                    data_base64.clone(),
                    None,
                ));
            }
            ProviderToolResultPart::Resource { mime, uri, text } => {
                let mut lines = vec![format!("工具 `{tool_name}` 返回了资源内容。")];
                if let Some(uri) = uri.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
                    lines.push(format!("resource uri: {uri}"));
                }
                if let Some(mime) = mime
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    lines.push(format!("resource mime: {mime}"));
                }
                if !text.trim().is_empty() {
                    lines.push(text.clone());
                }
                forwarded_parts.push(genai::chat::ContentPart::from_text(lines.join("\n")));
            }
        }
    }

    if forwarded_parts.is_empty() {
        return None;
    }

    let mut parts = vec![genai::chat::ContentPart::from_text(format!(
        "工具 `{tool_name}` 返回了额外模态内容，以下内容已继续提供给模型。"
    ))];
    parts.extend(forwarded_parts);
    Some(genai::chat::ChatMessage::user(
        genai::chat::MessageContent::from_parts(parts),
    ))
}

#[cfg(test)]
mod runtime_execution_tool_timeout_tests {
    use super::*;

    /// 永不返回的工具：timeout_override 完全由用例指定，用来区分「有 override」与「靠兜底」。
    struct PendingTool {
        name: &'static str,
        timeout_override: Option<std::time::Duration>,
    }

    impl RuntimeToolDyn for PendingTool {
        fn name(&self) -> String {
            self.name.to_string()
        }

        fn timeout_override(&self, _args_json: &str) -> Option<std::time::Duration> {
            self.timeout_override
        }

        fn call_json(&self, _args_json: String) -> RuntimeToolCallFuture<'_> {
            Box::pin(std::future::pending())
        }
    }

    fn pending_tool(
        name: &'static str,
        timeout_override: Option<std::time::Duration>,
    ) -> Vec<Arc<dyn RuntimeToolDyn>> {
        vec![Arc::new(PendingTool {
            name,
            timeout_override,
        })]
    }

    fn result_text(result: &ProviderToolResult) -> String {
        result
            .parts
            .iter()
            .find_map(|part| match part {
                ProviderToolResultPart::Text { text } => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn tool_without_timeout_override_still_times_out() {
        // A5：没有 override 的工具以前是裸 await，上游挂住就无限等。
        // 这里给一个永不返回的工具 + 立刻到点的兜底，断言拿到的是模型可见的失败结果。
        let tools = pending_tool("delegate", None);
        let result = call_runtime_tool_by_name_with_default_timeout(
            &tools,
            "delegate",
            "{}",
            std::time::Duration::from_millis(1),
        )
        .await
        .expect("超时必须变成工具失败结果，而不是把整轮调度打挂");
        assert!(result.is_error);
        let text = result_text(&result);
        assert!(text.contains("工具执行超时"), "实际文案: {text}");
    }

    #[tokio::test]
    async fn tool_timeout_override_wins_over_default() {
        // 兜底不能盖掉更紧的 override：override 1ms + 兜底 30s，必须在 override 处到点。
        let tools = pending_tool("windows", Some(std::time::Duration::from_millis(1)));
        let started = std::time::Instant::now();
        let result = call_runtime_tool_by_name_with_default_timeout(
            &tools,
            "windows",
            "{}",
            std::time::Duration::from_secs(30),
        )
        .await
        .expect("超时必须变成工具失败结果");
        assert!(result.is_error);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "override 未生效，用时 {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn executed_tool_is_counted_through_the_scope() {
        // 重试决策完全依赖这个计数：作用域之外调工具（单元测试、其它调用方）不该报错，
        // 作用域内的真实执行必须带得回来。
        let tools = pending_tool("delegate", Some(std::time::Duration::from_millis(1)));
        let (result, executed) = scoped_runtime_tool_execution_count(call_runtime_tool_by_name(
            &tools, "delegate", "{}",
        ))
        .await;
        assert!(result.is_ok(), "工具应返回超时失败结果");
        assert_eq!(executed, 1);
        note_runtime_tool_executed();
    }

    #[test]
    fn fallback_timeout_respects_explicit_timeout_ms() {
        // 没有任何 timeout_ms：直接吃兜底。
        assert_eq!(
            runtime_tool_fallback_timeout("{}"),
            DEFAULT_RUNTIME_TOOL_TIMEOUT
        );
        assert_eq!(
            runtime_tool_fallback_timeout("not a json"),
            DEFAULT_RUNTIME_TOOL_TIMEOUT
        );
        // 终端工具允许模型传大值跑长构建：兜底绝不能比它短，否则会把合法任务砍在半路。
        assert_eq!(
            runtime_tool_fallback_timeout("{\"timeout_ms\": 1800000}"),
            std::time::Duration::from_millis(1_860_000)
        );
        // 小于兜底的声明不缩水兜底本身。
        assert_eq!(
            runtime_tool_fallback_timeout("{\"timeout_ms\": 1000}"),
            DEFAULT_RUNTIME_TOOL_TIMEOUT
        );
    }

    #[tokio::test]
    async fn missing_tool_is_not_counted_as_executed() {
        // 找不到工具是早退，没有副作用可重复，不能污染「本轮执行过工具」的判定。
        let tools = pending_tool("delegate", None);
        let (result, executed) = scoped_runtime_tool_execution_count(call_runtime_tool_by_name(
            &tools,
            "no_such_tool",
            "{}",
        ))
        .await;
        assert!(result.is_err());
        assert_eq!(executed, 0);
    }
}
