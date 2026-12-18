# AGENTS.md

面向本仓库 AI 协作者的工程契约。分四部分：**前提**、**事实**、**规范**、**流程**。

## 0. 前提

**这是纯 AI 维护项目，一切设计优先降低 AI 的检索、编译与验证成本。**

1. **自动检查是 AI 的反馈回路，不是监督。** 能写进类型系统、守卫测试或 CI 的规则，不靠文档口头约束。
2. **条款必须可判定。** 写成能数、能查、能 grep 的条件；无法判定的形容词一律不写。
3. **每条只说一件事，附带简短理由。** 理由用于边界类推，不超过两句话。

---

## 领域术语表（禁止按字面意思理解）

完整术语、定义与代码出处见 [docs/glossary.md](docs/glossary.md)。

理解错这些词，后面的条款会全部按错的方向执行。

- **调度（dispatch）**：一次完整的「准备上下文 → 请求模型 → 执行工具 → 收口」轮次。
- **队列（`queue_mode = Normal`）**：等当前调度完整收口后，再消费下一批消息。
- **引导（`queue_mode = Guided`）**：当前调度任一工具执行完毕即允许中断当前轮次，插入引导消息并重开新轮次。引导消息是正式会话消息（`ChatPendingEvent` 入队、落盘进历史）；「系统引导消息入队」固定为 `source = System` + `queue_mode = Guided` + `activate_assistant = true`。
- **调度失败队列处理**：本轮失败（`batch_outcome = Err`）时，当前会话未认领的 `source = User` 事件自动转挂起（`held = true`，不自动起轮），其它来源不挂起并照原队列语义继续调度，系统引导仍按引导插入并重开轮次。
- **主助理**：会话前台唯一执行者，同一会话任意时刻最多 1 个前台轮次。
- **委托（delegate）**：独立委托会话中执行的子任务，默认将 `delegate_result` 回写根会话。
- **待回应片段（巡检批）**：同一实体在不同角色视角下的命名——秘书巡检视角称「巡检批」，主/专家会话视角称「待回应片段」。指巡检判定需要回应时从秘书子会话游标之后截取并一次性搬运到主/专家会话的非助手消息片段（单批上限 **50 条 / 10 KiB**，超限保留最新尾部；落盘后成为引导消息）。巡检读取但未投放的区间仅称「未巡检流水」。
- **会话运行时槽（`ConversationRuntimeSlot`）**：会话级纯内存账本，不落盘，重启清空。
- **工具会话键（`chat_session_key` / `tool_session_id` / 工具层的 `session_id`）**：`agent_id::conversation_id`，远端回复委托还会多出第三段 `remote_reply_delegate:xxx`。它不等于 `conversation_id`；需要会话 id 时用 `delegate_session_conversation_id()` 解析，禁止把复合键直接当会话 id 传递。
- **概览项（overview item）**：未归档会话列表行；会话级内存态字段统一随概览项下发前端，禁止另建推送通道。

# 一、事实

## 项目概述

PAI 是 Windows 优先的桌面 AI 助手（全局热键呼出/隐藏，常驻系统托盘），技术栈为 **Tauri 2 (Rust) + Vue 3 (TypeScript) + Vite + DaisyUI + pnpm**。

- **多窗口**：`main`（配置，900×900）、`chat`（对话，618×1000）、`archives`（归档，900×900），`App.vue` 按窗口 label 切换视图。
- **发布产物**：Windows（NSIS 安装版 + zip/`PORTABLE` 便携版，仅此两类支持应用内自动更新）、Linux（`.deb` / `AppImage`）、macOS（Universal DMG）。
- **静态守卫现状**：`.github/workflows/static-guards.yml` 当前跑七个 job——`write_app_data` 调用点、`utils/common/helpers` 目录、`pub mod` 落地文件、窗口事件受众表、命令层浏览器拉起入口（禁止 `ensure_running`）、主线程阻塞 IO，以及前端 `streaming-parse-complexity.spec.ts`；尚未接入全量 clippy/test 门禁。

## 构建与验证命令

