//! Meta Muse Code 适配器：MSP（Muse Session Protocol）over stdio。
//!
//! # 一次 `run_turn` = 一条消息 = 一次执行
//!
//! ```text
//! 起 muse serve → initialize → initialized（通知）
//!              → session/start（有 resume_session_id 则 session/resume）
//!              → turn/start（立即返回）
//!              → 读通知直到 turn/completed → 杀进程树
//! ```
//!
//! MSP 与 ACP 同为 JSON-RPC 2.0 over stdio，但方法词汇不同：会话用 `session/start`
//! （或 `session/resume`）打开，单位工作是 `turn/start`——它**立即返回**，靠
//! `turn/completed` 收口；正文、思考与工具调用都走 transcript item
//! （`item/started` / `item/delta` / `item/completed`），适配器的活是把这些 item 折成
//! [`ExternalStreamEvent`]，再从终局帧读出这一轮怎么结束的。
//!
//! # 协议事实（出处：multica `server/pkg/agent/muse.go`）
//!
//! 每一条都是读参考实现读出来的，不是猜的；本机没装 `muse`，因此没有一条来自实机。
//!
//! ## 方法序列
//!
//! | 时机 | 帧 | 要点 |
//! |---|---|---|
//! | 握手 | `initialize`（请求） | `clientInfo {name, version}` 仅供诊断与遥测，无权限含义；`capabilities` 空着 |
//! | 握手 | `initialized`（通知） | 必须是**通知**，写成请求会永远等不到应答 |
//! | 新会话 | `session/start` | `commandId` + `workspaceRoot` + `approvalMode` + 可选 `modelId` |
//! | 续接 | `session/resume` | `commandId` + `sessionId` + `history: "inline"` |
//! | 续接后 | `session/setApprovalMode` | 见下「审批模式」 |
//! | 续接后 | `session/setModel` | 只有用户选了模型才发：`{sessionId, model: {modelId}}` |
//! | 提交 | `turn/start` | `commandId` + `sessionId` + `input[{type:"text",text}]` + `displayText`，可选 `reasoningEffort`；立即返回 |
//! | 收口 | `turn/completed`（通知） | `terminal` ∈ `completed` / `cancelled` / `failed`，失败带 `error {kind, message, retryable}` 或 `reason` |
//! | 收口 | `turn/unqueued`（通知） | 排队中的轮次被撤回时**只有这一条**，不会有 `turn/completed` |
//! | 取消 | `turn/cancel`（命令） | `{sessionId, commandId}`，与 `turn/interrupt` 同形、不带 `retract` |
//!
//! `commandId` **必须是 UUIDv7**：MSP 用它派生新的 `turnId`，别的时间序 id 会被
//! `invalidParams` 拒掉。本文件带一份不依赖第三方 crate 的生成器（见 `uuid_v7`）。
//!
//! ## 审批模式：会话属性，不是启动 flag
//!
//! `muse serve` 没有 `--yolo`（那是 TUI 专属），审批在 wire 上选：新会话在
//! `session/start` 带 `approvalMode: "allowAll"`；续接恢复的是这个会话**当初**的模式，
//! 不一定是我们的，所以必须用 `session/setApprovalMode` 重新声明。无头执行没有第二个人
//! 能回答审批，隔离边界由容器 / 独立 worktree / 被摘掉的能力承担——和别家传
//! 「跳过审批」开关是同一个立场。
//!
//! ## item 折叠规则
//!
//! | 帧 | 条件 | 产出 |
//! |---|---|---|
//! | `item/started` | `kind = toolCall` | `ToolCall {id, name, input}` |
//! | `item/started` | `kind = agentMessage` / `reasoning` | 不发事件（正文与思考都等 delta） |
//! | `item/delta` | 该 itemId 是 `agentMessage` 且 `field = text` | `TextDelta`，并记住「这一段流过」 |
//! | `item/delta` | 该 itemId 是 `reasoning` 且 `field = text` 或以 `summary` 开头 | `ThinkingDelta` |
//! | `item/completed` | `kind = agentMessage` | 记下正文（`messagePhase = finalAnswer` 的那条优先）；**没流过** deltas 才整段发 `TextDelta`，否则同一句会显示两次 |
//! | `item/completed` | `kind = toolCall` | `ToolResult {id, output, is_error}`，`output` 取 `visibleOutput`，空了取 `failureReason` |
//! | `session/tokenUsage` | — | 不发事件（PAI 自己记账），只记日志 |
//!
//! `item/delta` 不带 `field` 时按 `text` 处理；itemId 没登记过 kind 的 delta 直接丢。
//!
//! ## 超时
//!
//! - `initialize` 握手 60s：muse 起来了却不说话（未登录、serve 卡在加载）时不能再等。
//! - 一轮本身**没有**超时：一轮可能跑几分钟，收手的唯一手段是取消。
//! - 取消宽限 2s（[`CANCEL_GRACE`]）：`turn/cancel` 发出去之后等对端折叠出 `cancelled`
//!   终局；到点还没收口就杀整棵进程树（杀树走 `ProcessWire::kill` → `kill_tree`）。
//!
//! ## 自定义参数里被挡的 token
//!
//! `serve` / `exec` / `resume` / `login` / `logout` / `auth` / `--yolo` / `--print` /
//! `-h` / `--help` / `--disable-sandbox`。理由：`serve` 是协议宿主，其余每个子命令都是
//! 交互面或一次性执行，谁都不能把协议进程换成 TUI、登录流程或一次性 exec——那种进程一个
//! MSP 帧都不会回。`--yolo` 也在表里，因为审批是 wire 上的会话属性。
//!
//! `--disable-sandbox` 与前两类不同：它不换进程，但**能绕掉我们刚定下的安全边界**——
//! 启动参数里不摘沙箱，配置里的自定义参数却能把它摘掉，那条决定就等于没有。挡在这里，
//! 淘沙箱这件事只能改代码常量、走一次评审。
//!
//! ## 取消
//!
//! **先请对端自己收尾，宽限到点再杀树。** 取消走 `turn/cancel`
//! （`{sessionId, commandId}`，与 `turn/interrupt` 同形、不带 `retract`）：它的应答只表示
//! 「收到了」，这一轮真正结束要等 `cancelled` 终局。宽限期（[`CANCEL_GRACE`]）里继续读帧
//! 折叠，拿到终局就收手；等不到才杀整棵进程树，终局固定 `Cancelled`。
//!
//! 为什么不像参考实现那样直接杀：官方 host-operations 写明「killing the process instead
//! writes nothing, by design」，直接杀会连 `cancelled` 终局与会话收尾记录一起丢掉。
//! 会话还没建起来时没有可取消的轮次，`cancel_frame` 返回 `None`，骨架直接杀树。
//!
//! ## 官方文档与参考实现的差异（我按官方文档实现的地方）
//!
//! 1. **取消**：参考实现不发任何方法、直接杀进程组；官方文档有 `turn/cancel` 与
//!    `turn/interrupt` 两条停止道。这里用 `turn/cancel`（程序化取消，无 retract 语义）。
//! 2. **`turn/unqueued`**：官方文档明确「只折叠 `turn/completed` 的等待会永远挂住」——
//!    排队中的轮次被撤回时只有 `turn/unqueued`，不会有终局。这里把它当失败收口。
//! 3. `turn/completed` 的 `error` 带 `retryable`（对端判断能否重试），这里把它并进失败原因。
//!
//! ## 官方文档核对结论
//!
//! - 已核（官方页 → 本文件）：`muse serve` 是 stdio 协议宿主、`initialize` 之后发
//!   `initialized` 通知、审批模式是会话属性且「没有审批 flag」、`allowAll` 这类取值来自
//!   用户配置定义的模式、`turn/start` 立即返回、`turn/completed` 三态
//!   （completed / failed / cancelled）、`item/*` 折叠与 `field` 默认 `text`、
//!   `summary.N` 与 `output` 的 dotted field、`turn/cancel` 参数形状。
//! - 未核（只有参考实现这一侧）：`--disable-request-user-input` 这个启动开关——官方
//!   host-operations 页列的五组参数里没有它，且该页自己说「以 `muse serve --help` 为准」。
//!   **决定不带**：版本不认它时 host 会 `exit 2` 直接起不来，比「muse 来问用户、我们答得
//!   不理想」更糟。代价是 muse 可能就「需要用户输入」发反向请求，我们回空结果；对端把它
//!   当空答案还是当错误，只有真机能看到。装上后第一件事：`muse serve --help` 核这个参数。
//! - 未核：`--disable-sandbox` 的取舍不是核不核的问题，是边框问题——参考实现有容器，
//!   桌面机没有，所以**不摘沙箱**。开着沙箱可能在某些工具调用上被拦，那是有症状的失败。
//! - 未核（两侧都没有直接证据）：`session/start` 的 `allowAll` 是否总在用户配置里存在。
//!   官方说审批模式的取值来自「用户配置定义的模式」，配置里没有被拒时这一轮会以失败收口，
//!   原因里能看到对端的错误文案。
//!
//! ## 已知限制（骨架侧，已写进 crate 的 lib.rs）
//!
//! 1. 续接被拒（`error.data.kind`：`notFound` / `sessionInUse` …）与传输失败都只是
//!    `Failed(一句话)`：骨架把 `data` 压掉了，本适配器分不出「会话真的没了，只能新开」
//!    「会话正被另一个宿主占着」与「抖一下还能重试」，只能把几种可能都写进终局原因。
//! 2. 「没有 pending 请求时等下一帧」骨架没有公开入口，这里用公开的
//!    `wire.recv()` + `cancel.cancelled()` 组了一个选等再喂 `consume`。
//! 3. `initialized` 是通知，骨架没有 `notify`，这一帧直接写 wire。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use external_agent_core::jsonrpc::{JsonRpcConnection, JsonRpcHandler, JsonRpcWire};
use external_agent_core::{
    ExternalAgentClient, ExternalAgentError, ExternalStopReason, ExternalStreamEvent,
    ExternalTurnOutput, ExternalTurnRequest,
};
use external_agent_process::{ProcessSpec, ProcessWire, RunningProcess};
use serde_json::{json, Value};
use tokio::sync::mpsc;

