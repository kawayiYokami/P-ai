//! ACP 底座：把走 `--acp`（JSON-RPC over stdio）的外部智能体当成一路流式请求来调。
//!
//! 一次 `run_turn` = 一条消息 = 一次执行：
//!
//! ```text
//! 起进程 → initialize → session/new（有 resume_session_id 则 session/load）
//!        → session/prompt → 读通知直到 prompt 的应答 → 杀进程树
//! ```
//!
//! 每个外部智能体只在 [`AcpClient`] 上填「可执行文件 + 启动参数」，协议收发共用这一份。
//! 续接靠对端自己的会话存储（`resume_session_id`），进程关掉不影响下次续接。
//!
//! # 谁负责什么
//!
//! - `session/update` 通知 → [`ExternalStreamEvent`]（正文 / 思考 / 工具调用 / 工具结果）。
//! - `session/request_permission` 反向请求 → 自动批准，不打断这一轮。
//! - 取消：先发 `session/cancel` 请对端自己收尾，宽限 [`AcpClient::cancel_grace`] 到点再杀
//!   整棵进程树；终局固定是 [`ExternalStopReason::Cancelled`]。
//! - `usage_update` 通知 → [`ExternalStreamEvent::Usage`]（对端的上下文占用水位）；
//!   这一轮的输入 / 输出 / 缓存分项在 `session/prompt` 应答的 `usage` 里，随
//!   [`ExternalTurnOutput::usage`] 原样带走。`turn_end` 不产生事件，它的信息由应答里的
//!   `stopReason` 承载。
//!
//! # 协议字段的出处
//!
//! 方法名、参数形状、`sessionUpdate` 取值、`stopReason` 取值、权限应答形状，全部读自旧分支
//! `feat/external-agent-executor` 的 `acp/` 实现（那份是 multica 的 1:1 转译）。这里只取帧
//! 形状：方言开关、工具状态机、用量累计那些不复刻。

use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Map, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use external_agent_core::jsonrpc::{
    JsonRpcConnection, JsonRpcFault, JsonRpcHandler, JsonRpcWire,
};
use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStreamEvent, ExternalStopReason,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessSpec, ProcessWire, RunningProcess};

/// 本适配器说话的 ACP 版本。
const PROTOCOL_VERSION: u64 = 1;

/// 取消后默认给对端收尾的宽限。
pub const DEFAULT_CANCEL_GRACE: Duration = Duration::from_secs(2);

/// `session/prompt` 里随正文一起发送的附件块。
///
/// 只描述「怎么作为块发出去」：图片带现成的 base64；其余文件交给对端按 `file://` URI
/// 自己读。正文路径兜底由非 ACP 通道在调用方完成，不在这里造第二套文案。
#[derive(Debug, Clone)]
pub enum AcpPromptAttachment {
    /// 直接内联的图片块（ACP `image`，要求对端 `promptCapabilities.image = true`）。
    ///
    /// 对端没报这项能力时降级成 `resource_link`，所以这里带一份可读落点。
    Image {
        mime_type: String,
        data_base64: String,
        path: Option<String>,
    },
    /// 资源链接块：对端按 URI 自己读取文件（ACP 要求所有 agent 必须支持）。
    ResourceLink {
        path: String,
        name: String,
        mime_type: String,
    },
}

/// ACP 客户端。所有走 `--acp` 的外部智能体共用这一份，只换可执行文件与启动参数。
pub struct AcpClient {
    /// 外部智能体可执行文件。
    pub program: String,
    /// 启动参数，由调用方给全（含 `--acp`），这里不猜。
    pub args: Vec<String>,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
    /// 发出 `session/cancel` 之后等对端自己收尾的宽限。
    pub cancel_grace: Duration,
    /// 这一轮随正文一起发的附件块。
    pub attachments: Vec<AcpPromptAttachment>,
}

impl AcpClient {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            cancel_grace: DEFAULT_CANCEL_GRACE,
            attachments: Vec::new(),
        }
    }

    pub fn with_args(mut self, args: Vec<String>) -> Self {
        self.args = args;
        self
    }

    /// 这一轮随正文一起发的附件块。
    pub fn with_attachments(mut self, attachments: Vec<AcpPromptAttachment>) -> Self {
        self.attachments = attachments;
        self
    }

    pub fn with_env(mut self, env: Vec<(String, String)>) -> Self {
        self.env = env;
        self
    }

    pub fn with_cancel_grace(mut self, cancel_grace: Duration) -> Self {
        self.cancel_grace = cancel_grace;
        self
    }

    /// 在给定通道上跑一次执行。
    ///
    /// 通道做成 trait，是为了让协议层（应答匹配、反向请求、取消宽限）能在进程内假对端上跑：
    /// 那部分才容易写错，不需要起真进程。
    async fn drive<W: JsonRpcWire>(
        &self,
        wire: W,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        let handler = AcpHandler {
            tx,
            session_id: None,
            prompt_sent: false,
        };
        let mut conn =
            JsonRpcConnection::new(wire, handler, req.cancel.clone(), self.cancel_grace);

        let initialized = match conn.call("initialize", initialize_params()).await {
            Ok(result) => result,
            Err(stop) => return Ok(conn.finish(stop)),
        };
        check_protocol_version(&initialized);
        // 规范要求 `image` 块只在 `promptCapabilities.image = true` 时发；没报就当不支持，
        // 图片降级成 `resource_link`，由对端自己读文件，不猜也不硬塞。
        let image_supported = agent_capability_flag(&initialized, &["image"]);

        if let Err(stop) = open_session(&mut conn, &req).await {
            return Ok(conn.finish(stop));
        }
        if let Err(stop) = apply_session_config(&mut conn, &req).await {
            return Ok(conn.finish(stop));
        }

        let session_id = conn.handler.session_id.clone().unwrap_or_default();
        // 从这里开始收到的 update 才是这一轮的产物，之前的一律当历史重放丢弃。
        conn.handler.prompt_sent = true;
        let prompt = match conn
            .call(
                "session/prompt",
                prompt_params(
                    &session_id,
                    &req.prompt,
                    &self.attachments,
                    image_supported,
                ),
            )
            .await
        {
            Ok(result) => result,
            Err(stop) => return Ok(conn.finish(stop)),
        };

        let stop = stop_reason_from(&prompt);
        let mut output = conn.finish(stop);
        // 应答里的 `usage` 原样带走：字段各家不同，解释权归调用方（见 `ExternalTurnOutput`）。
        output.usage = prompt.get("usage").cloned().filter(|value| !value.is_null());
        Ok(output)
    }

    /// 让对端清掉一条会话：initialize → `session/delete`。
    ///
    /// 不等 `session/prompt`，也不读正文：删除的语义完全由对端决定。
    /// codex-acp 把这条请求落成 `thread/archive`，所以对 codex 就是归档。
    async fn drive_delete<W: JsonRpcWire>(
        &self,
        wire: W,
        session_id: &str,
    ) -> Result<(), ExternalAgentError> {
        // 删除期间不会有人要事件；接收端立刻丢掉，通知发送失败由骨架忽略。
        let (tx, _rx) = mpsc::channel(1);
        let handler = AcpHandler {
            tx,
            session_id: None,
            prompt_sent: false,
        };
        let mut conn =
            JsonRpcConnection::new(wire, handler, CancellationToken::new(), self.cancel_grace);
        let initialized = conn
            .call("initialize", initialize_params())
            .await
            .map_err(stop_to_error)?;
        check_protocol_version(&initialized);
        conn.call("session/delete", json!({ "sessionId": session_id }))
            .await
            .map_err(stop_to_error)?;
        conn.wire.kill();
        Ok(())
    }
}

/// `call` 的终局原因翻成适配器错误；删除没有「正常完结」这一档。
fn stop_to_error(stop: ExternalStopReason) -> ExternalAgentError {
    match stop {
        ExternalStopReason::Failed(message) => ExternalAgentError::new(message),
        ExternalStopReason::Cancelled => ExternalAgentError::new("删除会话时对端被取消"),
        ExternalStopReason::Completed => {
            ExternalAgentError::new("删除会话不该以正常完结返回")
        }
    }
}

