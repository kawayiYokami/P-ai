// ==================== 外部智能体 流式通道 ====================
//
// 与 `send_chat_message_inner` 平行的一条通道：这一轮不走 PAI 调度，把用户原话
// 交给一个外部智能体（Claude Code、Codex 等），收它的流，落成一条 assistant 消息。
//
// 外部智能体 自带内部调度与工具循环，这一层只做四件事：
// 落用户消息 → 建 assistant 空壳 → 把事件转成 `AssistantDeltaEvent` 推给前端 → 收尾写最终正文。
// 轮次、队列、引导、什么时候发下一条，全部归 PAI 调度层，这里不判断。
//
// 会话续接靠会话绑定里的 `session_id`：它写回会话元数据，跟着会话走，不跟着消息走。

use external_agent::acp::{acp_launch, AcpClient, AcpPromptAttachment};
use external_agent::claude::ClaudeClient;
use external_agent::codex::CodexClient;
use external_agent::copilot::CopilotClient;
use external_agent::dsh::DshClient;
use external_agent::muse::MuseClient;
use external_agent::pi::PiClient;
use external_agent::{
    ExternalAgentClient, ExternalStreamEvent, ExternalStopReason, ExternalTurnOutput,
    ExternalTurnRequest,
};

/// 停止信号的轮询间隔：外部智能体 不主动问我们「要不要停」，只能我们自己看。
const EXTERNAL_STOP_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

/// 一轮外部执行的请求：把这一轮的执行配置（模型与档位）一并交给 外部智能体。
///
/// 这两项来自人格上的 `external`，不来自会话快照（见 `read_conversation_external_binding`）。
/// ACP 一类不用命令行参数表达模型，它靠会话建好之后的配置项，
/// 所以这两项必须一路带到请求上，不能停在配置里。
///
/// `mcp_servers` 同理一路带到请求上：只有 ACP 通道有参数位置（`session/new` 的
/// `mcpServers`），其余适配器不消费这个字段。
fn external_turn_request(
    binding: &ExternalAgentBinding,
    prompt: String,
    cwd: String,
    resume_session_id: Option<String>,
    cancel: tokio_util::sync::CancellationToken,
    mcp_servers: Vec<serde_json::Value>,
) -> ExternalTurnRequest {
    ExternalTurnRequest {
        prompt,
        cwd,
        resume_session_id,
        model: binding.model.clone(),
        thinking_level: binding.thinking_level.clone(),
        cancel,
        mcp_servers,
    }
}

/// 本轮要挂给对端的 PAI MCP 服务条目：HTTP 形态、按会话 id 分流。
///
/// 非 ACP 通道没有 `mcpServers` 参数位置，直接返回空数组（不打日志，那是常态不是故障）。
/// 端点没就绪（启动失败）同样返回空数组，但打一条 warn——对端这一轮只是没有队伍工具，
/// 不能因为挂不上就整轮失败。
fn pai_mcp_servers_for_turn(
    binding: &ExternalAgentBinding,
    conversation_id: &str,
) -> Vec<serde_json::Value> {
    if !backend_uses_acp(binding.backend.trim(), binding.program.as_deref()) {
        return Vec::new();
    }
    match pai_mcp_endpoint() {
        Some(endpoint) => vec![serde_json::json!({
            "type": "http",
            "name": "pai",
            "url": format!(
                "http://127.0.0.1:{}/mcp/{}/{}",
                endpoint.port,
                endpoint.token,
                conversation_id.trim(),
            ),
            "headers": [],
        })],
        None => {
            runtime_log_warn(format!(
                "[外部智能体] 跳过 任务=挂载PAI工具 会话={conversation_id} 原因=PAI MCP端点未就绪，本轮不挂载队伍工具"
            ));
            Vec::new()
        }
    }
}

/// 读这一轮该走哪个外部智能体。
///
/// 判据分三层，顺序不能换：
///
/// 1. **执行者由人格决定**：会话绑定的那个人格带 `external` 且后端可用，这一轮就走外部智能体；
///    否则内置。不再按「是不是队员会话」分流——用户在主会话里选中外部智能体，就是要求它来跑，
///    静默降级成「内置模型扮演它」等于让界面和日志一起说假话。
/// 2. **执行身份**（backend、program、cwd）从人格的 `external` 现读：人格上换了程序，
///    下一轮就按新的起，不在会话上留副本。会话绑定里的 `session_id` 只在这一轮实际要起的
///    可执行体与写回那一刻相同时采纳（`same_external_cli_identity`）——换模型或档位不算换
///    外部智能体，续接照旧；换了程序就是另一个可执行体，宁可新建。
/// 3. **模型与档位属于会话**：这条会话选过就以会话记录为准；没选过（首轮）才用智能体上那份
///    默认值，并在写回时落到会话。智能体上那份只是「新建时的默认值」。
///
/// 委托线程不在这里判：委托有自己的一条路径，按目标人格直读 spec
/// （`delegate_runtime::delegate_external_spec`），不走本函数。
///
/// 人格不是外部智能体（含已撤销、已删除、查不到名单）时返回 `None`，这一轮落回内置执行。
/// 会话元数据里的旧绑定只当续接 id 的存放处，**绝不作为执行配置**——否则人格删了之后，
/// 这个会话会一直按旧 backend、旧 program 起 外部智能体。
fn read_conversation_external_binding(
    state: &AppState,
    conversation_id: &str,
) -> Option<ExternalAgentBinding> {
    let Ok(meta) = conversation_service_v2().get_conversation_meta(state, conversation_id) else {
        // 会话不在会话库里 = 委托线程。委托的执行者由它的目标人格决定，
        // 那条路径不经过这里，也就不该在这里替它猜一个。
        return None;
    };

    let agent_id = meta.agent_id.trim().to_string();
    if agent_id.is_empty() {
        return None;
    }

    let agents = state_read_agents_cached(state).ok();
    let fresh = agents
        .as_ref()
        .and_then(|agents| {
            agents
                .iter()
                .find(|agent| agent.id.trim() == agent_id.as_str())
        })
        .and_then(|agent| agent.external.as_ref())
        .map(binding_from_spec);
    let Some(mut fresh) = fresh else {
        // 人格撤销或查不到：会话上的旧绑定只是续接 id 的存放处，不能当执行配置用。
        return None;
    };

    // 续接 id 跟着会话走，但只在「这一轮实际要起的可执行体」没变时接上；
    // 换了程序就是换了一个 外部智能体，旧会话 id 在它上面没有意义。
    let session_id = meta
        .external_agent
        .as_ref()
        .filter(|stored| same_external_cli_identity(stored, &fresh))
        .and_then(|stored| stored.session_id.clone())
        .filter(|session_id| !session_id.trim().is_empty());
    fresh.session_id = session_id;

    // 模型与档位属于会话：这条会话里选过就以会话为准；没选过（首轮）才用智能体上那份，
    // 并在写回时落到会话上。智能体上那份只是「新建时的默认值」，不再回头覆盖已有会话。
    //
    // 两项的判据不一样，别合并：
    // - 模型：会话记录为空是有意义的「用 外部智能体 自己的默认」，所以无条件覆盖。
    // - 档位：输入区没有档位入口，会话上出现空值只可能是「还没记过」，
    //   这时必须让人格上的默认继续生效，否则人物配的 high 会在首轮之后凭空消失。
    if let Some(stored) = meta
        .external_agent
        .as_ref()
        .filter(|stored| same_external_cli_identity(stored, &fresh))
    {
        fresh.model = stored.model.clone();
        if stored.thinking_level.is_some() {
            fresh.thinking_level = stored.thinking_level.clone();
        }
    }
    Some(fresh)
}

/// 人格上的执行配置转成这一轮要用的绑定。
///
/// 只服务队员会话：模型与档位带的是**智能体上的默认值**，会话里选过的话会被
/// `read_conversation_external_binding` 用会话记录覆盖。`session_id` 留空，由读路径从会话上接。
pub(crate) fn binding_from_spec(spec: &ExternalAgentSpec) -> ExternalAgentBinding {
    let trimmed = |value: &Option<String>| {
        value
            .clone()
            .filter(|item| !item.trim().is_empty())
            .map(|item| item.trim().to_string())
    };
    ExternalAgentBinding {
        backend: spec.backend.clone(),
        program: trimmed(&spec.program),
        cwd: trimmed(&spec.cwd),
        // 续接 id 跟着会话元数据走，这里从零开始
        session_id: None,
        model: trimmed(&spec.model),
        thinking_level: trimmed(&spec.thinking_level),
    }
}

/// 会话上留着的绑定与这一轮要起的 外部智能体 是不是同一个可执行体。
///
/// 按「实际会起的程序」比，不按文件名主干：`tools/a/codex.cmd` 与 `tools/b/codex.cmd` 是两个
/// 不同的可执行体，同名不代表同一个——有差异就宁可新建会话，不拿旧 id 去续别人的会话。
/// 缺省 program 归到适配器的默认程序名，与 `external_client_for` 的选择一致。
/// 模型与档位不参与比较：换模型或档位仍然续接。
pub(crate) fn same_external_cli_identity(
    stored: &ExternalAgentBinding,
    fresh: &ExternalAgentBinding,
) -> bool {
    match (
        external_cli_target(&stored.backend, stored.program.as_deref()),
        external_cli_target(&fresh.backend, fresh.program.as_deref()),
    ) {
        (Some(stored_target), Some(fresh_target)) => stored_target == fresh_target,
        // 有一侧根本起不了：不是「同一个 外部智能体」，不续接。
        _ => false,
    }
}