所有命令的 `workdir` 固定为**仓库根目录**，Rust 验证统一指定 `CARGO_TARGET_DIR=src-tauri/target-tests`（避免与 dev 构建互相覆盖缓存）。

```bash
# 开发
pnpm tauri dev                                      # 前后端联调（前端端口 1420）
pnpm dev                                            # 仅前端

# 检查与测试
pnpm typecheck                                      # 前端类型检查
CARGO_TARGET_DIR=src-tauri/target-tests cargo check --manifest-path src-tauri/Cargo.toml
CARGO_TARGET_DIR=src-tauri/target-tests cargo check --manifest-path src-tauri/Cargo.toml --tests
pnpm test                                           # 前端 vitest
CARGO_TARGET_DIR=src-tauri/target-tests cargo nextest run --manifest-path src-tauri/Cargo.toml <单测名或过滤词>
# nextest 不运行 doctest，需跑 doctest 时仍用 cargo test --doc
pnpm smoke                                          # Windows 集成冒烟测试（PowerShell）

# 缓存清理（禁止手删 target-* 目录）
cargo-reclaim src-tauri --all --yes                 # 裁剪冷缓存，保留热缓存
pnpm clean:cargo-cache                              # 仅清 incremental
pnpm clean:cargo-cache:all                          # 全清

# 构建与扩展打包
pnpm build                                          # 前端生产构建（产出到根 dist/）
pnpm tauri build                                    # 桌面端完整打包
pnpm tauri:build:macos                              # macOS Universal DMG
pnpm package:vscode-sidebar                         # 同步 dist/ 并打包 .vsix
pnpm publish:vscode-sidebar
```

## 架构概览

**前后端通信**：请求走 Vue → `invokeTauri()` → Tauri `invoke()` → Rust `#[tauri::command]` → `Result`；流式输出走 `tauri::Channel<T>` 推送 delta 事件。

**Rust 后端（存量单编译单元）**：`src-tauri/src/main.rs` 通过 `include!()` 拼接存量模块，新增独立功能域禁止继续走 `include!()`。LLM 运行时在 `features/chat/model_runtime/`，基于 `rust-genai`（fork），非 `rig-core`。

| 功能域 | 路径 | 职责 |
|---|---|---|
| core | `features/core/` | 数据模型、时间口径、`RequestFormat` 定义 |
| config / state | `features/config/`、`features/state/` | 配置读写、目录布局、`state/state.sqlite` |
| chat | `features/chat/` | 会话、消息存储、调度、`rust-genai` 运行时 |
| remote_im | `features/remote_im/` | 微信 / 飞书 / 钉钉 / OneBot / QQ 官方 |
| system | `features/system/` | 窗口、托盘、工具、更新、Tauri 命令 |
| memory | `features/memory/` | 记忆库、匹配、深度回忆、embedding |
| capability | `features/{mcp,skill,catalog,goal,task,delegate}.rs` | MCP、Skill、目录、目标、任务、委托 |
| image | `features/image_generation.rs` | 图像生成 |

**Vue 前端（Composable 驱动）**：无 Vuex/Pinia，状态由 Composition API reactive refs 管理；组件只负责视图绑定，逻辑下沉到 `src/features/{shell,chat,config,sidebar,archive,memory,file-reader,shared}/` 下的 composables。

**VS Code 侧边栏扩展**：多入口源码为 `src/entries/sidebar.html`；`src/features/sidebar/extension/` 为扩展壳，打包 `.vsix` 仅收录扩展目录下的 `dist/**`（必须通过 `pnpm package:vscode-sidebar` 同步根 `dist/`）。

**支持协议**：定义在 `features/core/domain/types_foundation.rs` 的 `RequestFormat`（含 `openai`、`openai_responses`、`anthropic`、`gemini`、`deepseek`、`moonshot`、`mimo`、`ollama`、`openai_stt`、`mimo_asr`、`openai_tts`、`openai_embedding`、`gemini_embedding`、`openai_rerank`）。

## 数据持久化

