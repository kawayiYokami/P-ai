// ==================== 无头 CLI 子命令 ====================
//
// `p-ai run "<task>" --model <api_config_id> [--minimal-tools]`
// `p-ai run "<task>" --delegate <agent_id> [--minimal-tools]`
//
// 不建 Tauri 窗口，直接构造 headless AppState。两种模式二选一：
//
// - **内部对话**（`--model`）：主助理跑完一轮对话，把最后一条非空 assistant 文本写 stdout。
// - **委托**（`--delegate`）：以系统通知会话为根，走与 UI 群委托完全相同的准入、执行、
//   落盘与回根链路；等那条委托结果真的写进根会话之后，把它写 stdout 并以 0 退出。
//   终态不是 `completed`（失败、取消、拿不到可信终态）时正文改走 stderr、退出码非零。
//
// `--model` 只属于内部对话分支：委托用目标人格自己的模型配置，给 `--model` 会被拒。

const HEADLESS_CLI_SUBCOMMAND: &str = "run";

/// CLI 模式下允许挂载的编程用内置工具白名单。
const HEADLESS_CLI_PROGRAMMING_TOOLS: &[&str] = &[
    "exec",
    "background",
    "read",
    "write",
    "update",
    "delete",
    "move",
    "plan",
    "update_todo",
];

#[derive(Clone, Copy)]
struct HeadlessCliToolPreset {
    /// true 表示只挂载编程用内置工具白名单。
    minimal: bool,
}

/// 进程级 CLI 工具预设。只有 CLI 入口会写入；桌面路径从不写入，行为不变。
static HEADLESS_CLI_TOOL_PRESET: std::sync::OnceLock<HeadlessCliToolPreset> =
    std::sync::OnceLock::new();

/// CLI 模式开关：只有 CLI 入口会置位，桌面路径恒为 false。
static HEADLESS_CLI_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// CLI 模式下运行时日志不再写 stderr（仍写入后端日志文件），stderr 只留给错误信息。
fn headless_cli_console_logging_suppressed() -> bool {
    HEADLESS_CLI_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// 进入 CLI 模式：在初始化日志与运行时之前调用，确保启动期日志也不落到 stderr。
fn headless_cli_enter_mode(minimal_tools: bool) {
    HEADLESS_CLI_MODE.store(true, std::sync::atomic::Ordering::Relaxed);
    headless_cli_enter_tool_preset(minimal_tools);
}

/// 只设定工具预设，不抑制 stderr。
///
/// ACP 入口要的是「日志走 stderr、stdout 只有协议帧」，所以它只用这一半。
fn headless_cli_enter_tool_preset(minimal_tools: bool) {
    let _ = HEADLESS_CLI_TOOL_PRESET.set(HeadlessCliToolPreset { minimal: minimal_tools });
}

/// 工具策略层的接入点：CLI 模式下拒绝委托工具；最小档再收敛到白名单。
fn headless_cli_tool_denied_reason(tool_name: &str) -> Option<String> {
    headless_cli_tool_denied_reason_for(HEADLESS_CLI_TOOL_PRESET.get().copied(), tool_name)
}

fn headless_cli_tool_denied_reason_for(
    preset: Option<HeadlessCliToolPreset>,
    tool_name: &str,
) -> Option<String> {
    let preset = preset?;
    let tool_name = tool_name.trim();
    if tool_name == "delegate" {
        return Some("CLI 模式未启用委托工具".to_string());
    }
    if preset.minimal && !HEADLESS_CLI_PROGRAMMING_TOOLS.contains(&tool_name) {
        return Some(format!("CLI 最小工具集模式未启用工具 `{tool_name}`"));
    }
    None
}

/// 无头 CLI 的两种运行模式，二选一。
///
/// 用 enum 而非「两个都为 Option 的字段」：解析期就能保证只有一种模式成立，
/// 下游按 `match` 分流时不会漏掉分支。
enum HeadlessCliMode {
    /// 主助理在新建会话里跑一轮对话，结果直接来自本轮 assistant 文本。
    InternalChat { model_config_id: String },
    /// 以系统通知会话为根发起一次正式委托，结果是委托写回根会话的那条消息。
    Delegate { target_agent_id: String },
}

struct HeadlessCliArgs {
    task: String,
    mode: HeadlessCliMode,
    minimal_tools: bool,
}

/// 判断本次调用是否是无头 CLI 子命令（`p-ai run ...`）。
fn headless_cli_invocation(args: &[String]) -> bool {
    args.get(1).map(|value| value == HEADLESS_CLI_SUBCOMMAND).unwrap_or(false)
}

/// 两种模式的用法串，错误提示里要给全，否则对端只能靠猜。
const HEADLESS_CLI_USAGE: &str =
    "用法：p-ai run \"<task>\" --model <api_config_id> | p-ai run \"<task>\" --delegate <agent_id>";

fn parse_headless_cli_args(args: &[String]) -> Result<HeadlessCliArgs, String> {
    let mut model_config_id: Option<String> = None;
    let mut target_agent_id: Option<String> = None;
    let mut minimal_tools = false;
    let mut task_parts: Vec<String> = Vec::new();
    let mut iter = args.iter().skip(2);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--model" => {
                let value = iter.next().ok_or_else(|| "--model 缺少取值".to_string())?;
                if value.trim().is_empty() {
                    return Err("--model 取值不能为空".to_string());
                }
                model_config_id = Some(value.trim().to_string());
            }
            "--delegate" => {
                let value = iter.next().ok_or_else(|| "--delegate 缺少取值".to_string())?;
                if value.trim().is_empty() {
                    return Err("--delegate 取值不能为空".to_string());
                }
                target_agent_id = Some(value.trim().to_string());
            }
            "--minimal-tools" => minimal_tools = true,
            other if other.starts_with("--") => {
                return Err(format!("未知参数: {other}"));
            }
            other => task_parts.push(other.to_string()),
        }
    }
    let task = task_parts.join(" ");
    if task.trim().is_empty() {
        return Err(format!("缺少任务文本，{HEADLESS_CLI_USAGE}"));
    }
    // 两种模式互斥且必须给其一：同时给 `--model` 会让人以为委托也用这个模型，
    // 而委托的模型来自目标人格自己的配置，所以直接拒绝而不是忽略。
    let mode = match (model_config_id, target_agent_id) {
        (Some(model_config_id), None) => HeadlessCliMode::InternalChat { model_config_id },
        (None, Some(target_agent_id)) => HeadlessCliMode::Delegate { target_agent_id },
        (Some(_), Some(_)) => {
            return Err(format!(
                "--model 与 --delegate 不能同时使用（委托使用目标人格自己的模型配置），{HEADLESS_CLI_USAGE}"
            ));
        }
        (None, None) => return Err(format!("缺少 --model 或 --delegate，{HEADLESS_CLI_USAGE}")),
    };
    Ok(HeadlessCliArgs {
        task,
        mode,
        minimal_tools,
    })
}