/// 这一轮实际会起的可执行体：`(家族, 程序)`。
///
/// 选择逻辑与 `external_client_for` 同一套：`claude` / `codex` 走各自适配器，缺省用适配器
/// 自带的默认程序名（`claude` / `codex`）；其余 backend 走 `acp_launch`，起不了就是起不了。
///
/// backend 名先归一化成小写再比较（认人、写入、模型发现三处都做了归一化，分派不做会让
/// 手写成 `Claude` 的配置在扫描页显示「已启用」、发消息却报「不认识的后端」）；
/// 程序名保持原样——不同目录下的同名文件本来就是两个不同的可执行体。
pub(crate) fn external_cli_target(backend: &str, program: Option<&str>) -> Option<(String, String)> {
    // backend 大小写不敏感：认人、写入、模型发现三处都做了归一化（`eq_ignore_ascii_case` /
    // `to_ascii_lowercase`），唯独分派精确匹配，会让手写成 `Claude` 的配置在扫描页
    // 显示「已启用」、发消息却报「不认识的后端」。
    let backend = backend.trim().to_ascii_lowercase();
    let explicit = program.map(str::trim).filter(|value| !value.is_empty());
    // codebuddy 是 Claude Code 的 fork：`codebuddy --help` 与实跑波形都核过，`--print`、
    // `--output-format stream-json`、`--input-format stream-json`、`--model`、`--effort`、
    // `--resume` 这一组参数与事件形状和 claude 一致，所以复用 claude 适配器。
    //
    // 家族记 "claude" 而不是 "codebuddy"：续接判据比的是 `(家族, 程序)`（见
    // `same_external_cli`），家族相同、程序不同就已经区分开了；把 codebuddy 记成自己的
    // 家族反而会让「同一份 claude 适配器」在两条族名下各存一份判断。
    let (family, default_program) = match backend.as_str() {
        "claude" => ("claude".to_string(), "claude".to_string()),
        "codebuddy" => ("claude".to_string(), "codebuddy".to_string()),
        "codex" => ("codex".to_string(), "codex".to_string()),
        // dsh 有自己的 headless NDJSON 协议（不是 ACP、也不是 claude 的 stream-json），
        // 单独一族；程序名就是 `dsh`。
        "dsh" => ("dsh".to_string(), "dsh".to_string()),
        // pi 走 headless JSON 事件流（`pi -p --mode json`，提示词写 stdin、读到 EOF 才开工），
        // 同样既不是 ACP 也不是 claude 的 stream-json，单独一族；程序名就是 `pi`。
        "pi" => ("pi".to_string(), "pi".to_string()),
        // copilot 走 `--output-format json` 的 NDJSON 事件流，自成一族。Windows 上它还牵
        // 涉 npm `.cmd` 垫片会重新分词 argv 的问题（见 copilot.rs 的 shim 反推）。
        "copilot" => ("copilot".to_string(), "copilot".to_string()),
        // muse 走 MSP 协议（JSON-RPC over stdio，`muse serve` 起进程），与 ACP 同族不同
        // 词汇，不能落进下面的 ACP 兜底——`acp_launch("muse")` 给的是 ACP 参数，起不来。
        "muse" => ("muse".to_string(), "muse".to_string()),
        other => {
            let (default_program, _) = acp_launch(other)?;
            (format!("acp:{other}"), default_program.to_string())
        }
    };
    Some((family, explicit.map(str::to_string).unwrap_or(default_program)))
}

/// 把这一轮拿到的续接 id 写回会话绑定，下一次执行从这里续上。
///
/// `is_delegate_conversation` 由调用方从本轮开头已经取到的委托快照给出，这里不再整读一次。
/// 委托线程不续接：一次委托只跑一次，跑完即归档，没有第二轮；它的会话也不在正式库里，
/// 读 binding 那条路径根本不会经过它。写进去没有读取方，所以直接跳过。
fn write_back_external_session_id(
    state: &AppState,
    conversation_id: &str,
    binding: &ExternalAgentBinding,
    session_id: Option<&str>,
    is_delegate_conversation: bool,
) -> Result<(), String> {
    if is_delegate_conversation {
        return Ok(());
    }
    let Some(session_id) = session_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    if binding.session_id.as_deref() == Some(session_id) {
        return Ok(());
    }
    let mut next = binding.clone();
    next.session_id = Some(session_id.to_string());
    // 模型与档位跟续接 id 一起留在会话上：它们本来就是这条会话的选择。
    // 智能体上那份是新建时的默认值，不再回头覆盖已有会话。
    conversation_service_v2().apply_external_metadata_patch(
        state,
        conversation_id,
        "external_turn_session_id",
        ConversationExternalMetadataPatch {
            external_agent: Some(Some(next)),
            ..Default::default()
        },
    )?;
    Ok(())
}

/// 按 backend 名字取一个适配器。不认识的 backend 返回 `None`，由调用方报错。
///
/// `attachments` 只被 ACP 分支消费：其余通道没有内容块，附件在调用方已落到正文里。
fn external_client_for(
    backend: &str,
    program: Option<&str>,
    attachments: Vec<AcpPromptAttachment>,
) -> Option<Box<dyn ExternalAgentClient>> {
    let program = program.map(str::trim).filter(|value| !value.is_empty());
    let backend = backend.trim().to_ascii_lowercase();
    match backend.as_str() {
        // codebuddy 与 claude 同协议，共用这一个适配器。缺省程序名取 backend 自己：
        // 人格里没写 program 时，codebuddy 必须起 `codebuddy`，不能落回适配器默认的
        // `claude`——那会安静地跑错一家 外部智能体。
        "claude" | "codebuddy" => {
            let client = ClaudeClient::new().with_program(program.unwrap_or(backend.as_str()));
            Some(Box::new(client))
        }
        "codex" => {
            let mut client = CodexClient::new();
            if let Some(program) = program {
                client = client.with_program(program);
            }
            Some(Box::new(client))
        }
        // dsh 走自己的 headless NDJSON 协议：起 `dsh --profile headless --json -`，
        // 任务写 stdin、读到 EOF 才开工（见 `dsh.rs` 模块文档）。
        "dsh" => {
            let mut client = DshClient::new();
            if let Some(program) = program {
                client = client.with_program(program);
            }
            Some(Box::new(client))
        }
        // pi 走自己的 headless JSON 事件流：起 `pi -p --mode json`，提示词写 stdin、
        // 读到 EOF 才开工（见 `pi.rs` 模块文档）。
        "pi" => {
            let mut client = PiClient::new();
            if let Some(program) = program {
                client = client.with_program(program);
            }
            Some(Box::new(client))
        }
        // copilot 走 `--output-format json` 的 NDJSON 事件流（见 `copilot.rs` 模块文档）。
        "copilot" => {
            let mut client = CopilotClient::new();
            if let Some(program) = program {
                client = client.with_program(program);
            }
            Some(Box::new(client))
        }
        // muse 走 MSP 协议（见 `muse.rs` 模块文档）。它和 ACP 都是 JSON-RPC over stdio，
        // 但方法词汇不同，不能落进下面的 ACP 兜底。
        "muse" => {
            let mut client = MuseClient::new();
            if let Some(program) = program {
                client = client.with_program(program);
            }
            Some(Box::new(client))
        }
        // 走 ACP 的家共用这一份底座，差别只在于可执行文件与启动参数（口径见 `acp_launch`）。
        other => {
            let (default_program, args) = acp_launch(other)?;
            let program = program.unwrap_or(default_program);
            Some(Box::new(
                AcpClient::new(program)
                    .with_args(args.iter().map(|arg| arg.to_string()).collect())
                    .with_attachments(attachments),
            ))
        }
    }
}

/// 请对端清会话的结果。统一收尾入口只记日志、不关心它；全新上下文投递要靠它决定发不发。
pub(crate) enum ExternalSessionDeleteOutcome {
    /// 对端已清掉。
    Deleted,
    /// 对端不支持清理，历史仍在。
    Unsupported,
    /// 没动对端：id 为空，或后端不认识、不知道该怎么删。
    Skipped,
    /// 对端报错，是否已清不确定。
    Failed(String),
}

/// 请对端清掉一条外部会话，并如实记录这家到底办没办。
///
/// 只在 `run_turn` 已返回、对端进程已退出之后调用。任何失败都只记日志：
/// 清理是收尾动作，不能反过来阻断调用方。
pub(crate) async fn delete_external_session_for_binding(
    conversation_id: &str,
    binding: &ExternalAgentBinding,
    session_id: &str,
) -> ExternalSessionDeleteOutcome {
    let session_id = session_id.trim();
    if session_id.is_empty() {
        return ExternalSessionDeleteOutcome::Skipped;
    }
    let backend = binding.backend.trim();
    let Some(client) = external_client_for(&binding.backend, binding.program.as_deref(), Vec::new())
    else {
        runtime_log_warn(format!(
            "[外部agent] 跳过 任务=清理外部会话 会话={conversation_id} 后端={backend} 原因=不认识的后端"
        ));
        return ExternalSessionDeleteOutcome::Skipped;
    };
    match client.delete_session(session_id).await {
        Ok(true) => {
            runtime_log_info(format!(
                "[外部agent] 完成 任务=清理外部会话 会话={conversation_id} 后端={backend} 对端会话={session_id}"
            ));
            ExternalSessionDeleteOutcome::Deleted
        }
        Ok(false) => {
            runtime_log_info(format!(
                "[外部agent] 跳过 任务=清理外部会话 会话={conversation_id} 后端={backend} 原因=该后端不支持清理"
            ));
            ExternalSessionDeleteOutcome::Unsupported
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[外部agent] 失败 任务=清理外部会话 会话={conversation_id} 后端={backend} 对端会话={session_id} 原因={err}"
            ));
            ExternalSessionDeleteOutcome::Failed(err.to_string())
        }
    }
}

/// 删除会话上绑定的外部会话，然后无论成败都摘掉续接 id。
///
/// 会话仍在执行时整体跳过：对端进程可能还活着，这时删会话的行为不可靠。
/// 摘掉续接 id 之后下一轮会新开会话，不会再连一条已归档的会话。
pub(crate) async fn delete_bound_external_session(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    match get_conversation_runtime_state(state, conversation_id) {
        Ok(MainSessionState::Idle) => {}
        Ok(_) => {
            runtime_log_warn(format!(
                "[外部agent] 跳过 任务=清理外部会话 会话={conversation_id} 原因=会话仍在执行，对端进程未退出"
            ));
            return;
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[外部agent] 跳过 任务=清理外部会话 会话={conversation_id} 原因=读取运行态失败 {err}"
            ));
            return;
        }
    }
    let Some(binding) = read_conversation_external_binding(state, conversation_id) else {
        return;
    };
    let Some(session_id) = binding
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    else {
        return;
    };
    delete_external_session_for_binding(conversation_id, &binding, &session_id).await;

    let mut next = binding.clone();
    next.session_id = None;
    if let Err(err) = conversation_service_v2().apply_external_metadata_patch(
        state,
        conversation_id,
        "external_turn_delete_session",
        ConversationExternalMetadataPatch {
            external_agent: Some(Some(next)),
            ..Default::default()
        },
    ) {
        runtime_log_warn(format!(
            "[外部agent] 失败 任务=摘除外部续接绑定 会话={conversation_id} 原因={err}"
        ));
    }
}