**路径解析**：标准安装取 `ProjectDirs::from("ai", "easycall", "p-ai").config_dir()`；若可执行文件同级存在 `PORTABLE` 文件，则 `config_dir = <exe_dir>/data/config/`。业务数据根 `app_root` 由 `app_root_from_data_path(config_dir/config_mark)` 反推（父目录名为 `config` 则取上一级，否则取父目录本身；`config_mark` 仅作路径参数，不落盘）。

**目录布局**：完整 Schema 以 `docs/data-schema-v2.md` 为准。核心落点：`config/app_config.json`、`config/{providers,remote_contacts,agents}/`、`state/state.sqlite`、`chat/{chat_metadata.sqlite,conversations/<id>/}`、`memory/memory_store.db`、`task/task_store.db`、`delegate/delegate_store.db`；注意 `config/llm-workspace/` 绑定 `config_dir`，而 `llm-workspace/downloads/` 相对 `app_root`。

---

# 二、规范

## Rust 架构与边界

**R1. 新增独立功能域必须建为独立 crate（workspace member），禁止用 `include!()` 或新模块并入 `main.rs` 编译单元。**
理由：`main.rs` 单编译单元每膨胀一分，所有增量修改都要重编全量后端。

**R2. 单个编译单元的拆分判据是「完成一次典型修改需要同时打开的文件数 ≤ 2」，超过即按职责拆分；3,000 行只是参考上限，不是及格线。依赖必须单向，底层 stable crate 不得依赖上层易变 crate。**
理由：行数阈值会让线以下的文件成为免检区；真正决定 AI 成本的是改一件事要读几个文件。

**R3. 跨编译单元仅通过显式公开函数/Trait 交互，禁止借道全局静态状态传参；进程级状态（配置、连接池、运行时槽）只允许由声明它的单元写入。**
理由：隐式全局读写会破坏编译期依赖图并引发并发竞态。

**R4. 文件路径必须体现「域/层」归属，禁止新建 `utils`、`misc`、`common`、`helpers` 文件或目录。**
理由：文件路径是检索阶段唯一不读正文即可判断归属的信号。

**R5. 新增第三方依赖前必须在提交说明或注释写明「标准库/现有依赖为何无法覆盖」；禁止引入功能等价的重复 crate。**
理由：减少编译时间与供应链升级成本。

## Rust 接口与数据类型

**R13. 对外接口禁止用 `bool` 参数或字符串字面量表达两种以上互斥状态；状态机取值、模式选择、协议分支必须用枚举，新增分支由 `match` 强制覆盖。**
理由：`bool` 与字符串在编译期没有取值域，漏分支和拼错只会在运行时暴露。

**R14. 配置、状态这类会被持续加字段的结构体必须实现 `Default`，且 `Default` 取值与该结构的 serde 缺省值一致；所有构造（生产默认值与测试）一律用结构体更新语法 `Foo { 只写要覆盖的字段, ..Default::default() }` 收尾，禁止逐字段全量字面量。新增字段只允许改结构体定义与它的 `Default`，不得牵动任何构造点或测试。**
理由：全量字段字面量会把「加一个开关」放大成几十个文件的补丁，并逼着每个测试重复七十行状态字段；Default 收尾后新增字段对既有构造点零影响。

## Rust 错误处理与并发

**R6. 对外边界（Tauri Command / 跨 crate 接口）必须返回结构化错误枚举（按调用方动作分类：可重试 / 需提示用户 / 内部缺陷），新增接口禁止用 String 承载错误，且错误判据必须由字段携带、禁止上层解析错误文本。**
理由：文案会变，调用方需要靠类型字段做重试或 UI 提示决策，面向用户的错误文案统一在展示层映射。

**R7. 同一错误条件只在流程中第一个遇到的边界节点校验并处理一次；下游信任类型契约，不重复校验、不写重复断言与重复测试。**
理由：多层兜底会把判定逻辑分散到所有调用点并成倍放大测试维护成本。

**R8. 非致命失败（单条记录/单个候选失败）记录日志后跳过继续；仅当整轮调度或当前请求无法继续时才向上返回致命 `Err`。**
理由：局部可恢复异常不应放大为整轮任务中断。