/// 协议宿主的可执行文件名。
pub const LAUNCH_PROGRAM: &str = "muse";

/// 启动参数：协议宿主 + 一个工作区信任开关。
///
/// **沙箱保持开着**（没有任何 `--disable-*`）。参考实现跑在容器里，隔离边界是容器，
/// 所以它摘掉 muse 自己的沙箱是正当的；PAI 跑在用户桌面机上，没有容器这层边界，
/// muse 自己的沙箱就是唯一那道门，摘掉等于裸奔。官方 host-operations 写明 sandbox
/// 默认开、posture 是进程级且协议改不了——所以这里只能靠启动参数守住。
///
/// 代价要说清：开着沙箱，muse 可能在某些工具调用上被拦。这是**有症状的失败**
/// （工具报错，不是静默降级），可以接受；真出问题再单独立项，不在没实测的情况下先关。
///
/// `--trust-workspace` 留着：它只影响「要不要读工作区里的说明文件」，风险面小得多，
/// 而 PAI 的简报就放在工作目录里。
///
/// **不带 `--disable-request-user-input`**：本机没装 muse，核不了这个开关。带上而版本
/// 不认时 host 会在构造任何东西之前 `exit 2`，整个后端完全不能用；不带而 muse 真来问
/// 用户，那在协议层是反向请求，`answer_frame` 能应答。「起不来」比「答得不理想」更糟，
/// 所以不带。真机装上后第一件事是 `muse serve --help` 核这个参数，确认了再加回来。
///
/// 审批不在这里，也从来不在命令行上：它在 wire 上（`session/start` 的 `approvalMode`）。
pub const LAUNCH_ARGS: &[&str] = &["serve", "--trust-workspace"];

/// 自定义参数里一律剔除的 token（原因见模块文档）。
pub const BLOCKED_ARGS: &[&str] = &[
    "serve",
    "exec",
    "resume",
    "login",
    "logout",
    "auth",
    "--yolo",
    "--print",
    "-h",
    "--help",
    // 不换进程，但能绕掉「沙箱必须开着」这条决定：配置能摘沙箱，等于那条决定没有。
    "--disable-sandbox",
];

/// wire 上表示「不要停下来问人」的审批模式取值。
pub const APPROVAL_MODE: &str = "allowAll";

/// `initialize` 握手的上限。一轮本身不设超时。
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);

/// 发出 `turn/cancel` 之后等对端折叠出 `cancelled` 终局的宽限；到点还没收口就杀树。
pub const CANCEL_GRACE: Duration = Duration::from_secs(2);

/// Meta Muse Code 适配器。
///
/// 除 `drive` 之外，全部行为都是「拼参数 + 调骨架」；协议状态在
/// `MuseHandler` 与 `ItemState` 里，与进程无关，因此可以在进程内假对端上测。
pub struct MuseClient {
    /// 外部智能体可执行文件。
    pub program: String,
    /// 启动参数，默认 [`LAUNCH_ARGS`]。
    ///
    /// **私有**：这是「沙箱必须开着、协议进程不能被换掉」那条决定的最后一道门。字段一旦
    /// 公开，任何调用方都能直接 `client.args.push("--disable-sandbox")` 或 `.clear()` 掉
    /// `serve`，绕过 [`filter_extra_args`]，那条守卫就退化成「只挡住了其中一条路」。
    /// 追加参数只有一个入口：[`MuseClient::with_extra_args`]。
    args: Vec<String>,
    /// 追加的环境变量。
    pub env: Vec<(String, String)>,
    /// 发出 `turn/cancel` 之后等对端收尾的宽限。
    pub cancel_grace: Duration,
}

impl MuseClient {
    pub fn new() -> Self {
        Self {
            program: LAUNCH_PROGRAM.to_string(),
            args: LAUNCH_ARGS.iter().map(|arg| (*arg).to_string()).collect(),
            env: Vec::new(),
            cancel_grace: CANCEL_GRACE,
        }
    }

    /// 换可执行文件（例如装到非 PATH 位置的 `muse`）。
    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program = program.into();
        self
    }

    /// 追加自定义参数。被挡的 token 在这里剔除，不会到命令行上。
    pub fn with_extra_args(mut self, args: Vec<String>) -> Self {
        self.args.extend(filter_extra_args(&args));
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
    /// 通道做成泛型，是为了让协议层（帧分类、item 折叠、终局判定、取消）能在进程内
    /// 假对端上跑：那部分才容易写错，不需要起真进程。
    async fn drive<W: JsonRpcWire>(
        &self,
        wire: W,
        req: ExternalTurnRequest,
        tx: mpsc::Sender<ExternalStreamEvent>,
    ) -> Result<ExternalTurnOutput, ExternalAgentError> {
        // 宽限交给骨架：取消时它先发 handler 给的 `turn/cancel`，宽限到点再杀树。
        let mut conn = JsonRpcConnection::new(
            wire,
            MuseHandler::new(tx),
            req.cancel.clone(),
            self.cancel_grace,
        );

        if let Err(stop) = handshake(&mut conn).await {
            return Ok(conn.finish(stop));
        }
        if let Err(stop) = open_session(&mut conn, &req).await {
            return Ok(conn.finish(stop));
        }
        if let Err(stop) = start_turn(&mut conn, &req).await {
            return Ok(conn.finish(stop));
        }

        let stop = await_turn(&mut conn, self.cancel_grace).await;
        Ok(conn.finish(stop))
    }
}

impl Default for MuseClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExternalAgentClient for MuseClient {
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

    /// 这家 CLI 没有会话清理入口；运行时只清 PAI 侧的绑定。
    async fn delete_session(&self, _session_id: &str) -> Result<bool, ExternalAgentError> {
        Ok(false)
    }
}

// ── 四步：握手 / 开会话 / 提交 / 等收口 ──

/// `initialize` + `initialized`。握手有 60s 上限。
async fn handshake<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, MuseHandler>,
) -> Result<(), ExternalStopReason> {
    let hello = json!({
        "clientInfo": { "name": "p-ai", "version": env!("CARGO_PKG_VERSION") },
        "capabilities": {},
    });
    match tokio::time::timeout(HANDSHAKE_TIMEOUT, conn.call("initialize", hello)).await {
        Ok(Ok(_)) => {}
        Ok(Err(stop)) => return Err(stop),
        // muse 起来了却不说话：未登录，或者 serve 卡在加载。再等下去只是把超时推给上层。
        Err(_) => {
            return Err(ExternalStopReason::Failed(format!(
                "muse 在 {}s 内没有应答 initialize 握手",
                HANDSHAKE_TIMEOUT.as_secs()
            )))
        }
    }

    // `initialized` 是通知，不是请求：骨架没有 notify，这一帧直接写 wire。
    // 写成请求会等一个永不到来的应答，整轮卡在握手后面。
    let initialized = json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} });
    if let Err(err) = conn.wire.send(&initialized.to_string()).await {
        return Err(ExternalStopReason::Failed(format!(
            "写 initialized 到 muse 失败: {err}"
        )));
    }
    Ok(())
}

