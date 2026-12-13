//! Meta Muse Code 适配器（独立 crate）。
//!
//! 只做协议翻译：把一条 prompt 交给 `muse serve`，把它的 MSP（Muse Session
//! Protocol，JSON-RPC 2.0 over stdio）帧翻成 `external_agent_core::ExternalStreamEvent`，把收口判成
//! `external_agent_core::ExternalStopReason`。进程的一切归 `external-agent-process`，帧骨架归
//! `external-agent-core`，公共类型归 `external-agent-core`。
//!
//! 协议事实、方法序列、item 折叠规则、审批模式的声明方式，全部写在 [`muse`] 的
//! 模块文档里（那是照着 multica 的 `server/pkg/agent/muse.go` 读出来的行为与边界）。
//!
//! 不提供会话清理：`delete_session` 固定返回 `Ok(false)`，PAI 只清自己这侧的绑定。
//!
//! # 对公共骨架的接口要求
//!
//! 下面是本 crate **真实调用**的东西，逐条核对过。骨架满足不了的已标注，并按现有
//! 公开面写了个最小绕法（没有另写一套收发）；骨架补齐后那两处可以整块删掉。
//!
//! ## `external-agent-core::jsonrpc`
//!
//! 1. `JsonRpcConnection::new(wire, handler, cancel, grace)`、`call` / `request` /
//!    `consume` / `session_id` / `finish`、公开字段 `wire` / `handler` / `cancel`：够用。
//! 2. `JsonRpcHandler::{answer_frame, on_notification, cancel_frame, session_id}`：
//!    MSP 的 `item/*`、`turn/completed`、`session/closed` 全是通知，正好落在
//!    `on_notification` 上；反向请求在 `answer_frame` 里回空结果。够用。
//! 3. **缺：没有 pending 请求时等下一帧的公开入口。** `next_step` 是私有件。
//!    MSP 的 `turn/start` 立即返回，`turn/completed` 与 `item/*` 都是**没有对应请求**
//!    的通知，所以适配器必须能自己等帧。现在的绕法是用骨架已公开的
//!    `wire.recv()` + `cancel.cancelled()` 组一个 [`muse`] 内部的选等，再喂给公开的
//!    `consume(line, None)`——帧的解析、通知分发、反向请求应答仍然全在骨架里。
//!    建议补 `pub async fn next_event(&mut self) -> Result<JsonRpcEvent, JsonRpcFault>`
//!    （通知 / 反向请求 / EOF / Cancelled），任何「提交即返回、靠通知收口」的协议
//!    都能省掉这一层手搓。
//! 4. **缺：`notify`。** MSP 握手第二步 `initialized` 是通知不是请求，写成请求会等
//!    一个永不到来的应答。现在直接 `conn.wire.send()` 写这一帧。
//! 5. **缺：错误的机器可读分类。** `consume` 把 `error` 压成一句话，`error.data.kind`
//!    丢了。MSP 靠 `data.kind`（`notFound` / `sessionNotFound` …）区分「会话真的没了」与
//!    「传输抖动」：前者只能新开会话，后者可以重试同一会话。丢掉之后本适配器只能把
//!    两种可能都写进终局原因（见 [`muse::MuseClient`] 文档的「已知限制」）。
//!    建议 `JsonRpcFault::Failed` 带 `kind: Option<String>` 或整段 `data`。
//! 6. `cancel_frame()` 返回 `Some(帧)` 后再进宽限、到点杀树：正是 MSP 需要的形状
//!    （先 `turn/cancel`、等对端折叠出 `cancelled` 终局、等不到才杀）。会话还没建起来时
//!    本适配器返回 `None`，骨架直接杀树——「`None` 就是不请对端收尾」这条语义必须保留。
//! 7. **不足（宽限那一半）：`abort` 的宽限循环只认「应答到了」才提前收手，不认「终局已经
//!    被折叠」。** 取消发生在等某个请求的应答期间时（例如 `session/resume` 卡住），即使
//!    `turn/completed` 已经分发进 handler，骨架也会等满宽限再杀——白白多等 2s。
//!    建议宽限循环每轮也问一句 handler（或让 handler 返回「这一轮已经收口」），
//!    本适配器自己的 `cancel_turn` 就是这么做的。
//!
//! ## `external-agent-process`
//!
//! 1. `ProcessSpec { program, args, env, cwd }`、`RunningProcess::spawn`：够用。
//! 2. `ProcessWire { process }`（实现 `JsonRpcWire`）：够用，用结构体字面量构造。
//! 3. `kill_tree()` 幂等、`Drop` 兜杀：够用。
//!
//! # 一次 run_turn 的形状
//!
//! ```text
//! 起进程 → initialize → initialized（通知）→ session/start 或 session/resume
//!        → turn/start（立即返回）→ 读通知直到 turn/completed → 杀进程树
//! ```

pub mod muse;

pub use muse::MuseClient;