/// CLI 入口：返回进程退出码。正常结束 0，否则 1。
fn run_headless_cli(parsed: HeadlessCliArgs) -> i32 {
    runtime_log_switch_to_cli_file_logger();
    runtime_log_write_startup_banner();
    let runtime = match install_tauri_async_runtime() {
        Ok(runtime) => runtime,
        Err(err) => return headless_cli_fail(&err),
    };
    // 调度 future 体量大，必须投递到运行时工作线程（8MB 栈）上轮询；
    // 直接 block_on 会在主线程默认栈上轮询并栈溢出。
    let join = runtime.spawn(headless_cli_run_once(parsed));
    match runtime.block_on(join) {
        Ok(Ok(())) => 0,
        Ok(Err(err)) => headless_cli_fail(&err),
        Err(err) => headless_cli_fail(&format!("无头运行任务异常: {err}")),
    }
}

fn headless_cli_fail(message: &str) -> i32 {
    use std::io::Write as _;
    // main.rs 把 eprintln! 重定义成了 runtime_log_info，这里必须显式写 stderr。
    let _ = writeln!(std::io::stderr(), "{message}");
    1
}

/// CLI 会话的主工作区：取调用方进程的当前目录，让模型在任务目录内读写。
/// 路径随后会经面向用户输入的规范化链（含 trim），因此这里先 canonicalize，
/// 并拒绝首尾带空白的路径，避免文件系统来源的路径被静默改写后落到别处。
/// 无头环境没有审批入口，故直接给 full_access；可写范围仍是授权工作区集合（该目录 + 配置里的助理工作区）。
fn headless_cli_shell_workspaces() -> Result<Vec<ShellWorkspaceConfig>, String> {
    let raw = std::env::current_dir().map_err(|err| format!("读取当前工作目录失败: {err}"))?;
    let current_dir = raw
        .canonicalize()
        .map_err(|err| format!("解析当前工作目录失败 ({}): {err}", raw.display()))?;
    let path_text = current_dir.to_string_lossy().into_owned();
    if path_text.trim() != path_text.as_str() {
        return Err(format!(
            "当前工作目录路径首尾包含空白，无法作为工作区: {path_text}"
        ));
    }
    Ok(vec![ShellWorkspaceConfig {
        id: "cli-main-workspace".to_string(),
        name: shell_workspace_display_name_fallback(&current_dir),
        path: terminal_path_for_user(&current_dir),
        level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: false,
    }])
}