/// 开新会话或续接。
///
/// 续接失败**不**退回新会话：那会把上下文悄悄丢掉，用户以为在接着说，其实从零开始。
async fn open_session<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, MuseHandler>,
    req: &ExternalTurnRequest,
) -> Result<(), ExternalStopReason> {
    match resume_session_id(req) {
        Some(session_id) => {
            // 先记下来：续接过程中被取消时，终局要能交出这个 id。
            conn.handler.set_session_id(session_id.clone());
            let params = json!({
                "commandId": uuid_v7(),
                "sessionId": session_id,
                "history": "inline",
            });
            let result = match conn.call("session/resume", params).await {
                Ok(result) => result,
                Err(ExternalStopReason::Failed(message)) => {
                    // 骨架把 error.data 压掉了，分不出 kind=notFound（会话真没了，只能新开）
                    // 与传输失败（还能重试同一个会话），所以两种可能都写进原因。
                    return Err(ExternalStopReason::Failed(format!(
                        "续接会话 {session_id} 失败：{message}"
                    )));
                }
                Err(stop) => return Err(stop),
            };
            if let Some(id) = session_id_of(&result) {
                conn.handler.set_session_id(id);
            }
            let Some(session_id) = conn.handler.session_id() else {
                return Err(ExternalStopReason::Failed(
                    "续接之后拿不到会话 id".to_string(),
                ));
            };

            // 续接恢复的是这个会话当初的审批模式，不一定是 allowAll。不重新声明，
            // 下一个工具调用就会停下来等一个不会出现的批准。
            conn.call(
                "session/setApprovalMode",
                json!({
                    "commandId": uuid_v7(),
                    "sessionId": session_id,
                    "mode": APPROVAL_MODE,
                }),
            )
            .await?;

            // 用户可能正是在上一轮之后换了模型，所以续接也要写。
            if let Some(model) = trimmed(&req.model) {
                conn.call(
                    "session/setModel",
                    json!({
                        "commandId": uuid_v7(),
                        "sessionId": session_id,
                        "model": { "modelId": model },
                    }),
                )
                .await?;
            }
            Ok(())
        }
        None => {
            let mut params = json!({
                "commandId": uuid_v7(),
                "workspaceRoot": req.cwd,
                "approvalMode": APPROVAL_MODE,
            });
            if let Some(model) = trimmed(&req.model) {
                params["modelId"] = Value::String(model);
            }
            let result = conn.call("session/start", params).await?;
            let Some(session_id) = session_id_of(&result) else {
                return Err(ExternalStopReason::Failed(
                    "muse 建了会话但应答里没有 sessionId".to_string(),
                ));
            };
            conn.handler.set_session_id(session_id.clone());
            // 早一点交出去：即使这一轮随后被取消，PAI 也还拿着一个能续接的指针。
            conn.handler
                .push(ExternalStreamEvent::SessionId(session_id))
                .await;
            Ok(())
        }
    }
}

/// 提交这一条。`turn/start` 立即返回，真正的收口在 [`await_turn`]。
async fn start_turn<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, MuseHandler>,
    req: &ExternalTurnRequest,
) -> Result<(), ExternalStopReason> {
    let Some(session_id) = conn.handler.session_id() else {
        return Err(ExternalStopReason::Failed(
            "会话还没建立就发起了 turn/start".to_string(),
        ));
    };
    let mut params = json!({
        "commandId": uuid_v7(),
        "sessionId": session_id,
        "input": [{ "type": "text", "text": req.prompt }],
        "displayText": req.prompt,
    });
    if let Some(effort) = trimmed(&req.thinking_level) {
        params["reasoningEffort"] = Value::String(effort);
    }
    // 置位必须在这帧写出去之前：`session/resume` 之后对端可能已经开始回放历史，
    // 而回放与本轮的第一帧之间没有可依赖的先后保证。
    conn.handler.mark_turn_submitted();
    let result = conn.call("turn/start", params).await?;
    // 正常形态是「立即应答 + turn/completed 通知」收口。但终局字段若直接出现在应答里
    // （别的实现这么干过），就当场认下：再去等一个不会来的通知只会把这一轮挂到取消。
    if result.get("terminal").and_then(Value::as_str).is_some() {
        conn.handler.record_terminal(&result);
    }
    Ok(())
}

/// 读通知直到 `turn/completed`。
///
/// 终局帧先于 EOF、`session/closed` 与取消到达时，以终局为准——它们是同一件事的三种
/// 收尾信号，谁先到都不该把已经拿到的终局丢掉。
async fn await_turn<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, MuseHandler>,
    grace: Duration,
) -> ExternalStopReason {
    loop {
        if let Some(terminal) = conn.handler.terminal().cloned() {
            return turn_stop(&terminal, conn.handler.output());
        }
        if conn.handler.session_closed() {
            return ExternalStopReason::Failed("muse 在 turn/completed 之前关掉了会话".to_string());
        }
        match next_wake(conn).await {
            Wake::Cancelled => return cancel_turn(conn, grace).await,
            Wake::Line(Err(err)) => {
                return ExternalStopReason::Failed(format!("读 muse 输出失败: {err}"))
            }
            Wake::Line(Ok(None)) => {
                // EOF：终局帧可能刚读进来，先看它，再判失败。
                return match conn.handler.terminal().cloned() {
                    Some(terminal) => turn_stop(&terminal, conn.handler.output()),
                    None => ExternalStopReason::Failed(
                        "muse 在 turn/completed 之前退出了（进程提前结束）".to_string(),
                    ),
                };
            }
            Wake::Line(Ok(Some(text))) => {
                if let Err(message) = conn.consume(&text, None).await {
                    return ExternalStopReason::Failed(format!("消化 muse 的帧失败: {message}"));
                }
            }
        }
    }
}

/// 等下一帧时先到来的东西。
enum Wake {
    Cancelled,
    Line(std::io::Result<Option<String>>),
}