**R9. 业务代码禁止 `unwrap()`；无法避免 panic 时必须用 `expect("说明为何此前提必然成立")`，断言失败信息同理；临时屏蔽 lint 必须用 `#[expect(..., reason = "...")]` 代替 `#[allow]`。**
理由：崩溃日志与抑制标记必须自带上下文，且在条件消失时能自动暴露死抑制。

**R10. 函数体重复出现第 3 次（或单段 >10 行重复出现第 2 次）必须抽取；死代码直接删除，禁止用 `#[allow(dead_code)]` 保留。**
理由：防止复制粘贴导致修复遗漏，避免死代码拖慢编译。

**R11. 主线程只做事件循环、UI 状态更新与 worker 投递；所有计算、SQLite、文件 IO、网络请求及异步上下文中的阻塞操作，必须交由异步运行时或专用 `spawn_blocking` 线程池（并注明阻塞原因），并发外部调用必须使用 `Semaphore` 等机制设定明确上限。**
理由：防止主线程或 Tokio worker 饥饿导致界面假死，防止无界并发打满连接与内存。

**R12. 深度由外部数据决定的遍历禁止使用递归，必须改用显式栈/队列（或强制硬编码深度上限并在超限时返回 `Err`）。**
理由：深层嵌套输入会直接触发不可捕获的栈溢出崩溃。

## 前端与消息读取

**F1. 流式 Markdown 只允许向 `AppMarkdownRenderer` 传入原始文本字符串，由其内部 `IncrementalMarkdownBlockParser` 增量解析，禁止在外部预解析 `blocks` 数组传入（受 `streaming-parse-complexity.spec.ts` 守卫）。**
理由：外部传入预解析块会导致每帧全量重建 VNode/DOM，复杂度退化为 O(N²)。

**F2. 滚动容器统一使用 `OverlayScrollArea`（`src/features/shared/components/OverlayScrollArea.vue`），禁止裸挂 `FloatingScrollbar` 或直接写 `overflow-y-auto`（textarea 及聊天主区/代码区虚拟列表除外）。**
理由：保持跨平台滚动条交互与 thumb 同步逻辑单一收敛。

**F3. 宿主差异（Desktop App / Web / VS Code 侧边栏）只能收敛在 `tauri-api` 适配层与样式/能力显隐中，禁止复制运行时状态机，禁止以「Web 端不支持」为由裁剪功能。**
理由：Web/VS Code 侧边栏是完整产品本体，运行时语义必须单源维护。

**F4. 子组件渲染闭包禁止直接读取父组件响应式状态，所有依赖必须通过自身 props 显式传入；传给列表子组件的回调与对象 props 必须使用具名函数或模块级冻结常量（禁止模板内联箭头函数或字面量 `{}`/`[]`）。**
理由：防止响应式依赖穿透与引用抖动导致百级列表全量重渲染。

**F5. 配置页必须维持「脏状态检测 → 手动点击保存 → 立即回写状态」，禁止引入自动保存 watch；互斥或联动字段用单一控件 + encode/decode 映射。**
理由：避免半成品配置写入磁盘并消除非法状态组合。

**F6. 新组件一律 `Pai` 前缀的 PascalCase 文件名（`PaiDropdown.vue`），并统一按三层写：交互行为取 `reka-ui` 无头组件、视觉用 DaisyUI 类、宿主与主题差异只在组件内部的覆盖层收口。禁止在新组件里手写已有的无头行为（焦点陷阱、键盘导航、弹层定位、选中态管理）。**
理由：行为与视觉分离后，改皮肤不动行为、换行为不动皮肤；手写第二份无头逻辑必然在焦点与键盘上分叉。

**F7. 存量组件冻结：不因命名规范或组件库迁移批量改名、批量重写。只有当某个组件本身要被改动时，才顺手迁到 `Pai` 前缀与 F6 的分层，一次只动一个。**
理由：批量改名让 blame 与历史全部失效，且改动面大到无法逐条验证。

**F8. `reka-ui` 只用于新组件与确实需要无头行为的场景；DaisyUI 已能覆盖的纯样式需求继续直接用 DaisyUI，禁止为同一个交互同时引入两套实现。**
理由：两套实现会在焦点、键盘与无障碍行为上慢慢分叉，最后没人说得清哪套是真的。