/// 全新上下文投递前的对端清理结果：决定这封信能不能发、回执怎么写。
pub(crate) enum ExternalSessionClearOutcome {
    /// 会话上原本就没有续接会话，无需清理。
    NothingBound,
    /// 旧对端会话已清掉，下一轮会新开一条。
    Cleared,
    /// 对端不支持清理：本地断代了，但对端历史仍在。
    PeerUnsupported,
}

/// 清不掉就没法保证断代，按类别告诉调用方是哪一种。
pub(crate) enum ExternalSessionClearError {
    /// 队员会话仍在执行，对端进程可能还活着，这时不能动。
    Busy,
    /// 读不到运行态，无法确认会话空闲。
    StateReadFailed(String),
    /// 对端删除报错，或后端不认识、无法确认已清。
    DeleteFailed(String),
    /// 对端清掉了，但本地续接 id 摘不下来：下一轮仍会连回旧会话。
    UnbindFailed(String),
}

/// 给 `team_send context=fresh` 用：先确认会话空闲，再清对端、摘续接 id。
///
/// 与 [`delete_bound_external_session`] 的区别只有「把结果交出去」：那条统一入口在请离
/// 与清空上下文里只记日志，而全新上下文必须分清「没得清 / 已清 / 对端不支持 / 没清成」
/// 才能决定这封信发不发。删除与写回仍复用同两个函数，不另起一套删除逻辑。
pub(crate) async fn clear_bound_external_session_for_fresh_send(
    state: &AppState,
    conversation_id: &str,
) -> Result<ExternalSessionClearOutcome, ExternalSessionClearError> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(ExternalSessionClearOutcome::NothingBound);
    }
    match get_conversation_runtime_state(state, conversation_id) {
        Ok(MainSessionState::Idle) => {}
        Ok(_) => return Err(ExternalSessionClearError::Busy),
        Err(err) => return Err(ExternalSessionClearError::StateReadFailed(err)),
    }
    let Some(binding) = read_conversation_external_binding(state, conversation_id) else {
        return Ok(ExternalSessionClearOutcome::NothingBound);
    };
    let Some(session_id) = binding
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    else {
        return Ok(ExternalSessionClearOutcome::NothingBound);
    };
    let outcome = match
        delete_external_session_for_binding(conversation_id, &binding, &session_id).await
    {
        ExternalSessionDeleteOutcome::Deleted => ExternalSessionClearOutcome::Cleared,
        ExternalSessionDeleteOutcome::Unsupported => ExternalSessionClearOutcome::PeerUnsupported,
        ExternalSessionDeleteOutcome::Skipped => {
            return Err(ExternalSessionClearError::DeleteFailed(format!(
                "无法确认对端会话已清理（后端={}）",
                binding.backend.trim()
            )))
        }
        ExternalSessionDeleteOutcome::Failed(err) => {
            return Err(ExternalSessionClearError::DeleteFailed(err))
        }
    };

    let mut next = binding.clone();
    next.session_id = None;
    if let Err(err) = conversation_service_v2().apply_external_metadata_patch(
        state,
        conversation_id,
        "external_turn_fresh_send_clear_session",
        ConversationExternalMetadataPatch {
            external_agent: Some(Some(next)),
            ..Default::default()
        },
    ) {
        return Err(ExternalSessionClearError::UnbindFailed(err));
    }
    Ok(outcome)
}

/// 这一轮的会话是不是委托线程。
///
/// 委托线程的消息不在正式会话库里，只在委托运行时里；判据用「能不能从委托运行时取到
/// 这份会话」，不去认 `delegate-` 前缀——前缀是存储实现的细节，改一次这里就漏判。
/// 取到的是快照，后续每一步写入都重新取一次，避免拿着旧快照覆盖别的写入。
fn resolve_delegate_conversation(state: &AppState, conversation_id: &str) -> Option<Conversation> {
    delegate_runtime_thread_conversation_get(state, conversation_id)
        .ok()
        .flatten()
}

/// 工作目录：显式给了就用；否则取会话的默认工作区；再否则取锁定根；最后落进程当前目录。
///
/// 前两级复用终端、计划工具、工具审查都在用的 `terminal_default_workspace_for_conversation_resolved`：
/// 它取会话 `shell_workspaces` 里的主项、处理远程联系人会话的自有工作区、没有主工作区时落到助手空间。
/// 只读 `shell_workspace_path`（锁定根，常态为空）会让 外部智能体 落到 PAI 进程自己的目录里跑，
/// 改错的地方都不知道在哪。
fn resolve_external_cwd(
    state: &AppState,
    conversation_id: &str,
    explicit: Option<&str>,
    delegate_conversation: Option<&Conversation>,
) -> String {
    if let Some(value) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        return value.to_string();
    }
    // 委托会话的工作区只在委托运行时快照里，`get_conversation_meta` 查不到它；
    // 它本身已是完整 `Conversation`，直接按同一口径解析。
    if let Some(path) = delegate_conversation
        .and_then(|conversation| {
            terminal_default_workspace_for_conversation_resolved(state, Some(conversation)).ok()
        })
        .map(|workspace| workspace.path.to_string_lossy().into_owned())
    {
        return path;
    }
    let conversation_record = conversation_service_v2()
        .get_conversation_metadata_record(state, conversation_id)
        .ok();
    if let Some(path) = conversation_record
        .as_ref()
        .and_then(|conversation| {
            terminal_default_workspace_for_conversation_resolved(state, Some(conversation)).ok()
        })
        .map(|workspace| workspace.path.to_string_lossy().into_owned())
    {
        return path;
    }
    // 锁定根只在目录确实存在时用：配置指向已删目录会让 spawn 直接失败。
    let locked_root = conversation_record
        .as_ref()
        .and_then(|conversation| conversation.shell_workspace_path.as_deref())
        .or_else(|| delegate_conversation.and_then(|conversation| conversation.shell_workspace_path.as_deref()))
        .map(str::trim)
        .filter(|value| !value.is_empty() && Path::new(value).is_dir());
    if let Some(value) = locked_root {
        return value.to_string();
    }
    std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 正文增量。
fn push_text_delta(batcher: &DeltaBatcher<'_>, request_id: &str, text: String) {
    batcher.push(AssistantDeltaEvent {
        delta: text,
        kind: None,
        request_id: Some(request_id.to_string()),
        activation_id: Some(request_id.to_string()),
        phase_id: None,
        reason: None,
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: None,
        stream_cache: None,
    });
}

/// 思考增量。
fn push_thinking_delta(batcher: &DeltaBatcher<'_>, request_id: &str, text: String) {
    batcher.push(AssistantDeltaEvent {
        delta: text,
        kind: Some("activity_reasoning_delta".to_string()),
        request_id: Some(request_id.to_string()),
        activation_id: Some(request_id.to_string()),
        phase_id: None,
        reason: None,
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: None,
        stream_cache: None,
    });
}

/// 收尾：告诉前端这一轮结束了。
fn push_round_completed(
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
    conversation_id: &str,
    request_id: &str,
    assistant_text: &str,
    failed: Option<&str>,
) {
    let message = serde_json::json!({
        "conversationId": conversation_id.trim(),
        "activationId": request_id,
        "requestId": request_id,
        "assistantText": assistant_text,
        "archivedBeforeSend": false,
        "error": failed,
    })
    .to_string();
    let _ = on_delta.send(AssistantDeltaEvent {
        delta: String::new(),
        kind: Some("round_completed".to_string()),
        request_id: Some(request_id.to_string()),
        activation_id: Some(request_id.to_string()),
        phase_id: None,
        reason: failed.map(|_| "external_failed".to_string()),
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: Some(message),
        stream_cache: None,
    });
}