struct HeadlessCliTurnOutput {
    final_text: String,
    usage: Option<Value>,
}

/// 单轮调度装配：追加用户消息 → 构造 SendChatRequest → 跑完整轮 → 返回最终文本与本轮用量。
///
/// `p-ai run` 与 `p-ai acp` 共用这一段，避免两个入口各维护一份请求装配。
/// 差异只有三处：`request_id` 前缀、运行时上下文来源标签、流式通道。
#[allow(clippy::too_many_arguments)]
async fn headless_cli_run_turn(
    state: &AppState,
    conversation_id: &str,
    agent_id: &str,
    model_config_id: &str,
    text: &str,
    request_id: &str,
    dispatch_source: &str,
    dispatch_action: &str,
    channel: &tauri::ipc::Channel<AssistantDeltaEvent>,
) -> Result<HeadlessCliTurnOutput, String> {
    let conversation_id = conversation_id.trim().to_string();
    // 请求号由调用方给：停止链路靠它指认要终止的那一轮，调用方必须自己也持有同一个号。
    let request_id = request_id.trim().to_string();
    let user_message = ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "user".to_string(),
        created_at: now_iso(),
        speaker_agent_id: None,
        parts: vec![MessagePart::Text {
            text: text.to_string(),
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: None,
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    };
    conversation_service_v2()
        .append_user_message(
            state,
            &UserMessageAppendInput {
                conversation_id: conversation_id.clone(),
                message: user_message,
                memory_recall_ids: Vec::new(),
            },
        )
        .await?;

    let mut runtime_context = runtime_context_new(dispatch_source, dispatch_action);
    runtime_context.request_id = Some(request_id.clone());
    runtime_context.dispatch_id = Some(request_id.clone());
    runtime_context.origin_conversation_id = Some(conversation_id.clone());
    runtime_context.target_conversation_id = Some(conversation_id.clone());
    runtime_context.root_conversation_id = Some(conversation_id.clone());
    runtime_context.executor_agent_id = Some(agent_id.to_string());
    runtime_context.model_config_id = Some(model_config_id.to_string());

    let request = SendChatRequest {
        trigger_only: true,
        session: Some(SessionSelector {
            api_config_id: Some(model_config_id.to_string()),
            agent_id: agent_id.to_string(),
            conversation_id: Some(conversation_id),
        }),
        payload: ChatInputPayload {
            text: None,
            display_text: None,
            parts: None,
            images: None,
            audios: None,
            attachments: None,
            model: None,
            extra_text_blocks: None,
            mentions: None,
            provider_meta: None,
        },
        speaker_agent_id: None,
        trace_id: Some(request_id),
        assistant_message_id: None,
        oldest_queue_created_at: None,
        remote_im_activation_sources: Vec::new(),
        runtime_context: Some(runtime_context),
    };

    let result = send_chat_message_inner(request, state, channel, None).await?;
    let final_text = if result.final_response_text.trim().is_empty() {
        result.assistant_text
    } else {
        result.final_response_text
    };
    Ok(HeadlessCliTurnOutput {
        final_text,
        usage: result.usage,
    })
}

async fn headless_cli_run_once(args: HeadlessCliArgs) -> Result<(), String> {
    let state = AppState::new()?;
    // 无头入口不走前端就绪回调，必须在此主动加载工作区：否则 skills 目录不铺、
    // 快照缓存为空、prompt 里没有 skill 索引，MCP 也不会启动。
    // 两种模式都要这一步（委托在自己的执行线程里也要装配），所以放在分流之前。
    let workspace_result = load_workspace(&state)
        .await
        .map_err(|err| format!("加载工作区（skill/MCP）失败: {err}"))?;
    log_workspace_load_result("工作区加载", &workspace_result);

    match args.mode {
        HeadlessCliMode::InternalChat { model_config_id } => {
            headless_cli_run_internal_chat(&state, &model_config_id, &args.task).await
        }
        HeadlessCliMode::Delegate { target_agent_id } => {
            let text = headless_cli_run_delegate(&state, &target_agent_id, &args.task).await?;
            println!("{}", text.trim());
            Ok(())
        }
    }
}

/// 内部对话分支：主助理新建一个会话，跑一轮，打印最终文本后等后台任务收尾。
///
/// 打印位置留在本函数内（等后台之前）：原有语义是「回答先交付，再收尾」，
/// 调用方稍后用 timeout 截断进程时 stdout 上已经有答案。
async fn headless_cli_run_internal_chat(
    state: &AppState,
    model_config_id: &str,
    task: &str,
) -> Result<(), String> {
    let locked_model_id = model_config_id.trim().to_string();
    let runtime_org = load_runtime_organization_snapshot(state)?;
    let app_config = runtime_org.config.clone();
    if !app_config
        .api_configs
        .iter()
        .any(|api| api.id == locked_model_id)
    {
        return Err(format!("指定的模型配置不存在: {locked_model_id}"));
    }
    let agent_id = state_service_get_assistant_agent_id(state)?;
    if !runtime_org
        .agents
        .iter()
        .any(|agent| agent.id == agent_id && !agent.is_built_in_user)
    {
        return Err(format!("主助理人格不可用: agent_id={agent_id}"));
    }

    // 等到这里再等 MCP 探测落定：等待只需早于首轮工具装配，不必早于参数校验，
    // 否则 --model 写错这种常见误操作也要先付出整个探测耗时。
    headless_cli_wait_mcp_ready(state).await;

    let title: String = task.chars().take(30).collect();
    let conversation = create_unarchived_conversation_inner(
        CreateUnarchivedConversationInput {
            api_config_id: Some(locked_model_id.clone()),
            agent_id: Some(agent_id.clone()),
            title: Some(title),
            copy_source_conversation_id: None,
            shell_workspaces: Some(headless_cli_shell_workspaces()?),
            shell_work_mode: None,
            shell_work_branch: None,
            shell_autonomous_mode: None,
            is_draft: None, conversation_kind: None,
        },
        state,
    )
    .await?;
    let conversation_id = conversation.conversation_id;

    let channel = tauri::ipc::Channel::<AssistantDeltaEvent>::new(|_| Ok(()));
    let turn_output = headless_cli_run_turn(
        state,
        &conversation_id,
        &agent_id,
        &locked_model_id,
        task,
        &format!("cli-{}", Uuid::new_v4()),
        "cli_headless",
        "cli_run",
        &channel,
    )
    .await?;
    // 先落 stdout 再等后台：调用方稍后用 timeout 收尾时，回答已经交付出去。
    println!("{}", turn_output.final_text.trim());
    headless_cli_wait_background_tasks(state, &conversation_id).await;
    Ok(())
}

/// 委托分支：以系统通知会话为根发起一次正式委托，等结果真的写进根会话后读回正文。
///
/// 走的是 UI 群委托的同一条链路（`submit_user_async_delegate_tracked`），所以准入判据、
/// 执行方式、落盘位置与回根语义都只有一份实现；这里不加任何额外校验，也不重复发起执行。
///
/// 返回 `Ok` 表示终态是 `completed`，正文即 stdout 内容；其余终态返回 `Err`（正文带上终态
/// 原因），由调用方走错误出口。**不看正文猜成败**，只看 `provider_meta.resultStatus`。
async fn headless_cli_run_delegate(
    state: &AppState,
    target_agent_id: &str,
    task: &str,
) -> Result<String, String> {
    // 系统通知会话是「用户发起的正式委托」在无头场景下的落点：不存在就建，已存在不动。
    conversation_service_v2().ensure_system_notification_conversation(state)?;
    let input = SubmitUserAsyncDelegateInput {
        conversation_id: SYSTEM_NOTIFICATION_CONVERSATION_ID.to_string(),
        target_agent_id: Some(target_agent_id.trim().to_string()),
        preset_id: None,
        why: None,
        goal: Some(task.to_string()),
        todo: None,
        api_config_id: None,
        background: None,
        question: None,
        focus: None,
        selected_message_ids: Vec::new(),
    };
    let (output, completion) = submit_user_async_delegate_tracked(input, state).await?;
    // 信号带回的一定是一条**已经落盘**的消息 id，所以下面按 id 精确读回：
    // 不扫最近若干条，更不遍历历史。
    let message_id = completion.await.map_err(|_| {
        format!(
            "委托 {} 在把结果写回根会话之前结束（后台任务中止或写回失败）",
            output.delegate_id
        )
    })?;
    let message = conversation_service_v2().get_raw_message_by_id(
        state,
        &output.conversation_id,
        &message_id,
    )?;
    let result_status = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("resultStatus"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    runtime_log_info(format!(
        "[委托] 结果已回根 完成 delegate={} status={result_status} message={message_id}",
        output.delegate_id
    ));
    let text = headless_cli_message_text(&message);
    // 终态决定退出码：只有 completed 算成功。
    // 根会话里的原消息不动：这里只决定 stdout/stderr 与退出码。
    headless_cli_delegate_outcome(&output.delegate_id, result_status, text)
}

/// 委托终态 → CLI 成败。失败/取消/拿不到可信终态一律 `Err`，正文原样带上。
///
/// 抽成纯函数只为能单测「`unknown` 也非零」这条口径：它最容易被后来人写成
/// 「不是 failed 就算成功」，而那正好会让对端把一次失败当成功读。
fn headless_cli_delegate_outcome(
    delegate_id: &str,
    result_status: &str,
    text: String,
) -> Result<String, String> {
    match result_status {
        "completed" => Ok(text),
        other => Err(format!(
            "委托 {delegate_id} 未成功完成（终态 {other}）：{text}"
        )),
    }
}

/// 取消息里的全部正文段。委派结果可能分多段文本，直接拼起来交 stdout。
fn headless_cli_message_text(message: &ChatMessage) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 等待已启用 MCP 服务器的探测落定。
///
/// `load_workspace` 只负责派发探测（内部 detached spawn），返回时运行态仍停在 `starting`；
/// 而工具装配仅在 schema 缓存为空时才重建，内置工具又保证缓存非空，所以那一轮会固定拿不到
/// MCP 工具。CLI 只有一轮对话，必须在发首轮前等到探测完成。
///
/// 启用清单只取一次：探测是否落定只由运行态决定，没必要每轮重扫目录并重解析 JSON
/// （那会在存在坏 definition 文件时被 200ms 轮询放大成成百条重复告警）。
///
/// 兜底上限：探测自身有连接(30s)/请求(60s)超时，但存在「探测任务提前 return 而运行态停在
/// `starting`」的路径（例如探测期间该服务器的 definition 被改写），届时状态可能永远不落终态。
/// 所以这里设一个上限，超过只记警告并继续，让模型带着非 MCP 工具作答，而不是把整个 CLI 挂死。
const HEADLESS_CLI_MCP_READY_WAIT_LIMIT: std::time::Duration =
    std::time::Duration::from_secs(120);

async fn headless_cli_wait_mcp_ready(state: &AppState) {
    let enabled_ids: Vec<String> = match load_workspace_mcp_servers(state) {
        Ok(servers) => servers
            .into_iter()
            .filter(|server| server.enabled)
            .map(|server| server.id)
            .collect(),
        Err(err) => {
            runtime_log_warn(format!(
                "[系统] 读取 MCP 服务器清单失败，跳过探测等待：{err}"
            ));
            Vec::new()
        }
    };

    let started = std::time::Instant::now();
    let mut logged_pending = false;
    while enabled_ids.iter().any(|id| {
        mcp_runtime_state_get(id)
            .map(|runtime| runtime.last_status == "starting")
            .unwrap_or(false)
    }) {
        if !logged_pending {
            runtime_log_info("[系统] 等待 MCP 探测落定".to_string());
            logged_pending = true;
        }
        if started.elapsed() >= HEADLESS_CLI_MCP_READY_WAIT_LIMIT {
            runtime_log_warn(format!(
                "[系统] 等待 MCP 探测超过上限，继续执行（本轮可能缺少 MCP 工具） 耗时={}",
                started.elapsed().as_millis()
            ));
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    // 探测完成时的 refresh 与状态翻转之间存在极短竞态，这里显式刷新一次，
    // 确保首轮装配拿到的 schema 缓存已包含 MCP 工具。
    refresh_global_tool_schema_cache(state);
    mark_prompt_cache_rebuild_for_all_final_system_sources(state);
}

/// 收尾清账：等本会话仍在运行的后台 shell 任务自然结束。
///
/// 不设超时、不 kill：限时由调用方控制（外层 timeout）。常驻服务（如 dev server）
/// 会一直等下去，这是预期行为，CLI 不替调用方做主。
async fn headless_cli_wait_background_tasks(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.trim();
    loop {
        let running = {
            let tasks = state.terminal_background_shell_tasks.lock().await;
            tasks
                .values()
                .filter(|task| task.conversation_id.trim() == conversation_id)
                .filter(|task| match task.status.lock() {
                    Ok(status) => !terminal_background_shell_is_terminal(*status),
                    // 状态锁损坏时不再等待，避免无意义地挂住进程。
                    Err(_) => false,
                })
                .count()
        };
        if running == 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}

#[cfg(test)]
mod headless_cli_tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn invocation_only_matches_run_subcommand() {
        assert!(headless_cli_invocation(&argv(&["p-ai", "run", "hi"])));
        assert!(!headless_cli_invocation(&argv(&["p-ai"])));
        assert!(!headless_cli_invocation(&argv(&["p-ai", "runs"])));
    }

    #[test]
    fn parse_rejects_missing_task_or_model() {
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "--model", "a::b"])).is_err());
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "   ", "--model", "a::b"])).is_err());
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "hi"])).is_err());
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "hi", "--bogus"])).is_err());
    }

    #[test]
    fn parse_collects_task_and_flags() {
        let parsed = parse_headless_cli_args(&argv(&[
            "p-ai",
            "run",
            "修复",
            "构建",
            "--model",
            "a::b",
            "--minimal-tools",
        ]))
        .expect("parse");
        assert_eq!(parsed.task, "修复 构建");
        assert!(parsed.minimal_tools);
        match parsed.mode {
            HeadlessCliMode::InternalChat { model_config_id } => {
                assert_eq!(model_config_id, "a::b");
            }
            HeadlessCliMode::Delegate { .. } => panic!("给了 --model 必须是内部对话模式"),
        }
    }

    #[test]
    fn parse_delegate_mode_takes_agent_id_and_rejects_model() {
        let parsed = parse_headless_cli_args(&argv(&[
            "p-ai", "run", "查一下", "--delegate", "reviewer",
        ]))
        .expect("parse");
        assert_eq!(parsed.task, "查一下");
        match parsed.mode {
            HeadlessCliMode::Delegate { target_agent_id } => assert_eq!(target_agent_id, "reviewer"),
            HeadlessCliMode::InternalChat { .. } => panic!("给了 --delegate 必须是委托模式"),
        }
        // 两种模式互斥：同时给必须报错，不能悄悄只用其中一个。
        assert!(parse_headless_cli_args(&argv(&[
            "p-ai", "run", "hi", "--model", "a::b", "--delegate", "reviewer",
        ]))
        .is_err());
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "hi", "--delegate"])).is_err());
        assert!(parse_headless_cli_args(&argv(&["p-ai", "run", "hi", "--delegate", "  "])).is_err());
    }

    #[test]
    fn delegate_outcome_only_succeeds_on_completed() {
        let ok = headless_cli_delegate_outcome("d1", "completed", "正文".to_string())
            .expect("completed 应成功");
        assert_eq!(ok, "正文");
        for status in ["failed", "cancelled", "unknown"] {
            let err = headless_cli_delegate_outcome("d1", status, "《任务》执行失败：原因".to_string())
                .expect_err("非 completed 一律非零退出");
            // 终态与正文都要进错误信息：正文是根会话里那条原消息，别再拼一层。
            assert!(err.contains(status), "错误信息缺终态 {status}");
            assert!(err.contains("《任务》执行失败：原因"), "错误信息缺结果正文");
        }
    }

    #[test]
    fn desktop_path_never_denies_tools() {
        assert!(headless_cli_tool_denied_reason_for(None, "delegate").is_none());
        assert!(headless_cli_tool_denied_reason_for(None, "websearch").is_none());
    }

    #[test]
    fn cli_default_denies_delegate_but_keeps_others() {
        let preset = Some(HeadlessCliToolPreset { minimal: false });
        assert!(headless_cli_tool_denied_reason_for(preset, "delegate").is_some());
        assert!(headless_cli_tool_denied_reason_for(preset, "websearch").is_none());
    }

    #[test]
    fn minimal_preset_keeps_only_programming_tools() {
        let preset = Some(HeadlessCliToolPreset { minimal: true });
        for tool in ["exec", "read", "write", "update", "delete", "move", "plan", "update_todo", "background"] {
            assert!(
                headless_cli_tool_denied_reason_for(preset, tool).is_none(),
                "工具 {tool} 不应被最小档拒绝"
            );
        }
        for tool in ["delegate", "websearch", "fetch", "operate", "windows", "remember", "timer"] {
            assert!(
                headless_cli_tool_denied_reason_for(preset, tool).is_some(),
                "工具 {tool} 应被最小档拒绝"
            );
        }
    }
}