**M1. 禁止整读 `Conversation.messages` 或调用 `state_read_conversation_cached`；必须按场景选用最小读取接口（列表用 metadata、最新消息用 recent page、单条用 by id、上下文用 before/after anchor、正文用 block page），新增/修改后须反向检查调用链未引入整读。**
理由：整读内存与耗时随会话长度线性恶化；仅当功能在数学/逻辑上必须依赖全量历史时才可豁免，且须在注释写明原因。

## 验证与日志

**T1. 开发阶段先运行 `cargo check --tests`；只有确实需要执行测试时，才运行 `cargo nextest run` 并只传一个过滤名（nextest 不运行 doctest，`--doc` 仍用 `cargo test`）；仅在最终提交前执行全量 typecheck / `cargo check` / 相关测试，存在失败禁止提交。**
理由：控制单轮迭代反馈耗时，同时保证主干零破损。

**T2. 禁止在代码、配置、测试、日志中硬编码本机绝对路径（如 `C:\...`、`/Users/...`），统一使用相对仓库根路径或运行时推导路径；不默认执行全仓 `cargo fmt`。**
理由：保证跨机器可复现性并避免污染 Git diff。

**L1. 日志统一使用 `runtime_log_{error,warn,info,debug}`（禁止用 `eprintln!` 打非 info 日志，因其在 `main.rs` 被重定义为 info），默认全中文文案（仅保留配置键/集合名/异常类型等必要英文）。**
理由：保证日志级别路由准确且排查检索口径一致。

**L2. 日志字段与前缀规范**：状态词统一用「开始 / 完成 / 跳过 / 失败」；必须包含任务名、触发条件、关键计数、耗时(ms)及异常详情（`{:?}` / `message+stack`）；高频循环仅在循环外打聚合摘要；任务日志统一带 `[睡眠维护]`、`[睡眠]`、`[简单记忆回灌]` 前缀。
理由：结构化可 grep，防止高频循环刷爆日志文件。

---

## 守卫与文档

**G1. 只有会直接造成数据损坏、用户可见故障或界面卡死的规范才配设 CI 守卫（单测 / 静态检查脚本 / CI job），失败输出要指名它防的是哪次退化。形态偏好类规则（命名、错误类型、模块接法）写在本文件里由 review 把关，禁止再设「只许减不许增」的存量清单。**
理由：清单把每一次正常推进都换成一次人肉登记，却从未拦住过任何事故；报错回路要留给真会造成损失的那几条。

**D1. 同一事实只允许一处权威来源。代码与文档冲突时以代码为准，并当场把该文档标注为过期（`> 已过期：见 <新位置>`）或删除；禁止两处并行维护同一规则清单。**
理由：旧规范被当真用了半年才发现已废，代价是整条链路返工。

# 三、流程

## Git 提交

- 格式：`type(scope): 简要中文描述`（type 限 `feat` / `fix` / `perf` / `refactor` / `docs` / `chore`）。
- 涉及模块拆合、字段增删、状态流转方向变化时，正文必须写明「从 X 变成 Y」。
- `fix` 提交正文必须注明修复的具体行为及引入该缺陷的 commit 短哈希或标题。
- 开发期不手动维护 changelog，变更以 commit 为准。

## 版本号与发布

- 升级版本必须同步修改 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`，并仅更新 `src-tauri/Cargo.lock` 中 `easy-call-ai` 条目（禁止顺带升级第三方依赖）；随后清理一次 Cargo 缓存，新增 `docs/changelog/releases/vX.Y.Z.md` 后运行 `pnpm changelog:build`。
- 未升级版本号时禁止运行 `pnpm changelog:build`，禁止向已发布版本文件追加内容。
- Release Note 面向终端用户编写，仅描述用户可感知的行为变化，不搬运底层重构 commit；`tauri.conf.json` 中的 `plugins.updater.pubkey` 仅为占位符，由构建环境变量 `TAURI_UPDATER_PUBLIC_KEY` 覆盖。