/// 跑一轮外部执行：落用户消息、建 assistant 空壳、收流推给前端、收尾落最终正文。
/// 这一轮要发给外部智能体 的正文。
///
/// 四个来源按优先级取：`text` → `displayText` → `parts` 里的文本块 → `extra_text_blocks`。
/// 前端发消息时正文通常走第三个，前两个都是空的——只读前两个就会得到「正文为空」。
///
/// 判空用 `trim`，交付用原文：首尾空行、段首缩进、多段之间的空行都是用户写下的东西，
/// 提示词在 外部智能体 那边会被原样读进去，这里替它裁一刀，等于悄悄改了用户的话。
fn external_turn_user_text(input: &SendChatRequest) -> String {
    let payload = &input.payload;
    let non_blank = |value: &&str| !value.trim().is_empty();
    if let Some(text) = payload.text.as_deref().filter(non_blank) {
        return text.to_string();
    }
    if let Some(text) = payload.display_text.as_deref().filter(non_blank) {
        return text.to_string();
    }
    if let Some(parts) = payload.parts.as_ref() {
        let from_parts = parts
            .iter()
            .filter_map(|part| match part {
                crate::ChatIngressPart::Text { text } => Some(text.as_str()),
                crate::ChatIngressPart::Attachment { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !from_parts.trim().is_empty() {
            return from_parts;
        }
    }
    // 带系统块发送时正文只在这些块里：前端允许 `text` 为空、只要块不为空。
    // 少了这一路，外部通道会把一条本来有内容的消息判成空正文并直接报错。
    let from_blocks = payload
        .extra_text_blocks
        .as_ref()
        .map(|blocks| {
            blocks
                .iter()
                .map(String::as_str)
                // 纯空白块只是排版残留：留着会在正文里插一行空行，前端也已经把它们标成无内容的块。
                .filter(|block| !block.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    if from_blocks.trim().is_empty() {
        String::new()
    } else {
        from_blocks
    }
}

/// 一条待发送的附件（用户消息 `parts` 里的图片 / 音频 / 文件拆出来）。
struct RawAttachment {
    path: Option<String>,
    bytes_base64: Option<String>,
    mime: String,
    name: String,
}

/// 这一轮外部执行要带出去的附件，分两路：
///
/// - `blocks`：ACP 通道能直接作为内容块发送的部分（图片 / 资源链接）；
/// - `fallback_lines`：正文末尾要追加的路径行（非 ACP 通道的全部附件、以及 ACP 发不了块的附件）。
///
/// 两条路都走不到的情况只剩「附件既无路径也无内容」，此时也留一行可见说明，不静默丢。
#[derive(Default)]
struct ExternalTurnAttachments {
    blocks: Vec<AcpPromptAttachment>,
    fallback_lines: Vec<String>,
}

/// `data:...;base64,xxxx` → `xxxx`；本来就是裸 base64 时原样返回。
fn strip_base64_data_url(value: &str) -> &str {
    let value = value.trim();
    if value
        .get(..5)
        .map(|prefix| prefix.eq_ignore_ascii_case("data:"))
        .unwrap_or(false)
    {
        if let Some(index) = value.find(";base64,") {
            return value[index + ";base64,".len()..].trim();
        }
    }
    value
}

/// 这个 backend 是不是走 ACP 通道（决定附件能不能作为内容块发出去）。
fn backend_uses_acp(backend: &str, program: Option<&str>) -> bool {
    external_cli_target(backend, program)
        .map(|(family, _)| family.starts_with("acp:"))
        .unwrap_or(false)
}

/// 把附件分成「ACP 块」与「正文路径行」。
///
/// ACP：图片读成 base64 走 `image` 块；其余文件走 `resource_link` 让对端自己读；
/// 都发不了时退回正文路径行。
/// 非 ACP：一律正文路径行（纯文本 stdin / 结构化文本帧都没有内容块）。
async fn collect_external_attachments(
    attachments: &[RawAttachment],
    acp: bool,
) -> ExternalTurnAttachments {
    let mut collected = ExternalTurnAttachments::default();
    for raw in attachments {
        if raw.path.is_none() && raw.bytes_base64.is_none() {
            runtime_log_warn(format!(
                "[聊天] 跳过 任务=外部执行附件 原因=既无路径也无 base64 附件={}",
                display_attachment_name(&raw)
            ));
            collected.fallback_lines.push(format!(
                "[附件] {}（附件既无路径也无内容，无法发送）",
                display_attachment_name(&raw)
            ));
            continue;
        }

        let is_image = raw.mime.to_ascii_lowercase().starts_with("image/");
        if acp {
            if is_image {
                let data = if let Some(bytes) = raw.bytes_base64.clone() {
                    Some(bytes)
                } else if let Some(path) = raw.path.as_deref() {
                    read_attachment_base64(path).await.ok()
                } else {
                    None
                };
                // mimeType 是 image 块的必填项；附件没带 mime 时不猜扩展名，直接退资源链接。
                if let Some(data) = data.filter(|_| !raw.mime.is_empty()) {
                    // 图片块同时带一份可读落点：对端没报 image 能力时降级成 resource_link。
                    let path = match raw.path.clone() {
                        Some(path) => Some(path),
                        None => materialize_attachment_path(&raw).await,
                    };
                    collected.blocks.push(AcpPromptAttachment::Image {
                        mime_type: raw.mime.clone(),
                        data_base64: data,
                        path,
                    });
                    continue;
                }
                match materialize_attachment_path(&raw).await {
                    Some(path) => collected.blocks.push(AcpPromptAttachment::ResourceLink {
                        path,
                        name: display_attachment_name(&raw),
                        mime_type: raw.mime.clone(),
                    }),
                    None => collected.fallback_lines.push(attachment_unreadable_line(
                        is_image,
                        &display_attachment_name(&raw),
                        &raw.mime,
                    )),
                }
                continue;
            }

            match materialize_attachment_path(&raw).await {
                Some(path) => collected.blocks.push(AcpPromptAttachment::ResourceLink {
                    path,
                    name: display_attachment_name(&raw),
                    mime_type: raw.mime.clone(),
                }),
                None => collected.fallback_lines.push(attachment_unreadable_line(
                    is_image,
                    &display_attachment_name(&raw),
                    &raw.mime,
                )),
            }
            continue;
        }

        // 非 ACP：没有内容块可发，所有附件都落到正文路径行。
        match materialize_attachment_path(&raw).await {
            Some(path) => collected
                .fallback_lines
                .push(attachment_path_line(is_image, &path, &raw.mime).await),
            None => collected.fallback_lines.push(attachment_unreadable_line(
                is_image,
                &display_attachment_name(&raw),
                &raw.mime,
            )),
        }
    }
    collected
}

/// 附件的可读落点：原路径，或 base64-only 现场落盘的临时文件。
async fn materialize_attachment_path(raw: &RawAttachment) -> Option<String> {
    if let Some(path) = raw.path.clone() {
        return Some(path);
    }
    let bytes = raw.bytes_base64.as_deref()?;
    match write_attachment_temp_file(&raw.name, &raw.mime, bytes).await {
        Ok(path) => Some(path),
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=外部执行附件落盘 附件={} 原因={err}",
                display_attachment_name(raw)
            ));
            None
        }
    }
}

/// 图片按路径读成 base64；读取失败由调用方退到资源链接/正文路径。
async fn read_attachment_base64(path: &str) -> Result<String, String> {
    use base64::Engine as _;
    let path = path.to_string();
    offload_blocking("external_attachment_read_image", move || {
        std::fs::read(&path)
            .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
            .map_err(|err| format!("读取失败：{err}"))
    })
    .await
}

/// 把只有 base64 的附件落成一个可读临时文件，供外部 agent 按路径读取。
async fn write_attachment_temp_file(
    name: &str,
    mime: &str,
    bytes_base64: &str,
) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bytes_base64)
        .map_err(|err| format!("base64 解码失败：{err}"))?;
    let path = attachment_temp_path(name, mime);
    let write_path = path.clone();
    offload_blocking("external_attachment_temp_file", move || {
        std::fs::write(&write_path, bytes).map_err(|err| format!("写入失败：{err}"))
    })
    .await?;
    Ok(path.to_string_lossy().into_owned())
}

fn attachment_temp_path(name: &str, mime: &str) -> std::path::PathBuf {
    let base = sanitize_attachment_name(name).unwrap_or_else(|| "attachment".to_string());
    std::env::temp_dir().join(format!(
        "pai-external-{}-{}{}",
        Uuid::new_v4(),
        base,
        attachment_extension(name, mime)
    ))
}

/// 去掉路径分隔符与 Windows 保留字符，避免临时文件名把目录撑开。
fn sanitize_attachment_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let file_name = Path::new(trimmed).file_name()?.to_string_lossy().to_string();
    let cleaned: String = file_name
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// 优先沿用附件名自带的扩展名，没有才按 mime 推导（不猜未知 mime）。
fn attachment_extension(name: &str, mime: &str) -> String {
    if let Some((_, extension)) = name.rsplit_once('.') {
        let extension = extension.trim();
        if !extension.is_empty()
            && extension.len() <= 8
            && extension.chars().all(|character| character.is_ascii_alphanumeric())
        {
            return format!(".{extension}");
        }
    }
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => ".png".to_string(),
        "image/jpeg" | "image/jpg" => ".jpg".to_string(),
        "image/gif" => ".gif".to_string(),
        "image/webp" => ".webp".to_string(),
        "image/bmp" => ".bmp".to_string(),
        "application/pdf" => ".pdf".to_string(),
        "text/plain" => ".txt".to_string(),
        "text/markdown" => ".md".to_string(),
        "application/json" => ".json".to_string(),
        "text/csv" => ".csv".to_string(),
        _ => String::new(),
    }
}

fn display_attachment_name(raw: &RawAttachment) -> String {
    if !raw.name.is_empty() {
        return raw.name.clone();
    }
    if let Some(path) = raw.path.as_deref() {
        if let Some(name) = Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy().trim().to_string())
            .filter(|name| !name.is_empty())
        {
            return name;
        }
        return path.to_string();
    }
    "attachment".to_string()
}

/// 正文兜底行：`[附件图片] path（WxH）` / `[附件文件] path（mime）`。
async fn attachment_path_line(is_image: bool, path: &str, mime: &str) -> String {
    if is_image {
        return match image_dimension_label(path).await {
            Some(dimensions) => format!("[附件图片] {path}（{dimensions}）"),
            None => format!("[附件图片] {path}"),
        };
    }
    if mime.is_empty() {
        format!("[附件文件] {path}")
    } else {
        format!("[附件文件] {path}（{mime}）")
    }
}

/// 图片尺寸只用于把路径行写得更可读；读不出来就不写，不影响附件本身。
async fn image_dimension_label(path: &str) -> Option<String> {
    let path = path.to_string();
    offload_blocking("external_attachment_image_dimensions", move || {
        Ok(image::image_dimensions(&path)
            .ok()
            .map(|(width, height)| format!("{width}x{height}")))
    })
    .await
    .ok()
    .flatten()
}

/// 连可读落点都造不出来时的可见说明：宁可让用户看到「读不到」，也不要静默丢。
fn attachment_unreadable_line(is_image: bool, name: &str, mime: &str) -> String {
    let kind = if is_image { "附件图片" } else { "附件文件" };
    if mime.is_empty() {
        format!("[{kind}] {name}（无法落盘，外部 agent 读不到）")
    } else {
        format!("[{kind}] {name}（{mime}，无法落盘，外部 agent 读不到）")
    }
}

/// 把附件路径行拼到正文末尾：正文为空时它就是正文。
fn prompt_text_with_attachments(user_text: &str, fallback_lines: &[String]) -> String {
    if fallback_lines.is_empty() {
        return user_text.to_string();
    }
    let appended = fallback_lines.join("\n");
    if user_text.trim().is_empty() {
        appended
    } else {
        format!("{user_text}\n\n{appended}")
    }
}