#[async_trait]
impl ExternalAgentClient for AcpClient {
    async fn run_turn(
        &self,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: self.args.clone(),
            env: self.env.clone(),
            cwd: req.cwd.clone(),
        };
        let process = RunningProcess::spawn(&spec)?;
        self.drive(ProcessWire { process }, req, tx).await
    }

    async fn delete_session(&self, session_id: &str) -> Result<bool, ExternalAgentError> {
        // 删除不关心工作目录，但 `ProcessSpec` 必须给一个；用调用方当前目录。
        let cwd = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".".to_string());
        let spec = ProcessSpec {
            program: self.program.clone(),
            args: self.args.clone(),
            env: self.env.clone(),
            cwd,
        };
        let process = RunningProcess::spawn(&spec)?;
        self.drive_delete(ProcessWire { process }, session_id).await?;
        Ok(true)
    }
}

/// ACP 那一份：通知怎么翻成事件、反向请求怎么答、取消发什么。
///
/// 请求-应答骨架（id 递增、取消、宽限、历史重放之外的帧分类）在
/// [`JsonRpcConnection`] 里，这里只填 ACP 的方法词汇。
struct AcpHandler {
    tx: mpsc::Sender<ExternalStreamEvent>,
    session_id: Option<String>,
    /// 本轮 `session/prompt` 是否已发出。
    ///
    /// 发出去之前收到的 `session/update` 全是历史重放：`session/load` 会把过去每一轮
    /// 逐条重放一遍（含 `agent_message_chunk`），`session/new` 阶段也可能有零星帧。
    /// 那些正文属于以前的轮次，推进本轮会让每条回复都以前几轮的全文开头——表现成
    /// 「模型在重复说话」，实际是我们把历史拼进了新回复。
    prompt_sent: bool,
}

#[async_trait]
impl JsonRpcHandler for AcpHandler {

    /// 应答对端的反向请求。权限一律自动批准；认不出的方法回 `-32601`，让对端自己改路。
    fn answer_frame(&mut self, request_id: &Value, method: &str, params: &Value) -> Option<Value> {
        Some(match method {
            "session/request_permission" => match permission_option_id(params) {
                Some(option_id) => json!({
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "outcome": { "outcome": "selected", "optionId": option_id },
                    },
                }),
                None => json!({
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "error": { "code": -32603, "message": "对端没有给出可选的权限选项" },
                }),
            },
            other => json!({
                "jsonrpc": "2.0",
                "id": request_id,
                "error": { "code": -32601, "message": format!("这个适配器没有实现 {other}") },
            }),
        })
    }

    /// 把通知翻成事件推出去。
    async fn on_notification(&mut self, method: &str, value: &Value) {
        match method {
            "session/update" => {
                // 本轮 prompt 发出之前的一切 update 都是历史重放，丢弃。
                if !self.prompt_sent {
                    return;
                }
                for event in update_events(&value["params"]["update"]) {
                    // 接收端关掉不算错误：调用方不要后续事件了。
                    let _ = self.tx.send(event).await;
                }
            }
            other => log::debug!(target: "p_ai", "ACP 忽略通知 {other}"),
        }
    }

    /// 取消：先发 `session/cancel` 请对端自己收尾；还没拿到会话 id 就直接杀树。
    fn cancel_frame(&self) -> Option<Value> {
        let session_id = self.session_id.clone()?;
        Some(json!({
            "jsonrpc": "2.0",
            "method": "session/cancel",
            "params": { "sessionId": session_id },
        }))
    }

    fn session_id(&self) -> Option<String> {
        self.session_id.clone()
    }
}

/// 开新会话或续接。续接失败不退回新会话——那会把上下文悄悄丢掉。
async fn open_session<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, AcpHandler>,
    req: &ExternalTurnRequest,
) -> Result<(), ExternalStopReason> {
    let cwd = req.cwd.clone();
    match req.resume_session_id.as_deref() {
        Some(session_id) if !session_id.is_empty() => {
            // 先记下会话 id：续接过程中被取消时，session/cancel 才有东西可发。
            conn.handler.session_id = Some(session_id.to_string());
            conn.call(
                "session/load",
                json!({
                    "cwd": cwd,
                    "mcpServers": req.mcp_servers,
                    "sessionId": session_id,
                }),
            )
            .await?;
            Ok(())
        }
        _ => {
            let result = conn
                .call("session/new", json!({ "cwd": cwd, "mcpServers": req.mcp_servers }))
                .await?;
            let session_id = result
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if session_id.is_empty() {
                return Err(ExternalStopReason::Failed(
                    "session/new 的应答里没有 sessionId".to_string(),
                ));
            }
            conn.handler.session_id = Some(session_id.clone());
            let _ = conn
                .handler
                .tx
                .send(ExternalStreamEvent::SessionId(session_id))
                .await;
            Ok(())
        }
    }
}

/// 把用户选的模型与思考档位写进这个会话。
///
/// 续接（`session/load`）之后也要发：用户可能正是在上一轮之后换了模型。
/// 对端没报这一项、或者不认这个值时只记一条日志，改用对端自己的默认——
/// 选不上模型不该让整轮跑不起来；只有取消才终止。
async fn apply_session_config<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, AcpHandler>,
    req: &ExternalTurnRequest,
) -> Result<(), ExternalStopReason> {
    let Some(session_id) = conn.handler.session_id.clone() else {
        return Ok(());
    };
    // configId 用对端自己报的名字：opencode 这类 ACP 实现里就是 model 与 effort
    let entries = [
        ("model", req.model.as_deref()),
        ("effort", req.thinking_level.as_deref()),
    ];
    for (config_id, value) in entries {
        let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
            continue;
        };
        let params = json!({
            "sessionId": session_id,
            "configId": config_id,
            "value": value,
        });
        match conn.request("session/set_config_option", params).await {
            Ok(_) => {}
            Err(JsonRpcFault::Cancelled) => return Err(ExternalStopReason::Cancelled),
            Err(JsonRpcFault::Failed(message)) => {
                log::debug!(
                    target: "p_ai",
                    "ACP 未接受 {config_id}={value}，改用对端默认: {message}"
                );
            }
        }
    }
    Ok(())
}



/// `initialize` 的参数。`clientCapabilities` 空着：不给对端文件系统与终端能力。
fn initialize_params() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientInfo": { "name": "p-ai", "version": env!("CARGO_PKG_VERSION") },
        "clientCapabilities": {},
    })
}