/// 取消：先请对端自己收尾（`turn/cancel`），宽限到点再杀树。
///
/// 直接杀是什么都不写的（官方 host-operations：killing the process instead writes
/// nothing），而 `turn/cancel` 的应答只表示「收到了」。所以宽限期里继续读帧折叠，
/// 拿到 `cancelled` 终局就收手；等不到才让调用方的 `finish` 杀树。
async fn cancel_turn<W: JsonRpcWire>(
    conn: &mut JsonRpcConnection<W, MuseHandler>,
    grace: Duration,
) -> ExternalStopReason {
    let Some(frame) = conn.handler.cancel_frame() else {
        // 会话还没建起来，没有可取消的轮次：直接杀。
        return ExternalStopReason::Cancelled;
    };
    if let Err(err) = conn.wire.send(&frame.to_string()).await {
        log::debug!(target: "p_ai", "发送 turn/cancel 失败，直接杀树: {err}");
        return ExternalStopReason::Cancelled;
    }

    let deadline = tokio::time::sleep(grace);
    tokio::pin!(deadline);
    loop {
        if let Some(terminal) = conn.handler.terminal().cloned() {
            // 对端在宽限内收了口：按它给的终局交（cancelled → Cancelled）。
            return turn_stop(&terminal, conn.handler.output());
        }
        let next = tokio::select! {
            biased;
            _ = &mut deadline => break,
            line = conn.wire.recv() => line,
        };
        match next {
            Ok(Some(text)) => {
                if conn.consume(&text, None).await.is_err() {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    ExternalStopReason::Cancelled
}

/// 等下一行，取消优先：已经不要这一轮了，不必再读。
///
/// 骨架的 `next_step` 是私有件，这里用它同一个形状组一遍（`wire.recv()` 与
/// `cancel.cancelled()` 各借一个字段）；等骨架补上公开的 `next_event` 后这个函数可以
/// 整块删掉，见 crate 的 lib.rs 第 3 条。
async fn next_wake<W: JsonRpcWire>(conn: &mut JsonRpcConnection<W, MuseHandler>) -> Wake {
    let cancel = conn.cancel.clone();
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Wake::Cancelled,
        line = conn.wire.recv() => Wake::Line(line),
    }
}

/// 终局帧 → 这一轮怎么结束的。
fn turn_stop(terminal: &Terminal, output: Option<String>) -> ExternalStopReason {
    match terminal.status.as_str() {
        "completed" => match output {
            // 完成了却没有正文，不算成功：UI 上会是一条空回复，看起来像挂了。
            Some(text) if !text.trim().is_empty() => ExternalStopReason::Completed,
            _ => ExternalStopReason::Failed("muse 完成了这一轮，但没有给出最终正文".to_string()),
        },
        // 对端自己中止了这一轮（例如它内部的取消）：PAI 只有「被取消」这一个中止档。
        "cancelled" => ExternalStopReason::Cancelled,
        "failed" => ExternalStopReason::Failed(terminal.describe()),
        "" => ExternalStopReason::Failed("muse 这一轮没有给出终局状态".to_string()),
        other => ExternalStopReason::Failed(format!(
            "muse 报了一个认不出的终局状态 {other}：{}",
            terminal.describe()
        )),
    }
}

// ── MSP 的 handler：通知怎么翻、反向请求怎么答、取消发什么 ──

/// MSP 的 [`JsonRpcHandler`]。
///
/// 这一轮的所有协议状态都在这里：item 的 kind 与「是否流过」，最后一条 agentMessage，
/// 终局帧，会话 id。连接对象只负责帧的收发。
pub struct MuseHandler {
    tx: mpsc::Sender<ExternalStreamEvent>,
    state: ItemState,
    terminal: Option<Terminal>,
    session_closed: bool,
    session_id: Option<String>,
    /// `turn/start` 是否已经发出。
    ///
    /// 续接请求的是 `history: "inline"`，对端可以先用 `item/*` 通知把前几轮的历史回放
    /// 一遍。那些帧不是这一轮的输出：放进来会有一个很难查的症状——本轮若没有
    /// `agentMessage` 完成帧，`output()` 退到 `streamed_text` 兜底，前几轮的全文就变成了
    /// 这一轮的正文。ACP 侧 `prompt_sent` 挡的是同一件事，判据换成 MSP 的提交动作。
    turn_submitted: bool,
}

impl MuseHandler {
    fn new(tx: mpsc::Sender<ExternalStreamEvent>) -> Self {
        Self {
            tx,
            state: ItemState::default(),
            terminal: None,
            session_closed: false,
            session_id: None,
            turn_submitted: false,
        }
    }

    /// 记下「提交请求即将发出」。必须在 `turn/start` 写出去之前调用。
    fn mark_turn_submitted(&mut self) {
        self.turn_submitted = true;
    }

    /// `turn/start` 之前到达的 `item/*` 是历史回放，一律丢弃并返回 `true`。
    ///
    /// 只挡 `item/*`：`turn/completed` / `session/closed` 是会话级信号，与回放无关。
    fn is_replay(&self, method: &str, item_id: &str) -> bool {
        if self.turn_submitted {
            return false;
        }
        log::debug!(
            target: "p_ai",
            "turn/start 之前的 {method} 是历史回放，丢弃: {item_id}"
        );
        true
    }

    /// 接收端关掉不算错误：调用方不要后续事件了。
    async fn push(&mut self, event: ExternalStreamEvent) {
        let _ = self.tx.send(event).await;
    }

    fn set_session_id(&mut self, session_id: String) {
        self.session_id = Some(session_id);
    }

    fn terminal(&self) -> Option<&Terminal> {
        self.terminal.as_ref()
    }

    /// 认下终局。通知与 `turn/start` 应答用的是同一套字段。
    fn record_terminal(&mut self, params: &Value) {
        self.terminal = Some(Terminal::from_params(params));
    }

    fn session_closed(&self) -> bool {
        self.session_closed
    }

    fn output(&self) -> Option<String> {
        self.state.output()
    }

    async fn on_item_started(&mut self, params: &Value) {
        let Some(item) = params.get("item") else {
            return;
        };
        let item_id = str_field(item, "itemId");
        if self.is_replay("item/started", &item_id) {
            return;
        }
        let kind = str_field(item, "kind");
        self.state.set_kind(&item_id, &kind);
        // 正文与思考都等 delta：started 只有 kind，没有任何内容。
        if kind == "toolCall" {
            self.push(ExternalStreamEvent::ToolCall {
                id: call_id(item),
                name: tool_name(item),
                input: tool_input(item.get("args")),
            })
            .await;
        } else if kind != "agentMessage" && kind != "reasoning" {
            // kind 是开放枚举：认不出的按通用方式处理，这里没有对应事件，只记一条日志。
            log::debug!(target: "p_ai", "MSP item 的 kind 认不出，未产出事件: {kind}");
        }
    }

    async fn on_item_delta(&mut self, params: &Value) {
        let item_id = str_field(params, "itemId");
        if self.is_replay("item/delta", &item_id) {
            return;
        }
        let delta = str_field(params, "delta");
        if delta.is_empty() {
            return;
        }
        let field = {
            let field = str_field(params, "field");
            if field.is_empty() {
                "text".to_string()
            } else {
                field
            }
        };
        // 先把 kind 取成自己的值：后面要 &mut self 推事件。
        let kind = self.state.kind_of(&item_id).map(str::to_string);
        match kind.as_deref() {
            Some("agentMessage") if field == "text" => {
                self.state.mark_streamed(&item_id);
                self.state.append_streamed(&delta);
                self.push(ExternalStreamEvent::TextDelta(delta)).await;
            }
            // 思考的 delta 有两种 field：正文 text，以及 summary*。
            Some("reasoning") if field == "text" || field.starts_with("summary") => {
                self.push(ExternalStreamEvent::ThinkingDelta(delta)).await;
            }
            _ => {}
        }
    }

    async fn on_item_completed(&mut self, params: &Value) {
        let Some(item) = params.get("item") else {
            return;
        };
        let item_id = str_field(item, "itemId");
        if self.is_replay("item/completed", &item_id) {
            return;
        }
        let kind = str_field(item, "kind");
        match kind.as_str() {
            "agentMessage" => {
                let text = str_field(item, "text");
                let phase = str_field(item, "messagePhase");
                let streamed = self.state.was_streamed(&item_id);
                self.state.observe(&text, &phase);
                // 流过 deltas 的正文不再整段重发：同一句会显示两次。
                if !text.is_empty() && !streamed {
                    self.push(ExternalStreamEvent::TextDelta(text)).await;
                }
            }
            "toolCall" => {
                let failure = str_field(item, "failureReason");
                let visible = str_field(item, "visibleOutput");
                let status = str_field(item, "status");
                let output = if visible.is_empty() {
                    failure.clone()
                } else {
                    visible
                };
                let is_error = !failure.is_empty() || matches!(status.as_str(), "failed" | "error");
                self.push(ExternalStreamEvent::ToolResult {
                    id: call_id(item),
                    output,
                    is_error,
                })
                .await;
            }
            _ => {}
        }
    }
}

#[async_trait]
impl JsonRpcHandler for MuseHandler {
    fn answer_frame(&mut self, request_id: &Value, method: &str, _params: &Value) -> Option<Value> {
        // MSP 的契约要求每个反向请求都拿到应答，不应答会把这一轮挂住。
        //
        // 两类反向请求会到这里：
        // - 审批：这一轮是 allowAll，所以是计划外的门，空结果放行。
        // - 需要用户输入（clarify）：启动参数里**没有** `--disable-request-user-input`
        //   （见 LAUNCH_ARGS 的理由），所以这是预期内的请求。无头执行没有第二个能回答的人，
        //   只能回空结果；对端把它当空答案还是当错误，只有真机能看到。
        //
        // 认不出的方法也回空结果而不是 -32601：这一轮的目标是把活干完，回错误只会让对端
        // 改路或失败，而我们没有任何方法名可以「认对」。
        log::warn!(target: "p_ai", "muse 发来反向请求 {method}，回空结果");
        Some(json!({ "jsonrpc": "2.0", "id": request_id, "result": {} }))
    }

    async fn on_notification(&mut self, method: &str, value: &Value) {
        let params = &value["params"];
        match method {
            "item/started" => self.on_item_started(params).await,
            "item/delta" => self.on_item_delta(params).await,
            "item/completed" => self.on_item_completed(params).await,
            "turn/completed" => self.record_terminal(params),
            // 排队中的轮次被撤回时只有这一条，不会有 turn/completed：只等终局的等待会
            // 永远挂住（官方文档点名过这个坑）。这里当失败收口。
            "turn/unqueued" => self.record_terminal(&json!({
                "terminal": "failed",
                "reason": "muse 把这一轮从队列里撤回了（turn/unqueued）",
            })),
            "session/closed" => self.session_closed = true,
            "turn/started" => log::debug!(target: "p_ai", "muse 开始了这一轮"),
            // 用量归 PAI 自己的记账，这里只留一条日志。
            "session/tokenUsage" => {
                log::debug!(target: "p_ai", "muse 报了这一轮的用量，PAI 自己记账，这里不产出事件")
            }
            // item/updated 是「非终态的整条替换」，最终真相在 item/completed；
            // 我们只持有正文，不需要半路替换。
            other => log::debug!(target: "p_ai", "MSP 忽略通知 {other}"),
        }
    }

    fn cancel_frame(&self) -> Option<Value> {
        // `turn/cancel`：普通命令道上的程序化取消，与 `turn/interrupt` 同形、不带 retract。
        // 会话还没建起来时没有可取消的轮次，返回 None 让骨架直接杀树。
        //
        // 带 `id`：它是命令，对端会回应答（应答只表示「收到了」，终局另发）。
        let session_id = self.session_id.clone()?;
        Some(json!({
            "jsonrpc": "2.0",
            "id": uuid_v7(),
            "method": "turn/cancel",
            "params": { "sessionId": session_id, "commandId": uuid_v7() },
        }))
    }

    fn session_id(&self) -> Option<String> {
        self.session_id.clone()
    }
}

// ── 这一轮的协议状态 ──

/// item 折叠需要的账本。
#[derive(Default)]
struct ItemState {
    /// itemId → item kind：delta 只带 itemId，kind 来自 started / completed。
    kinds: HashMap<String, String>,
    /// 已经流过正文 delta 的 itemId。
    streamed: HashSet<String>,
    /// 流过通道的正文，按到达顺序拼起来。
    ///
    /// 参考实现只用 `item/completed` 的 `text` 判空；这里再兜一层，免得对端只在 delta
    /// 里给正文、completed 的 text 留空时，把成功的一轮判成「没有给出正文」。
    streamed_text: String,
    /// 最后一条 `messagePhase = finalAnswer` 的正文。
    final_answer: Option<String>,
    /// 最后一条 agentMessage 的正文（不论 phase）。
    last_answer: Option<String>,
}

impl ItemState {
    fn set_kind(&mut self, item_id: &str, kind: &str) {
        if item_id.is_empty() || kind.is_empty() {
            return;
        }
        self.kinds.insert(item_id.to_string(), kind.to_string());
    }

    fn kind_of(&self, item_id: &str) -> Option<&str> {
        self.kinds.get(item_id).map(String::as_str)
    }

    fn mark_streamed(&mut self, item_id: &str) {
        self.streamed.insert(item_id.to_string());
    }

    fn was_streamed(&self, item_id: &str) -> bool {
        self.streamed.contains(item_id)
    }

    fn append_streamed(&mut self, delta: &str) {
        self.streamed_text.push_str(delta);
    }

    fn observe(&mut self, text: &str, phase: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.last_answer = Some(text.to_string());
        if phase == "finalAnswer" {
            self.final_answer = Some(text.to_string());
        }
    }

    /// 这一轮的正文：对端自己的 finalAnswer 标记优先，其次最后一条 agentMessage，
    /// 最后兜流过通道的正文。
    fn output(&self) -> Option<String> {
        self.final_answer
            .clone()
            .or_else(|| self.last_answer.clone())
            .or_else(|| {
                if self.streamed_text.trim().is_empty() {
                    None
                } else {
                    Some(self.streamed_text.clone())
                }
            })
    }
}

/// `turn/completed` 的终局信息。
#[derive(Debug, Clone)]
struct Terminal {
    /// `completed` / `cancelled` / `failed`；缺字段时是空串。
    status: String,
    reason: Option<String>,
    kind: Option<String>,
    message: Option<String>,
    /// 对端对「同样的输入再交一次会不会成」的判断。
    retryable: Option<bool>,
}

impl Terminal {
    fn from_params(params: &Value) -> Self {
        let error = params.get("error");
        Self {
            status: str_field(params, "terminal"),
            reason: non_empty(str_field(params, "reason")),
            kind: error
                .and_then(|error| error.get("kind"))
                .and_then(Value::as_str)
                .map(str::to_string),
            message: error
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string),
            retryable: error
                .and_then(|error| error.get("retryable"))
                .and_then(Value::as_bool),
        }
    }

    /// 失败原因：`kind: message` 优先，其次 `reason`。
    fn describe(&self) -> String {
        let mut described = if let Some(message) = &self.message {
            match &self.kind {
                Some(kind) => format!("{kind}: {message}"),
                None => message.clone(),
            }
        } else if let Some(reason) = &self.reason {
            reason.clone()
        } else {
            "muse 报了一次失败但没有给出原因".to_string()
        };
        if self.retryable == Some(true) {
            described.push_str("（对端判断这次失败可以重试）");
        }
        described
    }
}

// ── 参数与字段 ──

/// 剔除被挡的 token。只比对整 token（`--yolo=true` 这种拼写也拦，见 `is_blocked`）。
pub fn filter_extra_args(args: &[String]) -> Vec<String> {
    let mut kept = Vec::with_capacity(args.len());
    for arg in args {
        if is_blocked(arg) {
            log::warn!(target: "p_ai", "丢弃会换掉 muse 协议进程的参数: {arg}");
            continue;
        }
        kept.push(arg.clone());
    }
    kept
}

/// 这个 token 会不会把协议进程换成别的入口。
///
/// 参考实现按整 token 比对（`blockedStandalone`）。这里额外认 `--yolo=true` 这种带值
/// 拼写：MSP 的 `--yolo` 是无值开关，等号形态只可能是手工拼出来的，同样要拦。
fn is_blocked(arg: &str) -> bool {
    let token = arg.trim();
    BLOCKED_ARGS
        .iter()
        .any(|blocked| token == *blocked || token.starts_with(&format!("{blocked}=")))
}

/// 取一个字符串字段。
fn str_field(object: &Value, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn non_empty(text: String) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn trimmed(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn resume_session_id(req: &ExternalTurnRequest) -> Option<String> {
    trimmed(&req.resume_session_id)
}

/// `session/start` / `session/resume` 的应答里那个会话 id。
fn session_id_of(result: &Value) -> Option<String> {
    let session_id = result.get("session")?.get("sessionId")?.as_str()?;
    non_empty(session_id.to_string())
}

fn tool_name(item: &Value) -> String {
    let tool = str_field(item, "tool");
    if !tool.is_empty() {
        return tool;
    }
    let label = str_field(item, "displayLabel");
    if !label.is_empty() {
        return label;
    }
    "tool".to_string()
}

fn call_id(item: &Value) -> String {
    for key in ["callId", "toolCallId", "itemId"] {
        let value = str_field(item, key);
        if !value.is_empty() {
            return value;
        }
    }
    String::new()
}

/// 工具参数：MSP 文档里 `args` 是「模型写的原样参数串」。
///
/// 所以先按字符串解开再解析；已经解好的对象也认。解不出对象的值挂在 `arguments` 下
/// 留着——工具面板要能显示当时到底用了什么，静默丢掉等于让人猜。
fn tool_input(raw: Option<&Value>) -> Value {
    match raw {
        None | Some(Value::Null) => Value::Null,
        Some(Value::Object(map)) => Value::Object(map.clone()),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Value::Null;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(Value::Object(map)) => Value::Object(map),
                _ => json!({ "arguments": trimmed }),
            }
        }
        Some(other) => json!({ "arguments": other.to_string() }),
    }
}

/// 生成一个 UUIDv7。
///
/// MSP 要求 `commandId` 是 UUIDv7：它从提交帧的 commandId 派生这一轮的 `turnId`，
/// 别的版本会被 `invalidParams` 拒掉。时间在高位、序号在低位，同一毫秒内也不会撞。
///
/// 不引第三方 uuid crate：这里只需要「格式合法 + 单调不撞」，随机位用纳秒与进程内
/// 递增号填，够用，也不必为一次 id 生成多带一个依赖。
fn uuid_v7() -> String {
    static TICK: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let millis = now.as_millis() as u64;
    let tick = TICK.fetch_add(1, Ordering::Relaxed);

    let mut bytes = [0u8; 16];
    // 前 48 位：毫秒时间戳。
    bytes[..6].copy_from_slice(&millis.to_be_bytes()[2..8]);
    // rand_a：低 8 位是进程内序号（同毫秒内递增、保证不撞），高 4 位掺一点毫秒内的纳秒。
    let rand_a = ((tick & 0x00FF) | (((now.subsec_nanos() as u64) >> 8) & 0x0F00)) & 0x0FFF;
    bytes[6] = 0x70 | (rand_a >> 8) as u8;
    bytes[7] = rand_a as u8;
    // 版本位 7x 之后是变体位 10xx。
    bytes[8] = 0x80 | ((tick >> 8) & 0x3F) as u8;
    let tail = (millis ^ tick.rotate_left(17)).to_be_bytes();
    bytes[9..16].copy_from_slice(&tail[1..8]);

    let hex = |slice: &[u8]| {
        slice
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(&bytes[0..4]),
        hex(&bytes[4..6]),
        hex(&bytes[6..8]),
        hex(&bytes[8..10]),
        hex(&bytes[10..16])
    )
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use std::time::Instant;

    use external_agent_core::jsonrpc::JsonRpcWire;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
    use tokio_util::sync::CancellationToken;

    use super::*;

    // ── 启动参数 ──

    /// 协议入口是 `serve`，而且绝不能带 `--yolo`：审批是 wire 上的会话属性。
    #[test]
    /// 协议入口是 `serve`；不摘沙箱、不带审批开关。
    ///
    /// 这条用例是三处决定的守卫：谁把 `--disable-sandbox` 或 `--yolo` 加回来，
    /// 谁把 `--disable-request-user-input` 提前带上，都会立刻红。
    fn launch_args_start_serve_without_yolo() {
        assert_eq!(LAUNCH_PROGRAM, "muse");
        assert_eq!(
            LAUNCH_ARGS.first(),
            Some(&"serve"),
            "协议宿主是 `muse serve`"
        );
        assert!(
            !LAUNCH_ARGS.contains(&"--yolo"),
            "--yolo 是 TUI 专属，serve 上没有这个开关，审批在 wire 上选"
        );
        assert!(
            !LAUNCH_ARGS.contains(&"--disable-sandbox"),
            "桌面机上没有容器这层边界，muse 自己的沙箱就是唯一那道门，不能摘"
        );
        assert!(
            LAUNCH_ARGS.contains(&"--trust-workspace"),
            "PAI 的简报在工作目录里，读不到它 agent 就看不见任务"
        );
        assert!(
            !LAUNCH_ARGS.contains(&"--disable-request-user-input"),
            "这个开关在参考实现里见过、官方文档没列；版本不认它时 host 直接 exit 2 起不来，\
             比 muse 来问用户更糟。真机核过 `muse serve --help` 再加回来"
        );

        let client = MuseClient::new();
        assert_eq!(client.program, LAUNCH_PROGRAM);
        assert_eq!(
            client.args,
            LAUNCH_ARGS
                .iter()
                .map(|arg| (*arg).to_string())
                .collect::<Vec<_>>()
        );
    }

    /// 被挡的 token 一个都不能到命令行上：它们会把协议进程换成 TUI、登录流程或一次性 exec。
    #[test]
    fn blocked_tokens_never_reach_the_protocol_process() {
        let args = [
            "--verbose",
            "serve",
            "--yolo",
            "exec",
            "--print",
            "-h",
            "--help",
            "login",
            "logout",
            "auth",
            "resume",
            "--yolo=true",
            "--disable-sandbox",
            "--model=x",
        ]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect::<Vec<_>>();

        assert_eq!(
            filter_extra_args(&args),
            vec!["--verbose".to_string(), "--model=x".to_string()],
            "只留不影响协议入口、也绕不过安全边界的参数"
        );
    }

    /// commandId 必须是 UUIDv7，同毫秒内也不能撞。
    #[test]
    fn uuid_command_ids_are_well_formed() {
        let first = uuid_v7();
        let second = uuid_v7();
        assert!(is_uuid_v7(&first), "{first}");
        assert!(is_uuid_v7(&second), "{second}");
        assert_ne!(first, second, "同一毫秒内的两次调用也必须不同");
    }

    /// 工具参数是「原样参数串」，解不出对象也要留着。
    #[test]
    fn tool_input_keeps_a_verbatim_argument_string() {
        assert_eq!(
            tool_input(Some(&json!({ "cmd": "ls" }))),
            json!({ "cmd": "ls" }),
            "已经解好的对象原样带走"
        );
        assert_eq!(
            tool_input(Some(&json!("{\"cmd\":\"ls\"}"))),
            json!({ "cmd": "ls" }),
            "参数串里塞着对象时解开"
        );
        assert_eq!(
            tool_input(Some(&json!("ls -la"))),
            json!({ "arguments": "ls -la" }),
            "解不出对象的参数串按原样挂在 arguments 下，不静默丢掉"
        );
        assert_eq!(tool_input(None), Value::Null);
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
            cwd: "/w".to_string(),
            resume_session_id: resume_session_id.map(str::to_string),
            model: None,
            thinking_level: None,
            cancel: CancellationToken::new(),
        }
    }

    fn drain(mut rx: mpsc::Receiver<ExternalStreamEvent>) -> Vec<ExternalStreamEvent> {
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        events
    }

    fn is_uuid_v7(id: &str) -> bool {
        let bytes = id.as_bytes();
        if bytes.len() != 36 {
            return false;
        }
        if bytes[8] != b'-' || bytes[13] != b'-' || bytes[18] != b'-' || bytes[23] != b'-' {
            return false;
        }
        if bytes[14] != b'7' {
            return false;
        }
        if !matches!(bytes[19], b'8' | b'9' | b'a' | b'b') {
            return false;
        }
        bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 8 | 13 | 18 | 23) || byte.is_ascii_hexdigit())
    }

    fn text_of(events: &[ExternalStreamEvent]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                ExternalStreamEvent::TextDelta(delta) => Some(delta.as_str()),
                _ => None,
            })
            .collect()
    }

    // ── 协议整条链 ──

    #[tokio::test]
    async fn drives_one_message_through_the_whole_protocol() {
        let (wire, mut peer, killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            assert_eq!(frame["params"]["clientInfo"]["name"], "p-ai");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": {
                    "serverInfo": { "name": "muse", "version": "1.4.10" },
                    "schema": { "version": 1 },
                },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized", "握手第二步必须是通知");

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/start");
            assert_eq!(frame["params"]["approvalMode"], "allowAll");
            assert_eq!(frame["params"]["workspaceRoot"], "/w");
            assert_eq!(frame["params"]["modelId"], "muse-wonder-full-1.0");
            let command_id = frame["params"]["commandId"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            assert!(
                is_uuid_v7(&command_id),
                "commandId 必须是 UUIDv7: {command_id}"
            );
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-1" }, "viewCursor": "v1" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            assert_eq!(frame["params"]["sessionId"], "s-1");
            assert_ne!(
                frame["params"]["commandId"], command_id,
                "每一帧各自一个 commandId"
            );
            assert_eq!(frame["params"]["input"][0]["type"], "text");
            assert_eq!(frame["params"]["input"][0]["text"], "你好");
            assert_eq!(frame["params"]["displayText"], "你好");
            assert_eq!(frame["params"]["reasoningEffort"], "high");
            // turn/start 立即返回，收口靠 turn/completed。
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true, "disposition": "started" },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/started",
                "params": { "sessionId": "s-1", "turnId": "t-1" },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "sessionId": "s-1", "item": {
                    "itemId": "msg-1", "kind": "agentMessage", "status": "inProgress",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/delta",
                "params": { "sessionId": "s-1", "itemId": "msg-1", "field": "text", "delta": "Muse " },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/delta",
                "params": { "sessionId": "s-1", "itemId": "msg-1", "field": "text", "delta": "说完了" },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "sessionId": "s-1", "item": {
                    "itemId": "msg-1", "kind": "agentMessage", "status": "completed",
                    "messagePhase": "finalAnswer", "text": "Muse 说完了",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/tokenUsage",
                "params": { "sessionId": "s-1", "modelId": "muse-wonder-full-1.0", "usage": {
                    "inputTokens": 120, "outputTokens": 8, "cacheReadTokens": 20,
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "sessionId": "s-1", "turnId": "t-1", "terminal": "completed", "durationMs": 12 },
            }))
            .await;
            // 终局之后对端还会收尾；客户端应当已经不再需要它。
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(32);
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: Some("muse-wonder-full-1.0".to_string()),
            thinking_level: Some("high".to_string()),
            ..request("你好", None)
        };
        let output = MuseClient::new()
            .drive(wire, req, tx)
            .await
            .expect("假对端不该让适配器报错");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert_eq!(output.session_id.as_deref(), Some("s-1"));

        let events = drain(rx);
        assert!(
            matches!(events.first(), Some(ExternalStreamEvent::SessionId(id)) if id == "s-1"),
            "新建会话要先交出 session id: {events:?}"
        );
        assert_eq!(
            text_of(&events),
            "Muse 说完了",
            "正文只出现一次：流过的 delta 拼起来，completed 的整段不重发"
        );
        assert!(killed.load(Ordering::SeqCst), "收尾必须杀树");
    }

    /// item 折叠：工具调用、工具结果、思考增量、正文增量各落各的事件。
    #[tokio::test]
    async fn folds_items_into_text_thinking_and_tool_events() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-2" } },
            }))
            .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;

            // 工具调用：started 带 args（原样参数串），completed 带 visibleOutput。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": {
                    "itemId": "tool-1", "kind": "toolCall", "status": "inProgress",
                    "tool": "shell", "callId": "call-1", "args": "{\"cmd\":\"ls\"}",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "tool-1", "kind": "toolCall", "status": "completed",
                    "tool": "shell", "callId": "call-1", "visibleOutput": "a.txt",
                }},
            }))
            .await;
            // 思考：field 是 summary*。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": { "itemId": "think-1", "kind": "reasoning" } },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/delta",
                "params": { "itemId": "think-1", "field": "summary", "delta": "想一下" },
            }))
            .await;
            // 工具失败：没有 visibleOutput，只有 failureReason。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "tool-2", "kind": "toolCall", "status": "failed",
                    "tool": "shell", "callId": "call-2", "failureReason": "exit 1",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "msg-2", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "好了",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(32);
        let output = MuseClient::new()
            .drive(wire, request("跑一下", None), tx)
            .await
            .expect("假对端不该让适配器报错");
        peer_task.await.expect("假对端任务失败");
        assert_eq!(output.stop_reason, ExternalStopReason::Completed);

        let events = drain(rx);
        assert!(
            events.iter().any(|event| matches!(
                event,
                ExternalStreamEvent::ToolCall { id, name, input }
                    if id == "call-1" && name == "shell" && input["cmd"] == "ls"
            )),
            "工具调用要带 id / name / 解开后的参数: {events:?}"
        );
        assert!(
            events.iter().any(|event| matches!(
                event,
                ExternalStreamEvent::ToolResult { id, output, is_error }
                    if id == "call-1" && output == "a.txt" && !*is_error
            )),
            "工具结果取 visibleOutput: {events:?}"
        );
        assert!(
            events.iter().any(|event| matches!(
                event,
                ExternalStreamEvent::ToolResult { id, output, is_error }
                    if id == "call-2" && output == "exit 1" && *is_error
            )),
            "没有 visibleOutput 时取 failureReason，并标成错误: {events:?}"
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ExternalStreamEvent::ThinkingDelta(text) if text == "想一下")),
            "summary 增量要落成思考增量: {events:?}"
        );
        assert_eq!(
            text_of(&events),
            "好了",
            "没流过 delta 的正文靠 completed 补齐一次"
        );
    }

    /// 续接：重新声明审批模式、写模型，再提交；不重发 session id 事件。
    #[tokio::test]
    async fn resume_reasserts_approval_mode_and_model() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/resume");
            assert_eq!(frame["params"]["sessionId"], "s-9");
            assert_eq!(frame["params"]["history"], "inline");
            assert!(is_uuid_v7(
                frame["params"]["commandId"].as_str().unwrap_or_default()
            ));
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-9" } },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(
                frame["method"], "session/setApprovalMode",
                "续接恢复的是它当初的模式，必须重新声明"
            );
            assert_eq!(frame["params"]["sessionId"], "s-9");
            assert_eq!(frame["params"]["mode"], "allowAll");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-9", "mode": "allowAll" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/setModel");
            assert_eq!(frame["params"]["sessionId"], "s-9");
            assert_eq!(frame["params"]["model"]["modelId"], "new-model");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "sessionId": "s-9", "modelId": "new-model" },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            assert!(
                frame["params"].get("approvalMode").is_none(),
                "审批模式是会话属性，不进 turn"
            );
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "m", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "续上了",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(32);
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            model: Some("new-model".to_string()),
            ..request("接着说", Some("s-9"))
        };
        let output = MuseClient::new()
            .drive(wire, req, tx)
            .await
            .expect("假对端不该让适配器报错");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert_eq!(output.session_id.as_deref(), Some("s-9"));
        assert!(
            !drain(rx)
                .iter()
                .any(|event| matches!(event, ExternalStreamEvent::SessionId(_))),
            "续接不必再发明 SessionId 事件：这个 id 是调用方传进来的"
        );
    }

    /// 续接请求了 `history: "inline"`，对端可以用 `item/*` 把前几轮回放一遍。
    /// 那些帧必须在 `turn/start` 之前被丢弃，否则这一轮的正文会以历史开头。
    #[tokio::test]
    async fn history_replay_before_turn_start_is_not_this_turns_text() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/resume");
            assert_eq!(frame["params"]["history"], "inline");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-9" } },
            }))
            .await;

            // resume 应答之后、turn/start 之前：回放前几轮。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": { "itemId": "old-1", "kind": "agentMessage" } },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/delta",
                "params": { "itemId": "old-1", "field": "text", "delta": "上一轮" },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "old-1", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "上一轮全文",
                }},
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/setApprovalMode");
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;

            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": { "itemId": "new-1", "kind": "agentMessage" } },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/delta",
                "params": { "itemId": "new-1", "field": "text", "delta": "这一轮正文" },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "new-1", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "这一轮正文",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(32);
        let output = MuseClient::new()
            .drive(wire, request("接着说", Some("s-9")), tx)
            .await
            .expect("假对端不该让适配器报错");
        peer_task.await.expect("假对端任务失败");

        let events = drain(rx);
        assert_eq!(
            text_of(&events),
            "这一轮正文",
            "回放的 item/* 不能进这一轮的正文流: {events:?}"
        );
        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert_eq!(output.session_id.as_deref(), Some("s-9"));
    }

    /// 回放拦不住的后果不是"多显示几行"，是把空回复伪装成成功：
    /// `output()` 会退到 `streamed_text` 兜底，历史正文一进来，这一轮就算"有正文"了。
    #[tokio::test]
    async fn history_replay_does_not_rescue_a_turn_without_final_text() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/resume");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-9" } },
            }))
            .await;
            // 回放里带着一段完整的旧正文。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "old-1", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "上一轮全文",
                }},
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/setApprovalMode");
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;
            // 本轮没有任何 agentMessage，直接收口。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(32);
        let output = MuseClient::new()
            .drive(wire, request("接着说", Some("s-9")), tx)
            .await
            .expect("假对端不该让适配器报错");
        peer_task.await.expect("假对端任务失败");

        assert!(
            matches!(&output.stop_reason, ExternalStopReason::Failed(message) if message.contains("最终正文")),
            "没有本轮正文就该报失败，回放的历史不能拿来顶: {:?}",
            output.stop_reason
        );
        assert!(text_of(&drain(rx)).is_empty(), "回放不该产出任何正文增量");
    }

    /// 追加参数只有一条入口，且必须过被挡表。
    ///
    /// `MuseClient::args` 是私有的，所以"直接赋值 args"这条路在编译期就不存在；
    /// 这条用例锁的是唯一入口本身仍然过滤。
    #[test]
    fn extra_args_reach_the_command_line_only_through_the_filter() {
        let client = MuseClient::new().with_extra_args(vec![
            "--disable-sandbox".to_string(),
            "serve".to_string(),
            "exec".to_string(),
            "--model=x".to_string(),
        ]);
        assert_eq!(
            client.args,
            vec![
                "serve".to_string(),
                "--trust-workspace".to_string(),
                "--model=x".to_string(),
            ],
            "构造自带的 serve/--trust-workspace 保留，用户追加的被挡 token 剔除"
        );
    }

    /// 续接被拒：失败，且不发 turn/start。
    #[tokio::test]
    async fn resume_rejection_fails_without_starting_a_turn() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/resume");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "error": {
                    "code": -32001,
                    "message": "session not found",
                    "data": { "kind": "notFound" },
                },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("接着", Some("s-missing")), tx)
            .await
            .expect("对端拒绝不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(
                    message.contains("s-missing"),
                    "终局原因要点名是哪个会话: {message}"
                );
                assert!(
                    message.contains("session not found"),
                    "原样带上对端的错误文案: {message}"
                );
            }
            other => panic!("续接被拒必须是失败终局: {other:?}"),
        }
        assert_eq!(output.session_id.as_deref(), Some("s-missing"));
    }

    /// 进程在终局之前退出：失败，原因说清是提前结束。
    #[tokio::test]
    async fn host_exit_before_the_terminal_fails_the_turn() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-3" } },
            }))
            .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;
            // turn/start 答应了，但进程随即死掉：一个 turn/completed 都没有。
            drop(peer);
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("对端提前退出不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("退出"), "要说清是提前退出: {message}");
            }
            other => panic!("提前退出必须是失败终局: {other:?}"),
        }
    }

    /// 对端在终局之前关掉会话：失败。
    #[tokio::test]
    async fn session_closed_before_the_terminal_fails_the_turn() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-4" } },
            }))
            .await;
            let frame = peer.recv().await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "session/closed",
                "params": { "sessionId": "s-4" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("对端关会话不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(
                    message.contains("关掉了会话"),
                    "要说清是会话被关: {message}"
                );
            }
            other => panic!("会话提前关闭必须是失败终局: {other:?}"),
        }
    }

    /// 取消：先发 `turn/cancel` 请对端收尾；对端一收口就按终局交，不等满宽限。
    #[tokio::test]
    async fn cancel_asks_the_host_to_stop_then_folds_the_cancelled_terminal() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-5").await;
            // 一条会变成事件的通知：客户端把它折出来，说明它已经过了 turn/start 的应答、
            // 正在等收口。用它对齐「什么时候可以取消」，不靠 sleep 猜时序。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": {
                    "itemId": "marker", "kind": "toolCall", "tool": "shell", "callId": "call-0",
                }},
            }))
            .await;

            let cancel = peer.recv().await;
            assert_eq!(cancel["method"], "turn/cancel");
            assert_eq!(cancel["params"]["sessionId"], "s-5");
            assert!(
                is_uuid_v7(cancel["params"]["commandId"].as_str().unwrap_or_default()),
                "commandId 必须是 UUIDv7: {cancel}"
            );
            // 应答只表示「收到了」；这一轮结束要等 cancelled 终局。
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": cancel["id"],
                "result": { "cancelled": true },
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "sessionId": "s-5", "terminal": "cancelled" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, mut rx) = mpsc::channel(8);
        let cancel = CancellationToken::new();
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            cancel: cancel.clone(),
            ..request("停一下", None)
        };
        let trigger = cancel.clone();
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if matches!(event, ExternalStreamEvent::ToolCall { .. }) {
                    trigger.cancel();
                    return;
                }
            }
        });

        let started = Instant::now();
        // 宽限给到 30s：对端在宽限内收了口，就该立刻返回，等满就是错。
        let output = MuseClient::new()
            .with_cancel_grace(Duration::from_secs(30))
            .drive(wire, req, tx)
            .await
            .expect("取消不是适配器错误");
        let elapsed = started.elapsed();
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Cancelled);
        assert_eq!(output.session_id.as_deref(), Some("s-5"));
        assert!(
            elapsed < Duration::from_secs(5),
            "对端在宽限内收了口，不该等满宽限，实际 {elapsed:?}"
        );
    }

    /// 取消：对端不理 `turn/cancel` 时，宽限到点必须杀树收手。
    #[tokio::test]
    async fn cancel_kills_the_tree_when_the_host_does_not_settle() {
        let (wire, mut peer, killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-5").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/started",
                "params": { "item": {
                    "itemId": "marker", "kind": "toolCall", "tool": "shell", "callId": "call-0",
                }},
            }))
            .await;
            // 收到了 turn/cancel 却一直不收口：让宽限走到头。
            assert_eq!(peer.recv().await["method"], "turn/cancel");
            tokio::time::sleep(Duration::from_millis(900)).await;
        });

        let (tx, mut rx) = mpsc::channel(8);
        let cancel = CancellationToken::new();
        let req = ExternalTurnRequest {
            mcp_servers: Vec::new(),
            cancel: cancel.clone(),
            ..request("停一下", None)
        };
        let trigger = cancel.clone();
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if matches!(event, ExternalStreamEvent::ToolCall { .. }) {
                    trigger.cancel();
                    return;
                }
            }
        });

        let grace = Duration::from_millis(120);
        let started = Instant::now();
        let output = MuseClient::new()
            .with_cancel_grace(grace)
            .drive(wire, req, tx)
            .await
            .expect("取消不是适配器错误");
        let elapsed = started.elapsed();
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Cancelled);
        assert!(elapsed >= grace, "宽限没走完就返回了，实际 {elapsed:?}");
        assert!(
            elapsed < Duration::from_millis(900),
            "宽限到点后应该立刻收手，实际 {elapsed:?}"
        );
        assert!(killed.load(Ordering::SeqCst), "宽限到点必须杀树");
    }

    /// 失败终局：`error.kind` 与 `message` 都要落到原因里。
    #[tokio::test]
    async fn failed_turn_reports_kind_and_message() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-6").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": {
                    "terminal": "failed",
                    "reason": "tool crashed",
                    "error": { "kind": "toolFailed", "message": "boom", "retryable": true },
                },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("对端报失败不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("toolFailed"), "带上 error.kind: {message}");
                assert!(message.contains("boom"), "带上 error.message: {message}");
                assert!(
                    message.contains("可以重试"),
                    "带上 error.retryable: {message}"
                );
            }
            other => panic!("failed 终局必须是失败: {other:?}"),
        }
    }

    /// `turn/unqueued` 是排队轮次的终局：只等 `turn/completed` 会永远挂住。
    #[tokio::test]
    async fn turn_unqueued_is_a_terminal_so_the_wait_cannot_hang() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-12").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/unqueued",
                "params": { "sessionId": "s-12", "reason": "superseded" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("撤回排队不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("turn/unqueued"), "说清是被撤回: {message}");
            }
            other => panic!("排队被撤回必须是失败: {other:?}"),
        }
    }

    /// 认不出的终局状态：失败，并原样带上那个状态。
    #[tokio::test]
    async fn unrecognised_terminal_state_is_a_failure() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-7").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "weird" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("认不出的终局不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("weird"), "原样带上那个状态: {message}");
            }
            other => panic!("认不出的终局必须是失败: {other:?}"),
        }
    }

    /// 完成了却一个字都没有：失败，而不是一条空回复的成功。
    #[tokio::test]
    async fn completed_turn_without_text_is_a_failure() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-8").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "m", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "   ",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, _rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("空正文不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        match output.stop_reason {
            ExternalStopReason::Failed(message) => {
                assert!(message.contains("最终正文"), "要说清是没正文: {message}");
            }
            other => panic!("空正文必须是失败: {other:?}"),
        }
    }

    /// 对端的反向请求必须当场应答：不应答会把这一轮挂住。
    #[tokio::test]
    async fn server_request_is_answered_so_the_turn_cannot_hang() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            in_process_peer(&mut peer, "s-10").await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": "req-7",
                "method": "approval/request",
                "params": { "sessionId": "s-10" },
            }))
            .await;
            let answer = peer.recv().await;
            assert_eq!(answer["id"], "req-7", "应答要带回对端的 id");
            assert_eq!(answer["result"], json!({}), "按 allowAll 回空结果");
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "m", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "答完了",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "turn/completed",
                "params": { "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("反向请求不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert_eq!(text_of(&drain(rx)), "答完了");
    }

    /// `turn/start` 的应答若直接带终局，就当场认下，不去等不会再来的通知。
    #[tokio::test]
    async fn turn_start_answer_can_carry_the_terminal() {
        let (wire, mut peer, _killed) = pair();
        let peer_task = tokio::spawn(async move {
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialize");
            peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
                .await;
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "initialized");
            let frame = peer.recv().await;
            assert_eq!(frame["method"], "session/start");
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "session": { "sessionId": "s-11" } },
            }))
            .await;

            let frame = peer.recv().await;
            assert_eq!(frame["method"], "turn/start");
            // 正文先到，终局塞在应答里：没有 turn/completed 通知。
            peer.send(json!({
                "jsonrpc": "2.0",
                "method": "item/completed",
                "params": { "item": {
                    "itemId": "m", "kind": "agentMessage",
                    "messagePhase": "finalAnswer", "text": "一句话就完了",
                }},
            }))
            .await;
            peer.send(json!({
                "jsonrpc": "2.0",
                "id": frame["id"],
                "result": { "startedNewTurn": true, "terminal": "completed" },
            }))
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        });

        let (tx, rx) = mpsc::channel(8);
        let output = MuseClient::new()
            .drive(wire, request("干活", None), tx)
            .await
            .expect("应答里带终局不是适配器错误");
        peer_task.await.expect("假对端任务失败");

        assert_eq!(output.stop_reason, ExternalStopReason::Completed);
        assert_eq!(text_of(&drain(rx)), "一句话就完了");
    }

    /// 走到 `turn/start` 应答为止的假对端：握手 + 建会话 + 接受提交。
    async fn in_process_peer(peer: &mut FakePeer, session_id: &str) {
        let frame = peer.recv().await;
        assert_eq!(frame["method"], "initialize");
        peer.send(json!({ "jsonrpc": "2.0", "id": frame["id"], "result": {} }))
            .await;
        let frame = peer.recv().await;
        assert_eq!(frame["method"], "initialized");
        let frame = peer.recv().await;
        assert_eq!(frame["method"], "session/start");
        peer.send(json!({
            "jsonrpc": "2.0",
            "id": frame["id"],
            "result": { "session": { "sessionId": session_id } },
        }))
        .await;
        let frame = peer.recv().await;
        assert_eq!(frame["method"], "turn/start");
        peer.send(json!({
            "jsonrpc": "2.0",
            "id": frame["id"],
            "result": { "startedNewTurn": true },
        }))
        .await;
    }
}