/// 通道先关时怎么定这一轮的终态。
///
/// 执行任务的结论优先：通道关闭只说明「发不出去了」，不等于对端正常答完。
/// 把这两件事混为一谈，起进程失败会被读成「跑完了、什么都没说」——界面上
/// 只剩一条空回复，连错误都拿不到。
fn resolve_closed_channel_stop(
    outcome: Result<Result<ExternalTurnOutput, String>, String>,
) -> (
    Option<String>,
    ExternalStopReason,
    Option<serde_json::Value>,
) {
    match outcome {
        Ok(Ok(output)) => (output.session_id, output.stop_reason, output.usage),
        Ok(Err(reason)) => (None, ExternalStopReason::Failed(reason), None),
        Err(reason) => (None, ExternalStopReason::Failed(reason), None),
    }
}

/// 对端应答里的 `usage` → 落盘用的四元组 `u:[输入, 输出, 缓存读, 缓存写]`。
///
/// 外部轮次用量原值落盘成 8 元组，顺序与 `usage_value_to_usage_octuple` 一致：
/// `[inputTokens, outputTokens, totalTokens, cachedReadTokens, cachedWriteTokens, 0, 0, thoughtTokens]`。
/// 绝不在存储层把 `cachedReadTokens` 加进 `inputTokens`；命中率口径由前端展示计算层处理。
///
/// 读不到输入就算「没收到用量」，不写全 0 的假数据；`0` 本身是合法的真值。
fn external_usage_octuple(usage: &serde_json::Value) -> Option<[u64; 8]> {
    // 各家字段命名不一定一致：ACP 规范用 camelCase，这里顺手认 snake_case，
    // 免得换一家 外部智能体 就整轮用量静默消失。
    let read = |camel: &str, snake: &str| {
        usage
            .get(camel)
            .and_then(serde_json::Value::as_u64)
            .or_else(|| usage.get(snake).and_then(serde_json::Value::as_u64))
    };
    let input = read("inputTokens", "input_tokens")?;
    let output = read("outputTokens", "output_tokens").unwrap_or(0);
    let total = read("totalTokens", "total_tokens").unwrap_or(0);
    let cache_read = read("cachedReadTokens", "cached_read_tokens").unwrap_or(0);
    let cache_write = read("cachedWriteTokens", "cached_write_tokens").unwrap_or(0);
    let thought = read("thoughtTokens", "thought_tokens")
        .or_else(|| read("reasoningTokens", "reasoning_tokens"))
        .unwrap_or(0);
    Some([input, output, total, cache_read, cache_write, 0, 0, thought])
}

/// 一条工具事件落盘：交给会话服务，它按 `conversation_id` 决定落普通会话库还是委托运行时。
///
/// 单条事件一条一条写：调用到了存调用，结果到了存结果。成对入口不在这里用——外部事件
/// 天然会缺一半（尾帧、取消、对端只发了一半），成对写入要么失败、要么逼我们编另一条。
async fn persist_external_tool_event(
    state: &AppState,
    conversation_id: &str,
    assistant_message_id: &str,
    tool_event: serde_json::Value,
) -> Result<(), String> {
    let state = state.clone();
    let conversation_id = conversation_id.to_string();
    let assistant_message_id = assistant_message_id.to_string();
    offload_blocking("persist_external_tool_event", move || {
        conversation_service_v2()
            .append_single_tool_event_to_assistant_message(
                &state,
                &AssistantMessageToolEventAppendInput {
                    conversation_id,
                    assistant_message_id,
                    tool_event,
                },
            )
            .map(|_| ())
    })
    .await
}

/// 最终正文落盘：同样交给会话服务分路。
async fn persist_external_final_text(
    state: &AppState,
    conversation_id: &str,
    assistant_message_id: &str,
    final_text: &str,
    reasoning_text: Option<&str>,
    usage_octuple: Option<[u64; 8]>,
    context_usage: Option<(u64, u64)>,
) -> Result<(), String> {
    let state = state.clone();
    let conversation_id = conversation_id.to_string();
    let assistant_message_id = assistant_message_id.to_string();
    let final_text = final_text.to_string();
    let reasoning_text = reasoning_text.map(ToOwned::to_owned);
    let provider_meta_patch = external_provider_meta_patch(usage_octuple, context_usage);
    offload_blocking("persist_external_final_text", move || {
        conversation_service_v2()
            .append_final_text_to_assistant_message(
                &state,
                &AssistantMessageFinalTextAppendInput {
                    conversation_id,
                    assistant_message_id,
                    final_text,
                    reasoning_text,
                    provider_meta_patch,
                    meme_annotations: None,
                },
            )
            .map(|_| ())
    })
    .await
}

/// 一轮外部执行要落进 `provider_meta` 的两块量：分项四元组 `u` 与上下文占用水位。
///
/// 两块都可能没有：应答没带 `usage` 就没有 `u`，一轮里没收到 `usage_update` 就没有水位。
/// 都拿不到时返回 `None`——不写任何字段，也不补 0。
///
/// 占用键沿用内部那一份（`merge_last_tool_call_usage_into_provider_meta` 写的同一组）：
/// `providerPromptTokens` / `effectivePromptTokens` / `effectivePromptSource` /
/// `contextWindowTokens` / `contextUsageRatio` / `contextUsagePercent`。
///
/// 窗口用的是**对端自己报的** `size`，不是本会话选中的 API 配置那份：外部模型的窗口
/// 与 `resolve_selected_api_config` 里的数字是两个来源，借用后者会算出与用户所见不符的占用率。
fn external_provider_meta_patch(
    usage_octuple: Option<[u64; 8]>,
    context_usage: Option<(u64, u64)>,
) -> Option<serde_json::Value> {
    let mut patch = serde_json::Map::new();
    // 用量 8 元组 `u`：与 `usage_value_to_usage_octuple` 同一顺序，原值落盘不做合成。
    if let Some(octuple) = usage_octuple {
        patch.insert("u".to_string(), serde_json::json!(octuple));
    }
    // 窗口为 0 时算不出占用率，这一块就不写（其余字段照旧）。
    if let Some((used, size)) = context_usage.filter(|(_, size)| *size > 0) {
        let ratio = used as f64 / size as f64;
        let percent = (ratio * 100.0).round().clamp(0.0, 100.0) as u32;
        patch.insert("providerPromptTokens".to_string(), serde_json::json!(used));
        patch.insert("effectivePromptTokens".to_string(), serde_json::json!(used));
        patch.insert(
            "effectivePromptSource".to_string(),
            serde_json::json!("external_usage_update"),
        );
        patch.insert("contextWindowTokens".to_string(), serde_json::json!(size));
        patch.insert("contextUsageRatio".to_string(), serde_json::json!(ratio));
        patch.insert(
            "contextUsagePercent".to_string(),
            serde_json::json!(percent),
        );
    }
    if patch.is_empty() {
        return None;
    }
    Some(serde_json::Value::Object(patch))
}

/// 一条工具调用的助手事件。
///
/// 上屏与落盘共用这一份形状：两处各拼一次，迟早会分叉，最后表现为「界面上有、历史里没有」。
fn external_tool_call_event(id: &str, name: &str, input: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "role": "assistant",
        "content": serde_json::Value::Null,
        "tool_calls": [{
            "id": id,
            "call_id": id,
            "type": "function",
            "function": {
                "name": name,
                "arguments": input.to_string(),
            },
        }],
    })
}

/// 落盘版工具调用事件：把本轮在工具调用前产出的思考与正文一起带进事件。
///
/// 上屏走逐条 delta，不需要重复携带内容；历史回放只有事件序列，不带的话这些轮次
/// 就只剩一个工具，刷新后所有正文会被粘到最后一段。
fn external_tool_call_persisted_event(
    id: &str,
    name: &str,
    input: &serde_json::Value,
    round_text: &str,
    round_reasoning: &str,
) -> serde_json::Value {
    let mut event = external_tool_call_event(id, name, input);
    let Some(object) = event.as_object_mut() else {
        return event;
    };
    if !round_text.trim().is_empty() {
        object.insert(
            "content".to_string(),
            serde_json::Value::String(round_text.to_string()),
        );
    }
    if !round_reasoning.trim().is_empty() {
        object.insert(
            "reasoning_content".to_string(),
            serde_json::Value::String(round_reasoning.to_string()),
        );
    }
    event
}

fn external_tool_result_event(id: &str, output: &str, is_error: bool) -> serde_json::Value {
    serde_json::json!({
        "role": "tool",
        "tool_call_id": id,
        "content": output,
        "isError": is_error,
    })
}

/// 外置智能体的待办工具名与步骤数组。
///
/// agy 用 `update_steps`、参数是 `steps[{status, title}]`；其它 外部智能体 的 TodoWrite 一类是
/// `todos[{status, content}]`。这里按语义认，不按后端写死：名字去掉分隔符后含 `todo`，
/// 或正好是 `update_steps` 这几种，就算待办工具。认不出来返回 `None`，什么都不做。
fn external_agent_todo_items(
    name: &str,
    input: &serde_json::Value,
) -> Option<Vec<ConversationTodoItem>> {
    let squeezed: String = name
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' ') && c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let is_todo_tool = matches!(
        squeezed.as_str(),
        "updatesteps" | "updatetodo" | "updatetodos" | "todowrite" | "writetodos" | "updateplan"
    ) || squeezed.contains("todo")
        // Claude Code Desktop 的待办工具带命名空间：`mcp__ccd_turn__update_plan`
        // 去掉分隔符后是 `mcpccdturnupdateplan`，只能按后缀认。
        || squeezed.ends_with("updateplan");
    if !is_todo_tool {
        return None;
    }
    let steps = input
        .get("steps")
        .or_else(|| input.get("todos"))
        .or_else(|| input.get("plan"))
        // Claude Code Desktop 的 `mcp__ccd_turn__update_plan` 把数组叫 items。
        .or_else(|| input.get("items"))
        .and_then(|value| value.as_array())?;
    let items: Vec<ConversationTodoItem> = steps
        .iter()
        .filter_map(|step| {
            let object = step.as_object()?;
            let content = object
                .get("content")
                .or_else(|| object.get("title"))
                // codex 的 update_plan 把这一项叫 step。
                .or_else(|| object.get("step"))
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|text| !text.is_empty())?;
            // 对端的状态比 PAI 多（agy 会给 done / failed / cancelled）。PAI 只有三态，
            // 三态之外一律算已结束：宁可显示成完成，也不要让这一项从清单里消失。
            let status = match object
                .get("status")
                .and_then(|value| value.as_str())
                .unwrap_or("pending")
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "in_progress" | "inprogress" | "running" => "in_progress",
                "pending" | "todo" => "pending",
                _ => "completed",
            };
            Some(ConversationTodoItem {
                content: content.to_string(),
                status: status.to_string(),
            })
        })
        .collect();
    Some(items)
}