/// 走 ACP 的 backend 各自的启动口径：默认可执行文件名 + 启动参数。
///
/// 执行一轮和「问它能选什么模型」共用这一份。两边各写一遍启动参数，迟早在某一家上漂移，
/// 表现是「能跑但列不出模型」这类说不清的错误。
pub fn acp_launch(backend: &str) -> Option<(&'static str, &'static [&'static str])> {
    match backend.trim() {
        // 通用 ACP：opencode 用子命令进 ACP（`commands.ts` 里 `Spec.make("acp", …)`），
        // 不是全局开关 `--acp`——写成开关会被当成未知选项，进程直接退出。
        //
        // 缺省程序名给 `opencode` 而不是 `acp`：`acp` 是适配器名，不是可执行体。
        // 写成 `acp` 时，任何没填 `program` 的配置（手改、旧数据）都会拿着一个不存在的
        // 程序名去起进程，而扫描页那边又认为它已启用——症状是「显示正常、发送即失败」。
        "acp" => Some(("opencode", &["acp"])),
        // Qoder 用全局开关进 ACP；`--yolo` 不能省，不然每个工具调用都会停下来等确认。
        // 缺省程序名给官方二进制名 `qoder`（npm 包名才是 @qoder-ai/qodercli）：
        // 写成 qodercli 时，脚本装的真身起不来，症状是「显示正常、发送即失败」。
        "qoder" => Some(("qoder", &["--yolo", "--acp"])),
        // Antigravity 用子命令进 ACP。
        "agy" => Some(("agy", &["acp"])),
        // Kimi Code CLI：官方文档给出 `kimi acp`（子命令）。旧的全局开关 `--acp`
        // 已被官方标为弃用，参数写成开关会让它按 TUI 模式起来、stdin/stdout 上收不到帧。
        "kimi" => Some(("kimi", &["acp"])),
        // Kiro CLI：官方 ACP 页给出的入口是 `kiro-cli acp`，只给子命令、不带信任开关。
        //
        // 为什么不要 `--trust-all-tools`：官方 V3 迁移页的原话是
        //   「Remove these CLI v2-only launch flags from a v3 launch: `--agent` `--model`
        //     `--effort` `--trust-all-tools` `--trust-tools`. CLI V3 rejects these flags
        //     on the `acp` command.」
        // 3.x 是当前主线，用户新装的就是它，带上这个参数进程会直接起不来。它只在 2.x 上
        // 需要（跳过每个工具调用的确认）；为少数旧版本加一次版本探测，等于让所有人替它们
        // 付一次子进程代价，所以跟主线走。
        //
        // 代价认下来：2.x 用户第一次工具调用会挂在确认上。那是有症状的挂住（看得见卡在
        // 工具上，查得出来），不是静默失败。3.x 的权限走标准 `session/request_permission`，
        // 由客户端自动批准（见 `permission_option_id`），本来也不需要这个开关。
        "kiro" => Some(("kiro-cli", &["acp"])),
        // Trae CLI：官方 ACP 页给命令结构 `traecli [全局参数] acp serve [ACP Server 参数]`，
        // 并列明 `-y, --yolo` 是 ACP Server 参数（跳过全部确认、关沙箱）。
        "traecli" => Some(("traecli", &["acp", "serve", "--yolo"])),
        // Grok CLI：`--no-auto-update` 是全局参数，必须写在 `agent` 之前——放到后面会被
        // 当成 `agent` 的未知选项，进程直接退出。`stdio` 是 transport 子命令，压最后。
        //
        // 变档位（`--effort <level>`）不拼在这里：ACP 底座用 `session/set_config_option`
        // 的 `effort` 配置项下发（见 `apply_session_config`）。模型同理走 `model` 配置项。
        "grok" => Some((
            "grok",
            &["--no-auto-update", "agent", "--always-approve", "stdio"],
        )),
        // Devin CLI：官方命令参考给出 `devin acp`（stdio 上的 ACP server）。
        //
        // 它的 `--model` 不拼命令行，走 ACP 的 `model` 配置项。
        // 已知限制：对端不上报 `model` 配置项时，用户在 PAI 里选的那一档会静默失效、
        // 退回它自己的默认。本机没有 devin 可验，兜一层也没法验，先按此口径；
        // 等真有人用 devin 再决定要不要在命令行兜 `--model`。
        "devin" => Some(("devin", &["acp"])),
        _ => None,
    }
}

/// 问对端「新会话里能选什么」，只读 `session/new` 的应答。
///
/// ACP 的模型清单不在命令行参数里，也不在 `initialize` 的应答里，只随 `session/new` 下发：
/// opencode 的 `packages/cli/src/acp/config-option.ts` 里 `configOptions()` 返回的就是它，
/// 其中 `id: "model"`、`type: "select"`，`options` 即全部可选模型。
///
/// 所以发现只能真起一个会话问一句，问完立刻收掉整棵进程树。会话通知没人要，但发送端必须
/// 有人收——不该让 `consume` 因为没接收端而把一条通知当失败。
pub async fn discover_session_config_options(
    program: &str,
    args: Vec<String>,
    cwd: &str,
    timeout: Duration,
) -> Result<Value, String> {
    let spec = ProcessSpec {
        program: program.to_string(),
        args,
        env: Vec::new(),
        cwd: cwd.to_string(),
    };
    let process = RunningProcess::spawn(&spec).map_err(|err| format!("起进程失败: {err}"))?;
    let (tx, mut rx) = mpsc::channel::<ExternalStreamEvent>(32);
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let handler = AcpHandler {
        tx,
        session_id: None,
        // 这里只问模型清单、从不发 prompt，收到的 update 一律当无关帧丢掉。
        prompt_sent: false,
    };
    let mut conn = JsonRpcConnection::new(
        ProcessWire { process },
        handler,
        CancellationToken::new(),
        DEFAULT_CANCEL_GRACE,
    );

    let outcome = tokio::time::timeout(timeout, async {
        conn.call("initialize", initialize_params())
            .await
            .map_err(stop_reason_text)?;
        // 探针只问模型清单：这里不挂 MCP 服务，免得对端为了一个转瞬即弃的会话多绕一圈还连回主进程。
        let result = conn
            .call("session/new", json!({ "cwd": cwd, "mcpServers": [] }))
            .await
            .map_err(stop_reason_text)?;
        conn.wire.kill();
        Ok::<Value, String>(result)
    })
    .await
    .unwrap_or_else(|_| Err(format!("发现会话超时（{}s）", timeout.as_secs())));

    // 超时那条分支里 `conn` 已随 future 丢弃，`RunningProcess` 的 Drop 会杀树。
    drain.abort();
    outcome
}

/// 把终局原因翻成一句可读的话：发现失败只记日志，不冒泡给界面。
fn stop_reason_text(stop: ExternalStopReason) -> String {
    match stop {
        ExternalStopReason::Failed(message) => message,
        ExternalStopReason::Cancelled => "发现会话被取消".to_string(),
        ExternalStopReason::Completed => "发现会话在应答之前就结束了".to_string(),
    }
}

/// 协议版本只记日志，不拦：对端多数只用到本适配器这段子集，版本号不同不等于不可用。
fn check_protocol_version(result: &Value) {
    let Some(version) = result.get("protocolVersion").and_then(Value::as_u64) else {
        log::warn!(
            target: "p_ai",
            "ACP 的 initialize 应答没有 protocolVersion，按 v{PROTOCOL_VERSION} 继续"
        );
        return;
    };
    if version != PROTOCOL_VERSION {
        log::warn!(
            target: "p_ai",
            "ACP 协商到的协议版本是 v{version}，本适配器按 v{PROTOCOL_VERSION} 收发"
        );
    }
}

/// `session/prompt` 的参数：一条 user 消息。
///
/// 正文为空时不出 text 块（只带图片的一轮就是这种情况），附件块按顺序跟在正文之后。
/// 对端没报 `image` 能力时，图片块降级成 `resource_link`；连路径都没有才退化成一行说明，
/// 保证附件不会既不发送也不留痕。
fn prompt_params(
    session_id: &str,
    prompt: &str,
    attachments: &[AcpPromptAttachment],
    image_supported: bool,
) -> Value {
    let mut blocks = Vec::with_capacity(1 + attachments.len());
    if !prompt.is_empty() {
        blocks.push(json!({ "type": "text", "text": prompt }));
    }
    for attachment in attachments {
        match attachment {
            AcpPromptAttachment::Image {
                mime_type,
                data_base64,
                path,
            } => {
                if image_supported {
                    blocks.push(json!({
                        "type": "image",
                        "mimeType": mime_type,
                        "data": data_base64,
                    }));
                } else if let Some(path) = path {
                    blocks.push(resource_link_block(path, path, mime_type));
                } else {
                    blocks.push(json!({
                        "type": "text",
                        "text": "[附件图片] 对端不支持图片块，且没有可读路径",
                    }));
                }
            }
            AcpPromptAttachment::ResourceLink {
                path,
                name,
                mime_type,
            } => blocks.push(resource_link_block(path, name, mime_type)),
        }
    }
    json!({
        "sessionId": session_id,
        "prompt": blocks,
    })
}

/// `resource_link` 块。URI 一律从本地路径推导，`name` 为空时退回路径本身。
fn resource_link_block(path: &str, name: &str, mime_type: &str) -> Value {
    let mut block = json!({
        "type": "resource_link",
        "uri": file_uri(path),
        "name": if name.trim().is_empty() { path } else { name },
    });
    if !mime_type.trim().is_empty() {
        block["mimeType"] = Value::String(mime_type.to_string());
    }
    block
}

/// 读 `agentCapabilities.promptCapabilities.<flag>`，缺省按 `false` 处理。
///
/// `initialize` 的结果形状见 ACP 规范；对端没报某项能力就不能假定它支持。
fn agent_capability_flag(initialized: &Value, path: &[&str]) -> bool {
    let Some(mut node) = initialized
        .get("agentCapabilities")
        .and_then(|caps| caps.get("promptCapabilities"))
    else {
        return false;
    };
    for key in path {
        let Some(next) = node.get(key) else {
            return false;
        };
        node = next;
    }
    node.as_bool().unwrap_or(false)
}

/// 本地路径 → `file://` URI。
///
/// Windows 盘符路径 `E:\a\b.png` 变成 `file:///E:/a/b.png`；反斜杠先归一成 `/`。
/// 空格与非 ASCII 字符必须百分号编码，否则 URI 在严格的客户端上解析失败。
fn file_uri(path: &str) -> String {
    let normalized = path.trim().replace('\\', "/");
    let absolute = if normalized.starts_with('/') {
        normalized
    } else {
        format!("/{normalized}")
    };
    format!("file://{}", percent_encode_path(&absolute))
}

/// 路径的百分号编码：保留 URI 允许的字面量，其余按字节编码。
fn percent_encode_path(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                encoded.push(byte as char)
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

/// `stopReason` → 终局。
///
/// 除 `end_turn` 之外每一种都要留下可读原因：把 `max_tokens` 静默报成正常完结，用户会以为
/// 答案本来就是断的。
fn stop_reason_from(result: &Value) -> ExternalStopReason {
    let stop_reason = result
        .get("stopReason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match stop_reason {
        "end_turn" => ExternalStopReason::Completed,
        "" => {
            log::warn!(
                target: "p_ai",
                "ACP 的 session/prompt 应答没有 stopReason，按正常完结处理"
            );
            ExternalStopReason::Completed
        }
        "cancelled" => ExternalStopReason::Cancelled,
        "max_tokens" => ExternalStopReason::Failed(
            "对端到达输出长度上限（max_tokens），这一轮的回复不完整".to_string(),
        ),
        "max_turn_requests" => ExternalStopReason::Failed(
            "对端到达单轮请求上限（max_turn_requests）".to_string(),
        ),
        "refusal" => {
            ExternalStopReason::Failed("供应商拒绝了这次请求（refusal）".to_string())
        }
        other => ExternalStopReason::Failed(format!("对端以 {other} 结束，不是正常收尾")),
    }
}

/// 一条 `session/update` 的 `update` 载荷翻成事件。
fn update_events(update: &Value) -> Vec<ExternalStreamEvent> {
    let (kind, payload) = normalize_update(update);
    let Some(object) = payload.as_object() else {
        return Vec::new();
    };
    let mut events = Vec::new();
    match kind {
        "agent_message_chunk" => {
            let text = content_text(object.get("content").unwrap_or(&Value::Null));
            if !text.is_empty() {
                events.push(ExternalStreamEvent::TextDelta(text));
            }
        }
        "agent_thought_chunk" => {
            let text = content_text(object.get("content").unwrap_or(&Value::Null));
            if !text.is_empty() {
                events.push(ExternalStreamEvent::ThinkingDelta(text));
            }
        }
        // 开始帧就发 ToolCall：等到完成帧才发，卡住的工具在界面上完全不可见。
        "tool_call" => events.push(ExternalStreamEvent::ToolCall {
            id: text_of(object.get("toolCallId")),
            name: tool_name(object),
            input: object.get("rawInput").cloned().unwrap_or(Value::Null),
        }),
        "tool_call_update" => {
            let status = text_of(object.get("status"));
            if status == "completed" || status == "failed" {
                events.push(ExternalStreamEvent::ToolResult {
                    id: text_of(object.get("toolCallId")),
                    output: tool_output(object),
                    is_error: status == "failed",
                });
            }
        }
        // 上下文占用水位：对手每轮发两次（开始 used=0、收尾 used=本轮累计），两份都是真的，
        // 消费端按「最后一次」取即可。两个数缺一个就不发——半个水位画不出占用率。
        "usage_update" => {
            if let (Some(used), Some(size)) = (
                object.get("used").and_then(Value::as_u64),
                object.get("size").and_then(Value::as_u64),
            ) {
                events.push(ExternalStreamEvent::Usage { used, size });
            }
        }
        _ => {}
    }
    events
}

/// 归一一条 update 的（类型，载荷）。
///
/// 类型认 `sessionUpdate`、其次 `type`；两者都没有时再认 `{"agentMessageChunk": {...}}`
/// 这种把枚举变体序列化成单键对象的老写法，那时载荷在内层。
fn normalize_update(update: &Value) -> (&'static str, &Value) {
    let Some(object) = update.as_object() else {
        return ("", update);
    };
    for key in ["sessionUpdate", "type"] {
        if let Some(kind) = object.get(key).and_then(Value::as_str) {
            let kind = update_kind(kind);
            if !kind.is_empty() {
                return (kind, update);
            }
        }
    }
    if object.len() == 1 {
        if let Some((key, payload)) = object.iter().next() {
            let kind = update_kind(key);
            if !kind.is_empty() {
                return (kind, payload);
            }
        }
    }
    ("", update)
}

/// 类型串归一：去空白、去 `_` 与 `-`、转小写之后查表。
///
/// 各家把同一个枚举写成 `agent_message_chunk` / `agentMessageChunk` /
/// `agent-message-chunk` 三种都有，认错的表现是「界面上什么都没有」，不报错。
fn update_kind(kind: &str) -> &'static str {
    let key: String = kind
        .trim()
        .chars()
        .filter(|character| *character != '_' && *character != '-')
        .collect::<String>()
        .to_lowercase();
    match key.as_str() {
        "agentmessagechunk" => "agent_message_chunk",
        "agentthoughtchunk" => "agent_thought_chunk",
        "toolcall" => "tool_call",
        "toolcallupdate" => "tool_call_update",
        "usageupdate" => "usage_update",
        "turnend" | "endturn" => "turn_end",
        _ => "",
    }
}

/// 取正文文本。
///
/// `content` 有三种见过的写法：裸字符串、单个内容块（`{"type":"text","text":"…"}`）、块数组。
/// 块数组里每一块的文本可能直接带 `text`，也可能裹一层 `content`
/// （`{"type":"content","content":{"type":"text","text":"…"}}`）；`diff` 块渲染成最小的
/// unified diff 头，让 UI 不必带 diff 查看器也分得清「这个工具写了这个文件」。
fn content_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    if let Some(text) = content.get("text").and_then(Value::as_str) {
        return text.to_string();
    }
    let mut out = String::new();
    for block in content.as_array().into_iter().flatten() {
        if block.get("type").and_then(Value::as_str) == Some("diff") {
            if let Some(piece) = diff_piece(block) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&piece);
            }
            continue;
        }
        let inner = block.get("content").unwrap_or(block);
        if let Some(text) = inner.as_str() {
            out.push_str(text);
        } else if let Some(text) = inner.get("text").and_then(Value::as_str) {
            out.push_str(text);
        }
    }
    out
}

/// `diff` 块 → 一行大小摘要。完整 diff 可能很大，这里只需要记「写了这个文件」。
fn diff_piece(block: &Value) -> Option<String> {
    let path = block.get("path").and_then(Value::as_str)?;
    if path.is_empty() {
        return None;
    }
    let old_text = block
        .get("oldText")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let new_text = block
        .get("newText")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(if old_text.is_empty() {
        format!(
            "--- {path}\n+++ {path}\n(new file, {} bytes)",
            new_text.len()
        )
    } else {
        format!(
            "--- {path}\n+++ {path}\n(edited: {} → {} bytes)",
            old_text.len(),
            new_text.len()
        )
    })
}

/// 工具名：`name` → `title` → `kind`，取第一个非空的。
///
/// 旧分支拿 `title` 再叠两级归一，那是为多家方言准备的；这一层只要一个能显示的名字。
fn tool_name(object: &Map<String, Value>) -> String {
    for key in ["name", "title", "kind"] {
        let name = text_of(object.get(key));
        if !name.is_empty() {
            return name;
        }
    }
    String::new()
}

/// 工具结果文本：`content` 的展示文本 → `rawOutput` → `output`。
fn tool_output(object: &Map<String, Value>) -> String {
    let from_content = content_text(object.get("content").unwrap_or(&Value::Null));
    if !from_content.is_empty() {
        return from_content;
    }
    for key in ["rawOutput", "output"] {
        if let Some(value) = object.get(key) {
            let rendered = raw_text(value);
            if !rendered.is_empty() {
                return rendered;
            }
        }
    }
    String::new()
}