/// 把对端待办工具的这一次调用同步进会话待办，让界面清单跟着对端进度走。
///
/// 失败只记日志：待办渲染不上不该把这一轮的工具事件和正文一起拖下水。
fn sync_external_agent_todos(
    state: &AppState,
    conversation_id: &str,
    name: &str,
    input: &serde_json::Value,
) {
    let Some(items) = external_agent_todo_items(name, input) else {
        return;
    };
    if let Err(err) = update_conversation_todos_and_emit(state, conversation_id, items) {
        runtime_log_warn(format!(
            "[聊天] 失败 任务=同步外置智能体待办 会话={conversation_id} 工具={name} 原因={err}"
        ));
    }
}

/// 一轮外部执行的事件累计器。
///
/// 流循环与收尾排空共用这一个消费口。两处各写一遍 match，尾帧就会被漏掉一半：
/// 上一版收尾排空只处理文本增量，思考与工具事件静默消失。新增事件类型也只改这里。
struct ExternalTurnCollector<'a> {
    state: &'a AppState,
    on_delta: &'a tauri::ipc::Channel<AssistantDeltaEvent>,
    batcher: &'a DeltaBatcher<'a>,
    conversation_id: &'a str,
    assistant_message_id: &'a str,
    request_id: &'a str,
    text: String,
    thinking: String,
    /// 当前工具轮次尚未归属的正文与思考。工具调用到达时并入该条调用事件落盘，
    /// 这样历史里每一轮都有自己的思考、正文和工具，不会全粘到最后一段。
    round_text: String,
    round_thinking: String,
    session_id: Option<String>,
    /// 对端 `session/prompt` 应答里的原始 `usage`：这一轮的输入/输出/缓存分项。
    /// 只有能把用量读出来的协议族会给；拿不到就是 `None`，不补 0。
    turn_usage: Option<serde_json::Value>,
    /// 对端最后一帧 `usage_update` 的（已用 token，上下文窗口）。
    ///
    /// 一轮会发两帧：开始那帧 `used=0`、收尾那帧才是真值。后到的覆盖前到的，
    /// 收尾用的就是最后一帧。没收到过就是 `None`，什么都不写。
    context_usage: Option<(u64, u64)>,
    /// 工具事件落盘遇到的第一处失败。
    ///
    /// 不能就地返回：正文才是这一轮的产物，一条工具记录失败不该把正文一起丢掉。
    /// 也不能只打一行日志——那样用户看不见，历史里就静默少一段。收尾时它要变成
    /// 用户看得见的错误（见 `run_external_turn` 末尾的错误汇总）。
    persist_error: Option<String>,
}

impl ExternalTurnCollector<'_> {
    async fn consume(&mut self, event: ExternalStreamEvent) {
        match event {
            ExternalStreamEvent::SessionId(id) => self.session_id = Some(id),
            ExternalStreamEvent::TextDelta(delta) => {
                self.text.push_str(&delta);
                self.round_text.push_str(&delta);
                push_text_delta(self.batcher, self.request_id, delta);
            }
            ExternalStreamEvent::ThinkingDelta(delta) => {
                self.thinking.push_str(&delta);
                self.round_thinking.push_str(&delta);
                push_thinking_delta(self.batcher, self.request_id, delta);
            }
            // 调用一到达就上屏、当场落盘：等结果才显示，慢工具期间界面上什么都看不到；
            // 等结果才落盘，结果没来这一条调用就永远不在历史里。
            ExternalStreamEvent::ToolCall { id, name, input } => {
                // 控制事件之前先把攒着的正文发出去，顺序只能靠这一条。
                self.batcher.flush();
                // 对端的待办工具才是这一轮进度的真值，先同步进会话清单再上屏。
                sync_external_agent_todos(self.state, self.conversation_id, &name, &input);
                let call_event = external_tool_call_event(&id, &name, &input);
                let persisted_call_event = external_tool_call_persisted_event(
                    &id,
                    &name,
                    &input,
                    &self.round_text,
                    &self.round_thinking,
                );
                self.round_text.clear();
                self.round_thinking.clear();
                send_assistant_tool_event(self.on_delta, &call_event);
                self.persist_tool_event(persisted_call_event).await;
            }
            ExternalStreamEvent::ToolResult {
                id,
                output,
                is_error,
            } => {
                // 只存真的结果。调用帧没到时**不**补一条「unknown 调用」：那会把 外部智能体
                // 没发生过的事写进历史；前端对没有对应块的结果本来就静默跳过
                // （`stream_runtime` 的结果投影找不到工具块时什么都不做），补推一帧
                // 只会让人在界面上看到一个不存在的工具。宁可这条结果暂不显示，
                // 也不在历史和界面上各造一次。
                let result_event = external_tool_result_event(&id, &output, is_error);
                self.batcher.flush();
                send_assistant_tool_result_event(self.on_delta, &result_event);
                self.persist_tool_event(result_event).await;
            }
            // 上下文占用水位：ACP 的 `usage_update` 只给「已用 token / 窗口大小」，没有
            // 输入/输出/缓存分项。这里按到达顺序覆盖，收尾时用的就是最后一帧真值，
            // 不会被开头那帧 `used=0` 顶掉；落盘见 `external_provider_meta_patch`。
            ExternalStreamEvent::Usage { used, size } => {
                self.context_usage = Some((used, size));
            }
        }
    }

    /// 一条工具事件落盘。失败只记第一处，收尾时变成可见错误。
    async fn persist_tool_event(&mut self, tool_event: serde_json::Value) {
        if let Err(err) = persist_external_tool_event(
            self.state,
            self.conversation_id,
            self.assistant_message_id,
            tool_event,
        )
        .await
        {
            if self.persist_error.is_none() {
                self.persist_error = Some(format!("外部执行工具事件落盘失败：{err}"));
            }
            runtime_log_warn(format!(
                "[聊天] 失败 任务=外部执行工具事件落盘 会话={} 原因={err}",
                self.conversation_id
            ));
        }
    }
}