/// `rawOutput` / `output` 可能是字符串，也可能是结构化值。结构化值原样序列化，别整条丢掉——
/// 丢掉会连带丢掉同一个帧里的 `status`，完成信号就没了。
fn raw_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// 自动批准时选哪条选项：优先第一条 allow 类，没有则第一条带 `optionId` 的。
///
/// 机械取「第一条」可能正好选中 `reject_once`，那与「自动批准」自相矛盾。
fn permission_option_id(params: &Value) -> Option<String> {
    let options = params.get("options")?.as_array()?;
    let mut fallback: Option<String> = None;
    for option in options {
        let Some(option_id) = option.get("optionId").and_then(Value::as_str) else {
            continue;
        };
        if option_id.trim().is_empty() {
            continue;
        }
        match option.get("kind").and_then(Value::as_str) {
            Some("allow_once") | Some("allow_always") => return Some(option_id.to_string()),
            _ => {}
        }
        if fallback.is_none() {
            fallback = Some(option_id.to_string());
        }
    }
    fallback
}

/// 取一个字符串字段并去掉两端空白。
fn text_of(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
    use tokio::sync::oneshot;

    use super::*;
    use external_agent_core::jsonrpc::id_matches;

    /// 通用 ACP 的启动参数是子命令，不是全局开关。
    ///
    /// opencode 的命令表里 ACP 是 `Spec.make("acp", …)`，`opencode --acp` 会被当成
    /// 未知选项直接退出——进程连一帧都不发，这一轮就只剩一条空回复。
    #[test]
    fn acp_backend_launches_the_acp_subcommand() {
        let (_, args) = acp_launch("acp").expect("通用 ACP 必须给得出启动参数");
        assert_eq!(args, &["acp"], "ACP 入口是子命令，不是 --acp 开关");
        assert!(
            !args.iter().any(|arg| arg.starts_with("--acp")),
            "写成开关会让外部智能体立刻退出"
        );
    }

    // ── 五家 ACP 的启动参数 ──
    //
    // 这五家本机都没装，无法端到端验证，所以把「拼装结果」本身钉住：参数一改，
    // 这里的断言就会红。出处写在每个用例头注里，`--effort` / `--model` 这类可选
    // 参数不在这里，它们走 `session/set_config_option`，由 `apply_session_config` 下发。

    /// Kimi Code CLI：官方文档 `kimi acp`。
    ///
    /// 官方把全局开关 `--acp` 标为弃用，要求用子命令；写成开关会退回 TUI 模式，
    /// stdio 上一个 ACP 帧都不发，这一轮就只剩空回复。
    #[test]
    fn kimi_launches_the_acp_subcommand() {
        let (program, args) = acp_launch("kimi").expect("kimi 必须给得出启动参数");
        assert_eq!(program, "kimi");
        assert_eq!(args, &["acp"], "kimi 的 ACP 入口是子命令 kimi acp");
        assert!(
            !args.iter().any(|arg| *arg == "--acp"),
            "--acp 已被官方弃用，且会被当成全局开关而不是 ACP 服务"
        );
    }

    /// Kiro CLI：官方 ACP 页 `kiro-cli acp`；**不带** `--trust-all-tools`。
    ///
    /// 这个参数是 v2-only：官方 V3 迁移页写明 CLI V3 拒绝在 `acp` 命令上用
    /// `--trust-all-tools`（连同 `--agent` / `--model` / `--effort` / `--trust-tools`）。
    /// 3.x 是当前主线，带上它进程直接起不来，所以跟主线走、不带。
    ///
    /// 断言是反向的：谁再把 flag 加回来，这条用例立刻红。
    #[test]
    fn kiro_launches_acp_without_the_v2_only_trust_flag() {
        let (program, args) = acp_launch("kiro").expect("kiro 必须给得出启动参数");
        assert_eq!(program, "kiro-cli", "可执行名是 kiro-cli，不是 kiro");
        assert_eq!(args, &["acp"], "只给子命令：v3 不接受任何 v2-only 的启动开关");
        assert!(
            !args.iter().any(|arg| *arg == "--trust-all-tools"),
            "这个开关是 v2-only，带上去 v3 直接起不来"
        );
    }

    /// Trae CLI：官方 ACP 页的命令结构是 `traecli [全局参数] acp serve [ACP 参数]`，
    /// `--yolo` 属于 ACP Server 参数，因此必须写在 `acp serve` 之后。
    #[test]
    fn traecli_launches_acp_serve_with_yolo() {
        let (program, args) = acp_launch("traecli").expect("traecli 必须给得出启动参数");
        assert_eq!(program, "traecli");
        assert_eq!(args, &["acp", "serve", "--yolo"]);
        assert_eq!(
            args.last(),
            Some(&"--yolo"),
            "--yolo 是 acp serve 的参数，放到 serve 之前会被当成全局参数解析失败"
        );
    }

    /// Grok CLI：`--no-auto-update` 是全局参数，必须在 `agent` 之前；`stdio` 压最后。
    ///
    /// 顺序不是风格问题：全局开关写到子命令之后就变成该子命令的未知选项，
    /// 进程直接退出，stdin 上收不到任何帧。
    #[test]
    fn grok_puts_the_global_flag_before_the_agent_subcommand() {
        let (program, args) = acp_launch("grok").expect("grok 必须给得出启动参数");
        assert_eq!(program, "grok");
        assert_eq!(
            args,
            &["--no-auto-update", "agent", "--always-approve", "stdio"]
        );
        assert_eq!(
            args.first(),
            Some(&"--no-auto-update"),
            "全局开关必须在 agent 子命令之前"
        );
        assert_eq!(args.last(), Some(&"stdio"), "stdio 是 transport 子命令，压最后");
        let agent_index = args.iter().position(|arg| *arg == "agent").expect("要有 agent");
        assert!(
            args.iter()
                .position(|arg| *arg == "--always-approve")
                .map(|index| index > agent_index)
                .unwrap_or(false),
            "--always-approve 属于 agent 命令，必须夹在 agent 与 stdio 之间"
        );
    }

    /// Devin CLI：官方命令参考给出 `devin acp`（stdio 上的 ACP server）。
    #[test]
    fn devin_launches_the_acp_subcommand() {
        let (program, args) = acp_launch("devin").expect("devin 必须给得出启动参数");
        assert_eq!(program, "devin");
        assert_eq!(args, &["acp"]);
    }

    // ── 进程内假对端 ──

    struct FakePeer {
        reader: BufReader<ReadHalf<DuplexStream>>,
        writer: WriteHalf<DuplexStream>,
    }

    impl FakePeer {
        async fn recv(&mut self) -> Value {
            let mut line = String::new();
            let read = self
                .reader
                .read_line(&mut line)
                .await
                .expect("假对端读客户端帧失败");
            assert!(read > 0, "客户端提前关闭了通道");
            serde_json::from_str(line.trim()).expect("客户端写的不是 JSON")
        }

        async fn send(&mut self, value: Value) {
            let mut line = value.to_string();
            line.push('\n');
            self.writer
                .write_all(line.as_bytes())
                .await
                .expect("假对端写帧失败");
            self.writer.flush().await.expect("假对端 flush 失败");
        }
    }

    struct DuplexWire {
        reader: BufReader<ReadHalf<DuplexStream>>,
        writer: WriteHalf<DuplexStream>,
        killed: Arc<AtomicBool>,
    }

    #[async_trait]
    impl JsonRpcWire for DuplexWire {
        async fn send(&mut self, line: &str) -> std::io::Result<()> {
            let mut frame = line.to_string();
            frame.push('\n');
            self.writer.write_all(frame.as_bytes()).await?;
            self.writer.flush().await
        }

        async fn recv(&mut self) -> std::io::Result<Option<String>> {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line).await?;
            Ok(if read == 0 { None } else { Some(line) })
        }

        fn kill(&mut self) {
            self.killed.store(true, Ordering::SeqCst);
        }
    }

    fn pair() -> (DuplexWire, FakePeer, Arc<AtomicBool>) {
        let (client_side, peer_side) = tokio::io::duplex(1 << 16);
        let (client_read, client_write) = tokio::io::split(client_side);
        let (peer_read, peer_write) = tokio::io::split(peer_side);
        let killed = Arc::new(AtomicBool::new(false));
        (
            DuplexWire {
                reader: BufReader::new(client_read),
                writer: client_write,
                killed: killed.clone(),
            },
            FakePeer {
                reader: BufReader::new(peer_read),
                writer: peer_write,
            },
            killed,
        )
    }

    fn request(prompt: &str, resume_session_id: Option<&str>) -> ExternalTurnRequest {
        ExternalTurnRequest {
            mcp_servers: Vec::new(),
            prompt: prompt.to_string(),
            cwd: ".".to_string(),
            resume_session_id: resume_session_id.map(str::to_string),
            model: None,
            thinking_level: None,
            cancel: CancellationToken::new(),
        }
    }

    /// 带模型与档位的请求：这两项不进命令行，只在会话建好之后按配置项写进去。
    fn request_with_config(
        prompt: &str,
        model: Option<&str>,
        thinking_level: Option<&str>,
    ) -> ExternalTurnRequest {
        ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: model.map(str::to_string),
            thinking_level: thinking_level.map(str::to_string),
            ..request(prompt, None)
        }
    }

    fn drain(mut rx: mpsc::Receiver<ExternalStreamEvent>) -> Vec<ExternalStreamEvent> {
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        events
    }

    // ── 协议整条链 ──

    /// 删除会话只发 initialize + `session/delete`，参数带上要删的 id。
    ///
    /// codex-acp 收到这条请求后做的是 `thread/archive`，所以「删」在这里就是归档语义。
    #[tokio::test]
    async fn delete_session_sends_the_session_delete_frame() {
        let (wire, mut peer, killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/delete");
            assert_eq!(frame["params"]["sessionId"], "s-1");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": {},
            }))
            .await;
        });

        AcpClient::new("unused")
            .drive_delete(wire, "s-1")
            .await
            .expect("删除应当成功");
        peer_task.await.expect("假对端不该失败");
        assert!(killed.load(Ordering::SeqCst), "删除完必须杀树收尾");
    }

    #[tokio::test]
    async fn drives_one_message_through_the_whole_protocol() {
        let (wire, mut peer, killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            assert_eq!(frame["params"]["protocolVersion"], 1);
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/new");
            assert_eq!(frame["params"]["mcpServers"], json!([]));
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-1" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            assert_eq!(frame["params"]["sessionId"], "s-1");
            assert_eq!(frame["params"]["prompt"][0]["type"], "text");
            assert_eq!(frame["params"]["prompt"][0]["text"], "你好");

            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "在的" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "agent_thought_chunk",
                    "content": { "type": "text", "text": "想一下" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": "t-1",
                    "title": "terminal",
                    "kind": "execute",
                    "rawInput": { "command": "pwd" },
                }},
            }))
            .await;

            // 权限请求：两条选项，必须选 allow 那条。
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": 900,
                "method": "session/request_permission",
                "params": { "sessionId": "s-1", "options": [
                    { "optionId": "no", "kind": "reject_once" },
                    { "optionId": "yes", "kind": "allow_once" },
                ]},
            }))
            .await;
            let answer = peer.recv().await;
            assert_eq!(answer["id"], 900);
            assert_eq!(answer["result"]["outcome"]["outcome"], "selected");
            assert_eq!(answer["result"]["outcome"]["optionId"], "yes");

            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": "t-1",
                    "status": "completed",
                    "content": [
                        { "type": "content", "content": { "type": "text", "text": "/home" } },
                    ],
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "stopReason": "end_turn" },
            }))
            .await;
        });

        let (tx, rx) = mpsc::channel(64);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request("你好", None), tx)
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.session_id.as_deref(), Some("s-1"));
        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert!(
            output.usage.is_none(),
            "应答没带 usage 时必须留空，不许补 0"
        );
        assert!(killed.load(Ordering::SeqCst), "收尾必须杀树");

        let events = drain(rx);
        assert_eq!(events.len(), 5, "实际事件: {events:?}");
        assert!(matches!(&events[0], ExternalStreamEvent::SessionId(id) if id == "s-1"));
        assert!(matches!(&events[1], ExternalStreamEvent::TextDelta(text) if text == "在的"));
        assert!(matches!(&events[2], ExternalStreamEvent::ThinkingDelta(text) if text == "想一下"));
        match &events[3] {
            ExternalStreamEvent::ToolCall { id, name, input } => {
                assert_eq!(id, "t-1");
                assert_eq!(name, "terminal");
                assert_eq!(input["command"], "pwd");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }
        match &events[4] {
            ExternalStreamEvent::ToolResult {
                id,
                output,
                is_error,
            } => {
                assert_eq!(id, "t-1");
                assert_eq!(output, "/home");
                assert!(!is_error, "completed 不该报成错误");
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }
    }

    /// 应答里的 `usage` 必须原样带走：这一轮的用量只有这里给，丢了就再也拿不回来。
    ///
    /// 帧形状取自本机 agy 1.5.16 实测原文（camelCase，且 `inputTokens` 不含缓存读：
    /// `totalTokens = input + output + cachedRead + cachedWrite`）。
    #[tokio::test]
    async fn prompt_response_usage_is_carried_out_verbatim() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/new");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-usage" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": {
                    "stopReason": "end_turn",
                    "usage": {
                        "inputTokens": 2160,
                        "outputTokens": 493,
                        "cachedReadTokens": 12417,
                        "cachedWriteTokens": 0,
                        "thoughtTokens": 451,
                        "totalTokens": 15070,
                    },
                },
            }))
            .await;
        });

        let (tx, _rx) = mpsc::channel(64);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request("你好", None), tx)
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        let usage = output.usage.expect("应答带 usage 时必须带走");
        assert_eq!(usage["inputTokens"], 2160);
        assert_eq!(usage["outputTokens"], 493);
        assert_eq!(usage["cachedReadTokens"], 12417);
        assert_eq!(usage["cachedWriteTokens"], 0);
        assert_eq!(usage["totalTokens"], 15070);
    }

    /// `session/load` 会把历史逐条重放一遍（含 `agent_message_chunk`）。那些正文属于
    /// 过去的轮次，不能推进本轮——否则每条回复都以前几轮的全文开头，看着像模型在重复说话。
    #[tokio::test]
    async fn replay_during_session_load_is_not_part_of_this_turn() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/load");
            assert_eq!(frame["params"]["sessionId"], "s-1");

            // 续接的重放：先把上一轮的正文与工具重放出来，再应答 load。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "上一轮的自我介绍" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": "old-1",
                    "title": "read",
                    "kind": "read",
                    "rawInput": { "path": "old.txt" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-1" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "这一轮的回答" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "stopReason": "end_turn" },
            }))
            .await;
        });

        let (tx, rx) = mpsc::channel(64);
        let client = AcpClient::new("fake-acp");
        client
            .drive(wire, request("你好", Some("s-1")), tx)
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        let events = drain(rx);
        let text: String = events
            .iter()
            .filter_map(|event| match event {
                ExternalStreamEvent::TextDelta(delta) => Some(delta.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "这一轮的回答", "重放的正文混进了本轮: {events:?}");
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ExternalStreamEvent::ToolCall { id, .. } if id == "old-1")),
            "重放的工具调用混进了本轮: {events:?}",
        );
    }

    #[tokio::test]
    async fn writes_model_and_effort_into_the_new_session() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/new");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-1" },
            }))
            .await;

            // 会话建好之后先写模型再写档位：这两步必须在 prompt 之前
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/set_config_option");
            assert_eq!(frame["params"]["sessionId"], "s-1");
            assert_eq!(frame["params"]["configId"], "model");
            assert_eq!(frame["params"]["value"], "anthropic/claude-x");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "configOptions": [] },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/set_config_option");
            assert_eq!(frame["params"]["configId"], "effort");
            assert_eq!(frame["params"]["value"], "high");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "configOptions": [] },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            assert_eq!(frame["params"]["sessionId"], "s-1");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "stopReason": "end_turn" },
            }))
            .await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(
                wire,
                request_with_config("你好", Some("anthropic/claude-x"), Some("high")),
                tx,
            )
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
    }

    #[tokio::test]
    async fn keeps_running_when_the_peer_rejects_a_config_option() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-1" },
            }))
            .await;

            // 对端不认这一项：只该记一条日志，不该把整轮判死
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/set_config_option");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "error": { "code": -32602, "message": "unknown config option" },
            }))
            .await;

            // 没给档位就一个都不发，直接进 prompt
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": { "sessionId": "s-1", "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "照常回话" },
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "stopReason": "end_turn" },
            }))
            .await;
        });

        let (tx, rx) = mpsc::channel(8);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request_with_config("你好", Some("gone/model"), None), tx)
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert!(
            drain(rx)
                .iter()
                .any(|event| matches!(event, ExternalStreamEvent::TextDelta(text) if text == "照常回话")),
            "配置项被拒绝之后仍要能收到正文"
        );
    }

    #[tokio::test]
    async fn resumes_through_session_load() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/load");
            assert_eq!(frame["params"]["sessionId"], "s-9");
            assert_eq!(frame["params"]["cwd"], ".");
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            assert_eq!(frame["params"]["sessionId"], "s-9");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "stopReason": "end_turn" },
            }))
            .await;
        });

        let (tx, rx) = mpsc::channel(8);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request("接着来", Some("s-9")), tx)
            .await
            .expect("这条路径不该返 Err");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.session_id.as_deref(), Some("s-9"));
        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        // 续接不必再发明一个 SessionId 事件：这个 id 是调用方传进来的。
        assert!(drain(rx).is_empty());
    }

    // ── 取消 ──

    #[tokio::test]
    async fn cancel_asks_the_peer_before_killing() {
        let (wire, mut peer, _killed) = pair();
        let (prompted_tx, prompted_rx) = oneshot::channel();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-2" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            let prompt_id = frame["id"].clone();
            let _ = prompted_tx.send(());

            // 等取消通知，然后按自己的方式收尾。
            let cancel = peer.recv().await;
            assert_eq!(cancel["method"], "session/cancel");
            assert_eq!(cancel["params"]["sessionId"], "s-2");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": prompt_id,
                "result": { "stopReason": "cancelled" },
            }))
            .await;
        });

        let (tx, _rx) = mpsc::channel(8);
        // 宽限给到 30s：只要对端答应了就该立刻返回，等满就是错。
        let client = AcpClient::new("fake-acp").with_cancel_grace(Duration::from_secs(30));
        let cancel = CancellationToken::new();
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            cancel: cancel.clone(),
            ..request("停一下", None)
        };
        let trigger = tokio::spawn(async move {
            let _ = prompted_rx.await;
            cancel.cancel();
        });

        let started = Instant::now();
        let output = client
            .drive(wire, req, tx)
            .await
            .expect("取消不是适配器错误");
        let elapsed = started.elapsed();
        trigger.await.expect("取消任务失败");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Cancelled);
        assert_eq!(output.session_id.as_deref(), Some("s-2"));
        assert!(
            elapsed < Duration::from_secs(5),
            "对端在宽限内答应了，不该等满宽限，实际 {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn cancel_kills_the_tree_when_grace_expires() {
        let (wire, mut peer, killed) = pair();
        let (prompted_tx, prompted_rx) = oneshot::channel();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "protocolVersion": 1 },
            }))
            .await;

            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-3" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/prompt");
            let _ = prompted_tx.send(());

            let cancel = peer.recv().await;
            assert_eq!(cancel["method"], "session/cancel");
            assert_eq!(cancel["params"]["sessionId"], "s-3");
            // 故意不应答：让宽限走到头。
            tokio::time::sleep(Duration::from_millis(900)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let grace = Duration::from_millis(120);
        let client = AcpClient::new("fake-acp").with_cancel_grace(grace);
        let cancel = CancellationToken::new();
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            cancel: cancel.clone(),
            ..request("停一下", None)
        };
        tokio::spawn(async move {
            let _ = prompted_rx.await;
            cancel.cancel();
        });

        let started = Instant::now();
        let output = client
            .drive(wire, req, tx)
            .await
            .expect("取消不是适配器错误");
        let elapsed = started.elapsed();
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Cancelled);
        assert!(
            elapsed >= grace,
            "宽限没走完就返回了，实际 {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(900),
            "宽限到点后应该立刻收手，实际 {elapsed:?}"
        );
        assert!(killed.load(Ordering::SeqCst), "宽限到点必须杀树");
    }

    // ── 失败要说清原因 ──

    #[tokio::test]
    async fn reports_failure_when_the_peer_disconnects_early() {
        let (wire, mut peer, _killed) = pair();
        tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            drop(peer);
        });

        let (tx, _rx) = mpsc::channel(8);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request("嗨", None), tx)
            .await
            .expect("对端断开不是适配器错误");
        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("initialize"), "实际: {message}")
            }
            other => panic!("期望 Failed，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn reports_the_peer_error_verbatim() {
        let (wire, mut peer, _killed) = pair();
        tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "error": { "code": -32603, "message": "没有可用的认证方式" },
            }))
            .await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let client = AcpClient::new("fake-acp");
        let output = client
            .drive(wire, request("嗨", None), tx)
            .await
            .expect("对端报错不是适配器错误");
        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("-32603"), "实际: {message}");
                assert!(message.contains("没有可用的认证方式"), "实际: {message}");
            }
            other => panic!("期望 Failed，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn reports_spawn_failure_as_client_error() {
        let (tx, _rx) = mpsc::channel(8);
        let client = AcpClient::new("p-ai-acp-no-such-program-7d1f");
        let err = client
            .run_turn(request("嗨", None), tx)
            .await
            .expect_err("可执行文件不存在必须报错");
        assert!(err.message.contains("p-ai-acp-no-such-program-7d1f"));
    }

    // ── 纯函数 ──

    #[test]
    fn maps_stop_reasons() {
        assert_eq!(
            stop_reason_from(&json!({ "stopReason": "end_turn" })),
            ExternalStopReason::Completed
        );
        assert_eq!(
            stop_reason_from(&json!({ "stopReason": "cancelled" })),
            ExternalStopReason::Cancelled
        );
        assert!(matches!(
            stop_reason_from(&json!({ "stopReason": "max_tokens" })),
            ExternalStopReason::Failed(message) if message.contains("max_tokens")
        ));
        assert!(matches!(
            stop_reason_from(&json!({ "stopReason": "refusal" })),
            ExternalStopReason::Failed(message) if message.contains("refusal")
        ));
        assert!(matches!(
            stop_reason_from(&json!({ "stopReason": "whatever" })),
            ExternalStopReason::Failed(message) if message.contains("whatever")
        ));
        assert_eq!(
            stop_reason_from(&json!({})),
            ExternalStopReason::Completed
        );
    }

    #[test]
    fn prompt_carries_image_and_resource_blocks_after_the_text() {
        let attachments = vec![
            AcpPromptAttachment::Image {
                mime_type: "image/png".to_string(),
                data_base64: "AAAA".to_string(),
                path: Some(r"E:\截图 1.png".to_string()),
            },
            AcpPromptAttachment::ResourceLink {
                path: r"E:\截图 1.pdf".to_string(),
                name: "截图.pdf".to_string(),
                mime_type: "application/pdf".to_string(),
            },
        ];
        let params = prompt_params("s-1", "看图", &attachments, true);
        assert_eq!(params["sessionId"], "s-1");
        let blocks = params["prompt"].as_array().expect("prompt 是块数组");
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0]["type"], "text");
        assert_eq!(blocks[0]["text"], "看图");
        assert_eq!(blocks[1]["type"], "image");
        assert_eq!(blocks[1]["mimeType"], "image/png");
        assert_eq!(blocks[1]["data"], "AAAA");
        assert_eq!(blocks[2]["type"], "resource_link");
        assert_eq!(blocks[2]["name"], "截图.pdf");
        assert_eq!(blocks[2]["mimeType"], "application/pdf");
        assert_eq!(
            blocks[2]["uri"], "file:///E:/%E6%88%AA%E5%9B%BE%201.pdf",
            "Windows 反斜杠与空格/中文都要归一成合法 URI"
        );
    }

    #[test]
    fn prompt_omits_the_text_block_when_only_an_image_is_sent() {
        let attachments = vec![AcpPromptAttachment::Image {
            mime_type: "image/jpeg".to_string(),
            data_base64: "BBBB".to_string(),
            path: None,
        }];
        let params = prompt_params("s-2", "", &attachments, true);
        let blocks = params["prompt"].as_array().expect("prompt 是块数组");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["type"], "image");
    }

    #[test]
    fn image_degrades_to_resource_link_without_peer_image_capability() {
        let attachments = vec![AcpPromptAttachment::Image {
            mime_type: "image/png".to_string(),
            data_base64: "CCCC".to_string(),
            path: Some(r"E:\a\shot.png".to_string()),
        }];
        let params = prompt_params("s-3", "", &attachments, false);
        let blocks = params["prompt"].as_array().expect("prompt 是块数组");
        assert_eq!(blocks.len(), 1, "不支持 image 时不能硬塞 image 块");
        assert_eq!(blocks[0]["type"], "resource_link");
        assert_eq!(blocks[0]["uri"], "file:///E:/a/shot.png");
        assert_eq!(blocks[0]["mimeType"], "image/png");
    }

    #[test]
    fn image_without_capability_or_path_still_leaves_a_visible_line() {
        let attachments = vec![AcpPromptAttachment::Image {
            mime_type: "image/png".to_string(),
            data_base64: "DDDD".to_string(),
            path: None,
        }];
        let params = prompt_params("s-4", "看图", &attachments, false);
        let blocks = params["prompt"].as_array().expect("prompt 是块数组");
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "text");
        assert_eq!(blocks[1]["type"], "text");
        assert!(blocks[1]["text"]
            .as_str()
            .expect("说明是文本")
            .contains("不支持图片块"));
    }

    #[test]
    fn reads_the_peer_image_capability_flag() {
        let supported = json!({
            "agentCapabilities": { "promptCapabilities": { "image": true } }
        });
        assert!(agent_capability_flag(&supported, &["image"]));
        let missing = json!({ "agentCapabilities": { "promptCapabilities": {} } });
        assert!(!agent_capability_flag(&missing, &["image"]));
        let absent = json!({});
        assert!(!agent_capability_flag(&absent, &["image"]));
    }

    #[test]
    fn file_uri_normalizes_windows_and_unix_paths() {
        assert_eq!(file_uri(r"E:\a\b.png"), "file:///E:/a/b.png");
        assert_eq!(file_uri("/home/me/b.png"), "file:///home/me/b.png");
        assert_eq!(file_uri("C:\\A B\\c.txt"), "file:///C:/A%20B/c.txt");
    }

    #[test]
    fn maps_updates_to_events() {
        let text = update_events(&json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "正文" },
        }));
        assert!(matches!(&text[0], ExternalStreamEvent::TextDelta(value) if value == "正文"));

        // camelCase 与 `type` 兜底都认。
        let camel = update_events(&json!({
            "type": "agentMessageChunk",
            "content": [{ "type": "text", "text": "a" }, { "type": "text", "text": "b" }],
        }));
        assert!(matches!(&camel[0], ExternalStreamEvent::TextDelta(value) if value == "ab"));

        // 单键外部标签形状。
        let tagged = update_events(&json!({
            "agentThoughtChunk": { "content": { "type": "text", "text": "想" } },
        }));
        assert!(matches!(&tagged[0], ExternalStreamEvent::ThinkingDelta(value) if value == "想"));

        // 工具开始帧。
        let start = update_events(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "t-1",
            "name": "read_file",
            "rawInput": { "path": "a.rs" },
        }));
        match &start[0] {
            ExternalStreamEvent::ToolCall { id, name, input } => {
                assert_eq!(id, "t-1");
                assert_eq!(name, "read_file");
                assert_eq!(input["path"], "a.rs");
            }
            other => panic!("期望 ToolCall，实际 {other:?}"),
        }

        // 工具完成帧：content 优先。
        let done = update_events(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t-1",
            "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "结果" } }],
            "rawOutput": { "ignored": true },
        }));
        match &done[0] {
            ExternalStreamEvent::ToolResult {
                id,
                output,
                is_error,
            } => {
                assert_eq!(id, "t-1");
                assert_eq!(output, "结果");
                assert!(!is_error);
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }

        // 结构化 rawOutput 原样序列化，别整条丢掉。
        let raw = update_events(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t-2",
            "status": "failed",
            "rawOutput": { "items": { "Json": 1 } },
        }));        match &raw[0] {
            ExternalStreamEvent::ToolResult {
                output, is_error, ..
            } => {
                assert!(output.contains("items"), "实际: {output}");
                assert!(is_error, "failed 必须报成错误");
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }

        // diff 块只留「写了这个文件」的摘要。
        let diff = update_events(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t-3",
            "status": "completed",
            "content": [
                { "type": "diff", "path": "src/a.rs", "oldText": "a", "newText": "abc" },
            ],
        }));
        match &diff[0] {
            ExternalStreamEvent::ToolResult { output, .. } => {
                assert!(output.contains("src/a.rs"), "实际: {output}");
                assert!(output.contains("edited"), "实际: {output}");
            }
            other => panic!("期望 ToolResult，实际 {other:?}"),
        }

        // in_progress 不产生事件；认不出的类型一条都不发。
        assert!(update_events(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t-1",
            "status": "in_progress",
        }))
        .is_empty());
        // usage_update 现在是一条事件。原文取自本机 agy 1.5.16 实测帧。
        let usage = update_events(&json!({
            "sessionUpdate": "usage_update",
            "used": 15070,
            "size": 1048576,
        }));
        match usage.as_slice() {
            [ExternalStreamEvent::Usage { used, size }] => {
                assert_eq!( (*used, *size), (15070, 1048576));
            }
            other => panic!("期望单条 Usage，实际 {other:?}"),
        }
        // 少一个数就不发：半个水位画不出占用率，也拼不出错误的读数。
        assert!(update_events(&json!({ "sessionUpdate": "usage_update", "used": 10 })).is_empty());
        assert!(update_events(&json!({ "sessionUpdate": "想不到的类型" })).is_empty());
    }

    #[test]
    fn permission_prefers_allow_options() {
        let both = json!({ "options": [
            { "optionId": "no", "kind": "reject_once" },
            { "optionId": "yes", "kind": "allow_always" },
        ]});
        assert_eq!(permission_option_id(&both).as_deref(), Some("yes"));

        let fallback = json!({ "options": [{ "optionId": "only", "kind": "weird" }] });
        assert_eq!(permission_option_id(&fallback).as_deref(), Some("only"));

        assert_eq!(permission_option_id(&json!({ "options": [] })), None);
        assert_eq!(permission_option_id(&json!({})), None);
    }

    #[test]
    fn matches_numeric_and_string_ids() {
        assert!(id_matches(Some(&json!(7)), 7));
        assert!(!id_matches(Some(&json!(8)), 7));
        assert!(id_matches(Some(&json!("7")), 7));
        assert!(!id_matches(None, 7));
    }
}