async fn run_external_turn(
    input: &SendChatRequest,
    round_attachments: &[RawAttachment],
    binding: &ExternalAgentBinding,
    state: &AppState,
    on_delta: &tauri::ipc::Channel<AssistantDeltaEvent>,
) -> Result<SendChatResult, String> {
    let conversation_id = input
        .session
        .as_ref()
        .and_then(|session| session.conversation_id.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "外部执行需要 conversationId。".to_string())?
        .to_string();
    // 外部执行器按整个会话续接 session，不能为频道远端轮隔离板块和本机管理记录。
    if input.remote_im_activation_sources.iter().any(is_qq_guild_activation) {
        return Err("外部智能体无法隔离 QQ 频道板块，请为频道选择内置模型。".to_string());
    }
    let user_text = external_turn_user_text(input);
    // 附件只有 ACP 通道能当内容块发；其余通道一律落到正文路径行。
    let acp_channel = backend_uses_acp(binding.backend.trim(), binding.program.as_deref());
    let attachments = collect_external_attachments(round_attachments, acp_channel).await;
    let request_text = prompt_text_with_attachments(&user_text, &attachments.fallback_lines);
    if request_text.trim().is_empty() && attachments.blocks.is_empty() {
        // trigger_only 的用户消息由调用方落库，正文也只能由调用方带过来。
        // 少带这一项时要说清是哪一侧缺了，别让后来人猜「是不是 外部智能体 没回话」。
        return Err(if input.trigger_only {
            "外部执行需要非空消息正文：trigger_only 路径由调用方落用户消息，必须同时把本轮原话放进 payload.text。".to_string()
        } else {
            "外部执行需要非空消息正文。".to_string()
        });
    }
    // 只有附件、没有正文时，历史里也别留一条空消息：用带附件路径的那份当正文。
    let user_message_text = if user_text.trim().is_empty() {
        request_text.clone()
    } else {
        user_text.clone()
    };
    let request_id = input
        .trace_id
        .clone()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("ext-{}", Uuid::new_v4()));

    // 委托线程的会话只存在于委托运行时里：这一步先判它，后面每一次写入都要按它分路。
    let delegate_conversation = resolve_delegate_conversation(state, &conversation_id);

    // 两个口径分别来自调用方，不能合成一个字段：
    // - `trigger_only = true`：本轮用户原话已由调用方落库（调度器、远程入站、headless 都先落），
    //   这里只负责 assistant 侧；
    // - `assistant_message_id` 非空：本轮空壳已建好（调度器先建壳再触发），空则本轮自己建。
    //   内置通路判「要不要建壳」用的也是这个字段。
    let reuse_user_message = input.trigger_only;
    let provided_assistant_message_id = input
        .assistant_message_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let reuse_assistant_shell = provided_assistant_message_id.is_some();

    // 1. 用户消息：调用方已落就复用，不再写一条。重复写会在历史里留下两条一样的问句。
    if !reuse_user_message {
        let user_message = ChatMessage {
            id: format!("msg-{}", Uuid::new_v4()),
            role: "user".to_string(),
            created_at: now_iso(),
            speaker_agent_id: input.speaker_agent_id.clone(),
            parts: vec![MessagePart::Text {
                text: user_message_text.clone(),
                reasoning_content: None,
            }],
            extra_text_blocks: Vec::new(),
            provider_meta: None,
            tool_call: None,
            mcp_call: None,
            meme_annotations: None,
        };
        // 委托会话与普通会话都在会话服务里写：它按 conversation_id 决定落哪份存储。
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
    }

    // 2. assistant 空壳：前端靠它的 id 把流式正文拼到同一张卡片上。已有壳就复用。
    let assistant_message_id = provided_assistant_message_id
        .unwrap_or_else(|| format!("msg-{}", Uuid::new_v4()));
    if !reuse_assistant_shell {
        // 空壳的署名是「这一轮谁在执行」，不是「谁发起的」：独立委托里
        // `input.speaker_agent_id` 是发起者（源人格），执行者是 `session.agent_id`
        // （外部智能体）。用错会把回复挂到发起者名下。
        let speaker_agent_id = input
            .session
            .as_ref()
            .map(|session| session.agent_id.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(|| input.speaker_agent_id.clone())
            .unwrap_or_default();
        conversation_service_v2().bootstrap_streaming_assistant_message(
            state,
            &AssistantMessageBootstrapInput {
                conversation_id: conversation_id.clone(),
                assistant_message_id: assistant_message_id.clone(),
                speaker_agent_id,
                created_at: Some(now_iso()),
                provider_meta_patch: None,
                compaction_preserved_messages: None,
            },
        )?;
    }

    // 3. 起外部智能体，边收边推。
    let backend = binding.backend.trim();
    let client = external_client_for(backend, binding.program.as_deref(), attachments.blocks)
        .ok_or_else(|| format!("不认识的外部执行后端：{backend}"))?;
    let cwd = resolve_external_cwd(
        state,
        &conversation_id,
        binding.cwd.as_deref(),
        delegate_conversation.as_ref(),
    );
    let resume_session_id = binding
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let cancel = tokio_util::sync::CancellationToken::new();
    // 父 future 被丢弃时（上游 abort、同步委托超时掐掉），下面 spawn 出去的 stop_watch
    // 与 runner 不随它消失：它们会继续等一个永远不会来的停止信号，外部智能体 进程也就一直跑。
    // drop_guard 在这种情况下取消令牌，两条任务自己收口，进程树跟着被杀。
    // 正常返回时它也触发，但那时 runner 已经结束，没有副作用。
    let _cancel_guard = cancel.clone().drop_guard();

    // 停止信号：外部智能体 不会自己问我们要不要停，只能我们自己盯。
    // 盯的是本轮 request_id，不是会话——同一会话里上一轮的停止信号不该落到这一轮头上。
    let stop_watch = {
        let state = state.clone();
        let cancel = cancel.clone();
        let request_id = request_id.clone();
        tokio::spawn(async move {
            loop {
                // 停止请求会 notify 唤醒；200ms 轮询只是兜底（信号早于等待器注册时）。
                tokio::select! {
                    _ = tokio::time::sleep(EXTERNAL_STOP_POLL_INTERVAL) => {}
                    _ = state.chat_stop_notify.notified() => {}
                }
                if cancel.is_cancelled() {
                    return;
                }
                if round_stop_requested(&state, &[request_id.clone()]) {
                    cancel.cancel();
                    return;
                }
            }
        })
    };

    let (tx, mut rx) = tokio::sync::mpsc::channel::<ExternalStreamEvent>(64);
    let turn = external_turn_request(
        binding,
        request_text.clone(),
        cwd,
        resume_session_id,
        cancel.clone(),
        pai_mcp_servers_for_turn(binding, &conversation_id),
    );
    let mut runner = tokio::spawn(async move { client.run_turn(turn, tx).await });

    // 这一轮的累计状态只有一个持有者：流循环与收尾排空都走它。
    let batcher = DeltaBatcher::new(on_delta);
    let mut collector = ExternalTurnCollector {
        state,
        on_delta,
        batcher: &batcher,
        conversation_id: &conversation_id,
        assistant_message_id: &assistant_message_id,
        request_id: &request_id,
        text: String::new(),
        thinking: String::new(),
        round_text: String::new(),
        round_thinking: String::new(),
        session_id: None,
        turn_usage: None,
        context_usage: None,
        persist_error: None,
    };
    // 循环的出口就是这一轮的终态：两个分支各自 break 出结论，不存在「先给个默认值再被覆盖」。
    let stop_reason: ExternalStopReason = loop {
        tokio::select! {
            // 外部智能体 停顿时已攒的正文不能一直卡着：等下一个事件超时就先发出去。
            event = tokio::time::timeout(DELTA_FLUSH_WINDOW, rx.recv()) => {
                match event {
                    // 所有事件都从这一个口进去：文本、思考、会话 id、工具调用与结果。
                    Ok(Some(event)) => collector.consume(event).await,
                    // 通道先关不等于这一轮正常结束：起进程失败、进程秒退，都会让
                    // 发送端先被丢掉，而两个分支此时同时就绪。这里必须去问执行任务的
                    // 结论，否则失败会被当成「跑完了、什么都没说」，界面上只剩空回复。
                    Ok(None) => {
                        let outcome = match (&mut runner).await {
                            Ok(Ok(output)) => Ok(Ok(output)),
                            Ok(Err(err)) => Ok(Err(err.to_string())),
                            Err(err) => Err(format!("外部执行任务异常：{err}")),
                        };
                        let (closed_session_id, reason, closed_usage) =
                            resolve_closed_channel_stop(outcome);
                        if let Some(id) = closed_session_id {
                            collector.session_id = Some(id);
                        }
                        collector.turn_usage = closed_usage;
                        break reason;
                    }
                    Err(_) => batcher.flush(),
                }
            }
            result = &mut runner => {
                let reason = match result {
                    Ok(Ok(output)) => {
                        if let Some(id) = output.session_id {
                            collector.session_id = Some(id);
                        }
                        // 这一轮的真实用量只在这里给：应答回来才有，取消就没有。
                        collector.turn_usage = output.usage;
                        output.stop_reason
                    }
                    Ok(Err(err)) => ExternalStopReason::Failed(err.to_string()),
                    Err(err) => ExternalStopReason::Failed(format!("外部执行任务异常：{err}")),
                };
                // 进程已经收口，通道里可能还压着最后一帧：文本、思考、工具事件全部走
                // 同一个消费口排空。只处理文本的话，尾帧的思考与工具事件会静默消失。
                while let Ok(event) = rx.try_recv() {
                    collector.consume(event).await;
                }
                break reason;
            }
        }
    };
    stop_watch.abort();

    // 4. 收尾：正文落库 → 续接写回 → 告诉前端。工具事件在到达时就已逐条落盘，
    //    这里不需要再补写任何一条——补写就是在猜 外部智能体 没说过的话。
    let ExternalTurnCollector {
        text,
        thinking,
        round_text,
        round_thinking,
        session_id,
        turn_usage,
        context_usage,
        persist_error,
        ..
    } = collector;

    // 委托一次只跑一次：这一轮结束就不再需要远端会话，请对端清掉。
    // 走到这里 `run_turn` 已返回、对端进程已退出，删除不会撞上活进程。
    if delegate_conversation.is_some() {
        if let Some(session_id) = session_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            delete_external_session_for_binding(&conversation_id, binding, session_id).await;
        }
    }

    let failed_message = match &stop_reason {
        ExternalStopReason::Failed(reason) => Some(reason.clone()),
        _ => None,
    };
    // 正文落盘失败在这里记账，不在现场返回：后面还有续接与可见收尾要走。
    let mut finalize_error: Option<String> = None;
    // 只有思考也算产出：外部智能体 只回了推理、或者正文被取消而思考已经产出时，那一份思考
    // 同样要留在历史里，否则重进会话就什么都没了。
    if text.is_empty()
        && thinking.is_empty()
        && failed_message.is_none()
        && stop_reason == ExternalStopReason::Cancelled
    {
        // 取消且一个字都没产出：assistant 空壳留着，正文为空，由前端显示成「已停止」。
        runtime_log_info(format!(
            "[聊天] 跳过 任务=外部执行收尾写正文 原因=被取消且无正文无思考 会话={conversation_id}"
        ));
    } else {
        let final_text = match &failed_message {
            Some(reason) if round_text.is_empty() && text.is_empty() => {
                format!("外部执行失败：{reason}")
            }
            _ => round_text.clone(),
        };
        // 正文落盘失败不在这里返回：把续接写回、可见收尾都走完，再统一报错。
        // 提前 `?` 出去会让后面每一步都跳过，用户只看到一条 Err，界面停在流式中。
        if let Err(err) = persist_external_final_text(
            state,
            &conversation_id,
            &assistant_message_id,
            &final_text,
            if round_thinking.is_empty() {
                None
            } else {
                Some(round_thinking.as_str())
            },
            turn_usage.as_ref().and_then(external_usage_octuple),
            context_usage,
        )
        .await
        {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=外部执行收尾写正文 会话={conversation_id} 原因={err}"
            ));
            finalize_error = Some(format!("外部执行正文落盘失败：{err}"));
        }
    }

    // 占用环当场跳：`used` / `size` 都是对端这一轮报的真值，窗口用对端自己那份，
    // 不走 `resolve_selected_api_config`（那是本会话选中模型的窗口，两个来源会打架）。
    // 一轮里没收到过 `usage_update` 就是 `None`，不推、不补数。
    if let Some((used, size)) = context_usage {
        emit_context_usage_update(state, &conversation_id, used, size);
    }

    // 续接写回排在正文之后：正文是这一轮的产物，先保住它。
    // 委托线程不写（一次委托只跑一次，没有第二轮可续）。
    let continuation_error = match write_back_external_session_id(
        state,
        &conversation_id,
        binding,
        session_id.as_deref(),
        delegate_conversation.is_some(),
    ) {
        Ok(()) => None,
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=写回外部续接会话 会话={conversation_id} 原因={err}"
            ));
            // 下一轮会新开一个外部会话，界面上看不出来，必须走既有报错出口说明。
            Some(format!("外部执行续接信息写回失败，下一轮将新开会话：{err}"))
        }
    };
    // 报错只报最要紧的那一条，顺序是「根因 → 产物 → 部分历史 → 下一轮」：
    // 外部智能体 自己失败是根因；正文没落盘等于这一轮白跑；工具事件缺一段是历史不全；
    // 续接失败只决定下一轮要不要新开会话。
    let visible_error = failed_message
        .clone()
        .or_else(|| finalize_error.clone())
        .or_else(|| persist_error.clone())
        .or_else(|| continuation_error.clone());

    // 收尾前先把攒着的正文全部发出去：round_completed / trigger_only 的终态都不能越过它。
    batcher.flush();
    // trigger_only 的终态由调度器发（它已经发过 roundStarted），这里再发一次会多出一条终态。
    // 独立委托的通道是 noop，推了也没人收。
    if !input.trigger_only {
        push_round_completed(
            on_delta,
            &conversation_id,
            &request_id,
            &text,
            visible_error.as_deref(),
        );
    }

    // 委托一次只跑一次：用户打断要按既有取消语义返回，否则上游把「空正文 + Ok」
    // 填成「已处理完成」。前台会话保持原样，它的停止由调度层收口。
    if delegate_conversation.is_some() && stop_reason == ExternalStopReason::Cancelled {
        return Err(CHAT_ABORTED_BY_USER_ERROR.to_string());
    }

    if let Some(reason) = failed_message {
        return Err(reason);
    }

    // 正文没落盘：这一轮最要紧的产物没保住，必须让用户看到，不能只留一行日志。
    if let Some(err) = finalize_error {
        return Err(err);
    }

    // 工具事件落盘失败：历史缺了一段。正文已经写进去了，报错只用来告诉用户缺了什么。
    if let Some(err) = persist_error {
        return Err(err);
    }

    // 没有更严重的失败时，续接失败才作为这一轮的报错出去：trigger_only 由调度器
    // 用同一个 Err 发 round_failed，界面可见。正文已经落盘，不会因此丢。
    if let Some(err) = continuation_error {
        return Err(err);
    }

    let assistant_message = match delegate_conversation {
        Some(_) => resolve_delegate_conversation(state, &conversation_id).and_then(|conversation| {
            conversation
                .messages
                .into_iter()
                .find(|message| message.id.trim() == assistant_message_id)
        }),
        None => conversation_service_v2()
            .get_raw_message_by_id(state, &conversation_id, &assistant_message_id)
            .ok(),
    };
    Ok(SendChatResult {
        conversation_id: conversation_id.clone(),
        latest_user_text: user_message_text,
        assistant_text: text.clone(),
        final_response_text: text,
        archived_before_send: false,
        assistant_message,
        provider_prompt_tokens: None,
        estimated_prompt_tokens: None,
        effective_prompt_tokens: None,
        effective_prompt_source: None,
        context_window_tokens: None,
        max_output_tokens: None,
        context_usage_percent: None,
        remote_im_reply_decision: None,
        remote_im_reply_target: None,
        usage: None,
        activation_request_id: Some(request_id),
    })
}

/// 清空外部会话上下文时的失败分类。
///
/// 前两类需要展示给用户（缺参、不是外部会话），最后一类是内部缺陷（读写会话记录失败）。
/// 不用 `String` 承载，是因为调用方要按类别决定提示，而不是解析文本。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(crate) enum ExternalAgentClearContextError {
    MissingConversationId,
    /// 不是外部会话：本地会话没有续接 id 可摘，插边界只会把本地调度切块。
    NotExternalSession,
    Storage { message: String },
}

impl std::fmt::Display for ExternalAgentClearContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingConversationId => write!(f, "清空上下文需要 conversationId。"),
            Self::NotExternalSession => write!(f, "这条会话不是外部智能体会话。"),
            Self::Storage { message } => write!(f, "读写会话记录失败：{message}"),
        }
    }
}

impl From<String> for ExternalAgentClearContextError {
    fn from(message: String) -> Self {
        Self::Storage { message }
    }
}

/// 清空外部会话的上下文：摘掉续接 id，下一轮重新 `session/new`。
///
/// 这里只动会话绑定与消息历史。对端会话的清理在命令入口先由
/// [`delete_bound_external_session`] 完成；本函数保持同步、只碰本地记录。
#[tauri::command]
async fn clear_external_agent_context(
    conversation_id: String,
    state: State<'_, AppState>,
) -> Result<(), ExternalAgentClearContextError> {
    let app_state = state.inner().clone();
    // 先请对端清掉这条外部会话，再摘本地续接 id：两步之后没有任何地方还拿着旧 id。
    // 清理失败只记日志，不阻断清空本身。
    delete_bound_external_session(&app_state, &conversation_id).await;
    offload_blocking_with_error("clear_external_agent_context", move || {
        clear_external_agent_context_inner(&app_state, &conversation_id)
    })
    .await
}

pub(crate) fn clear_external_agent_context_inner(
    state: &AppState,
    conversation_id: &str,
) -> Result<(), ExternalAgentClearContextError> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err(ExternalAgentClearContextError::MissingConversationId);
    }
    // 判据与真实执行同一套：人格上仍是外部智能体才配清空。
    if read_conversation_external_binding(state, conversation_id).is_none() {
        return Err(ExternalAgentClearContextError::NotExternalSession);
    }
    let boundary_message = conversation_service_v2().clear_external_turn_context(state, conversation_id)?;
    emit_compaction_history_flushed_event(state, conversation_id, &[], &boundary_message, false);
    emit_external_context_cleared_usage(state, conversation_id);
    if let Err(err) =
        emit_unarchived_conversation_overview_item_updated_from_state(state, conversation_id)
    {
        runtime_log_warn(format!(
            "[外部agent] 清空上下文后列表项刷新失败 会话={conversation_id} 原因={err}"
        ));
    }
    runtime_log_info(format!(
        "[外部agent] 完成 任务=清空上下文 会话={conversation_id}"
    ));
    Ok(())
}

/// 清空后的占用口径：新会话还没有任何对端用量，圆环直接归零。
///
/// 不能复用 `emit_context_usage_update`——它在 tokens 为 0 时主动跳过，
/// 用来防止「拿不到用量」被误报成 0%。
fn emit_external_context_cleared_usage(state: &AppState, conversation_id: &str) {
    let message = serde_json::json!({
        "conversationId": conversation_id,
        "contextUsagePercent": 0,
        "contextUsageRatio": 0,
        "source": "external_agent_clear_context",
        "eventReason": "external_agent_context_cleared",
    })
    .to_string();
    let event = AssistantDeltaEvent {
        delta: String::new(),
        kind: Some("context_usage_update".to_string()),
        request_id: None,
        activation_id: None,
        phase_id: None,
        reason: Some("external_agent_context_cleared".to_string()),
        tool_name: None,
        tool_call_id: None,
        tool_status: None,
        tool_args: None,
        message: Some(message),
        stream_cache: None,
    };
    emit_assistant_delta_app_event(state, conversation_id, &event);
}

#[cfg(test)]
mod external_cli_target_tests {
    use super::*;

    /// codebuddy 走 claude 那条通道，默认程序名是它自己。
    ///
    /// 两半一起才成立：家族决定用哪个适配器（claude → `ClaudeClient`，参数组是
    /// stream-json 双向），程序名决定起哪个可执行体。只对一半就会错配——家族对了但
    /// 程序名落回适配器默认的 `claude`，就是安静地跑错一家 外部智能体。
    #[test]
    fn codebuddy_runs_through_the_claude_family() {
        assert_eq!(
            external_cli_target("codebuddy", None),
            Some(("claude".to_string(), "codebuddy".to_string()))
        );
        // 人格里显式写了程序名时以它为准（换了安装路径或别名）。
        assert_eq!(
            external_cli_target("codebuddy", Some(r"D:\tools\codebuddy.cmd")),
            Some(("claude".to_string(), r"D:\tools\codebuddy.cmd".to_string()))
        );
    }

    /// 续接判据比的是 (家族, 程序)：同家族不同程序算两家，不能互相续接。
    #[test]
    fn codebuddy_and_claude_are_not_the_same_cli() {
        let claude = external_cli_target("claude", None).expect("claude 可起");
        let codebuddy = external_cli_target("codebuddy", None).expect("codebuddy 可起");
        assert_ne!(
            claude, codebuddy,
            "同一个家族也得靠程序名区分，否则改一家会续接到另一家的会话"
        );
    }

    /// codex 是自己那条通道，别被顺手并进 claude 家族。
    #[test]
    fn codex_keeps_its_own_family() {
        assert_eq!(
            external_cli_target("codex", None),
            Some(("codex".to_string(), "codex".to_string()))
        );
    }

    /// pi 也有自己一族：它走 headless JSON 事件流，不能落进 ACP 那条兜底分支。
    ///
    /// 漏了这条分派时 `external_cli_target("pi", …)` 会去 `acp_launch("pi")` 要参数、
    /// 拿到 None，界面上就是「扫描得到、点开起不了」。
    #[test]
    fn pi_keeps_its_own_family() {
        assert_eq!(
            external_cli_target("pi", None),
            Some(("pi".to_string(), "pi".to_string()))
        );
        assert_eq!(
            external_cli_target("pi", Some(r"D:\tools\pi.cmd")),
            Some(("pi".to_string(), r"D:\tools\pi.cmd".to_string()))
        );
    }

    #[test]
    fn persisted_tool_call_event_should_carry_round_text_and_reasoning() {
        let input = serde_json::json!({ "path": "a.txt" });
        let with_round = external_tool_call_persisted_event(
            "call-a",
            "read",
            &input,
            "我先读取 a.txt。",
            "用户要看 a.txt",
        );
        assert_eq!(with_round["content"], "我先读取 a.txt。");
        assert_eq!(with_round["reasoning_content"], "用户要看 a.txt");
        assert_eq!(with_round["tool_calls"][0]["id"], "call-a");

        let empty_round =
            external_tool_call_persisted_event("call-b", "read", &input, "  ", "");
        assert!(empty_round["content"].is_null());
        assert!(empty_round.get("reasoning_content").is_none());
    }
}
