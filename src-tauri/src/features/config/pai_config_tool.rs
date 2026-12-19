//! PAI config 工具：配置位置说明书 + 校验器 + 生效开关。
//!
//! 工具面只有三个命令：`help` / `check` / `reload`。改配置的路径统一为
//! 「看地图 → 直接编辑文件 → check → reload」，不再提供逐字段的读写命令。

use std::{cell::RefCell, collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

thread_local! {
    static OUTPUT_BUFFER: RefCell<String> = const { RefCell::new(String::new()) };
}

// ==================== 域内最小结构 ====================
// 本模块是独立编译单元，看不到主程序经 include! 引入的类型，所以每类文件
// 在这里保留一份只够校验用的最小定义。

fn default_true() -> bool {
    true
}

fn default_memory_recall_mode() -> String {
    "auto".to_string()
}

fn default_global_scope() -> String {
    "global".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AgentProfile {
    id: String,
    name: String,
    #[serde(alias = "prompt")]
    system_prompt: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    avatar_path: Option<String>,
    #[serde(default)]
    avatar_updated_at: Option<String>,
    #[serde(default)]
    is_built_in_user: bool,
    #[serde(default)]
    is_built_in_system: bool,
    #[serde(default)]
    is_subagent: bool,
    #[serde(default)]
    private_memory_enabled: bool,
    #[serde(default = "default_memory_recall_mode")]
    memory_recall_mode: String,
    #[serde(default = "default_global_scope")]
    scope: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    resident_skill_names: Vec<String>,
    #[serde(default)]
    optional_skill_names: Vec<String>,
    #[serde(default)]
    api_config_ids: Vec<String>,
    #[serde(default)]
    api_config_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    permission_control: Option<JsonValue>,
    #[serde(default)]
    child_agent_ids: Vec<String>,
    /// 外部智能体。这里只需要能校验形状（`{"backend": 123}` 必须在 check 就报出来），
    /// 语义（空白 backend 归一成内置、未知 backend 保留）在主程序那边做。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external: Option<ExternalAgentSpecFile>,
}

/// `external` 的形状：字段与主程序一致，缺项按空值收（主程序那边会归一成内置智能体）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ExternalAgentSpecFile {
    backend: String,
    program: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    thinking_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ShellWorkspaceConfigFile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AppConfigSnapshot {
    #[serde(default)]
    shell_workspaces: Vec<ShellWorkspaceConfigFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct McpServerEntry {
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Option<Vec<String>>,
    #[serde(default)]
    env: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default, rename = "type")]
    transport_type: Option<String>,
    #[serde(default)]
    transport: Option<String>,
    #[serde(default)]
    headers: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    http_headers: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    env_http_headers: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    bearer_token_env_var: Option<String>,
    #[serde(default)]
    enabled_tools: Option<Vec<String>>,
    #[serde(default)]
    disabled_tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct McpPolicyFile {
    #[serde(default)]
    server_id: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    oauth_capable: bool,
    #[serde(default)]
    tools: Vec<McpToolPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct McpToolPolicy {
    tool_name: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

/// `app_config.json` 的顶层形状探针。
///
/// 顶层字段与 `features/core/domain/types_config.rs` 的 `AppConfig` 一一对应，
/// **减去**已经搬到各自文件的四个集合（apiProviders / imageProviders / searchEngines /
/// remoteImChannels）与派生数据 apiConfigs。标量按真实类型声明，数组只要求「是数组」，
/// 逐元素字段留给应用自己的反序列化，这样 `check` 报出的必填项与类型错误和 `read_config` 一致。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppConfigProbe {
    hotkey: String,
    #[serde(default)]
    ui_language: String,
    #[serde(default)]
    ui_font: String,
    #[serde(default)]
    code_font: String,
    #[serde(default, alias = "uiSizePreset", alias = "ui_size_preset")]
    ui_size_scale: Option<JsonValue>,
    #[serde(default)]
    web_access_port: u16,
    #[serde(default)]
    web_access_enabled: bool,
    #[serde(default)]
    web_access_password: String,
    /// openmcp 外部工具端点开关：真实类型是私有 `OpenMcpConfig`，按对象轻量校验。
    #[serde(default)]
    open_mcp: Option<JsonValue>,
    #[serde(default)]
    github_update_method: String,
    #[serde(default)]
    skipped_github_update_version: String,
    #[serde(default)]
    record_hotkey: String,
    #[serde(default)]
    record_background_wake_enabled: bool,
    #[serde(default)]
    min_record_seconds: u32,
    #[serde(default)]
    max_record_seconds: u32,
    #[serde(default)]
    tool_max_iterations: u32,
    #[serde(default)]
    llm_round_log_capacity: u32,
    #[serde(default)]
    message_notification_enabled: bool,
    #[serde(default)]
    message_notification_sound_enabled: bool,
    #[serde(default)]
    desktop_operation_notice_enabled: bool,
    #[serde(default)]
    desktop_operate_enabled: bool,
    #[serde(default, alias = "chatApiConfigId")]
    expert_api_config_id: String,
    #[serde(default)]
    vision_api_config_id: Option<String>,
    #[serde(default)]
    tool_review_api_config_id: Option<String>,
    #[serde(default)]
    stt_api_config_id: Option<String>,
    #[serde(default)]
    image_generation_model_id: Option<String>,
    #[serde(default)]
    image_to_video_model_id: Option<String>,
    #[serde(default)]
    stt_auto_send: bool,
    #[serde(default)]
    terminal_shell_kind: String,
    #[serde(default)]
    python_executor_path: String,
    /// 自动探测结果（后端维护）：真实类型是私有 `PythonExecutorDetectedConfig`，按对象轻量校验。
    #[serde(default)]
    python_executor_detected: Option<JsonValue>,
    #[serde(default)]
    simple_setup_mode: bool,
    #[serde(default)]
    onboarding_completed_pages: Vec<String>,
    /// 真实类型是 `SearchMode`（内部标记枚举），序列化形态是 `{ "mode": "auto" }`。
    /// 带自定义 serde 的字段不复刻类型，按结构轻量校验，避免与应用侧判定漂移。
    #[serde(default)]
    search_mode: Option<JsonValue>,
    #[serde(default)]
    shell_workspaces: Vec<JsonValue>,
    #[serde(default)]
    provider_non_stream_base_urls: Vec<String>,
}

/// `providers/<供应商id>.json` 的形状探针。
///
/// 一个目录装三种供应商（api / image / search），靠只读字段 `kind` 区分；
/// `models` 是「模型名 → 模型对象」的 map，模型没有 id。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderFileProbe {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    /// 真实类型是 map；这里用 JSON 值接，好把「写成了数组」这种旧形态报清楚。
    #[serde(default)]
    models: Option<JsonValue>,
}

// ==================== 入口与上下文 ====================

#[derive(Debug, Clone)]
pub(crate) struct CliContext {
    config_path: PathBuf,
    data_path: PathBuf,
    workspace_root: PathBuf,
}

impl CliContext {
    fn detect() -> Result<Self, String> {
        if let Some(portable_root) = detect_portable_runtime_root() {
            let config_dir = portable_root.join("config");
            return Ok(Self {
                config_path: config_dir.join("app_config.json"),
                data_path: config_dir.join("config_mark"),
                workspace_root: portable_root.join("llm-workspace"),
            });
        }

        let config_dir = resolve_standard_config_dir()?;
        Ok(Self {
            config_path: config_dir.join("app_config.json"),
            data_path: config_dir.join("config_mark"),
            workspace_root: config_dir.join("llm-workspace"),
        })
    }

    fn app_root(&self) -> PathBuf {
        app_root_from_cli_data_path(&self.data_path)
    }

    fn config_dir(&self) -> PathBuf {
        self.config_path
            .parent()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| self.config_path.clone())
    }

    /// 供应商文件目录：`<供应商id>.json`，`kind` 区分 api / image / search。
    fn providers_dir(&self) -> PathBuf {
        self.config_dir().join("providers")
    }

    /// 远程联系人文件目录：`<渠道id>.json`。
    fn remote_contacts_dir(&self) -> PathBuf {
        self.config_dir().join("remote_contacts")
    }
}

pub fn run_cli(args: &[String]) -> Result<String, String> {
    let ctx = CliContext::detect()?;
    run_with_context(&ctx, args)
}

pub fn run_with_paths(
    config_path: PathBuf,
    data_path: PathBuf,
    workspace_root: PathBuf,
    args: &[String],
) -> Result<String, String> {
    let ctx = CliContext {
        config_path,
        data_path,
        workspace_root,
    };
    run_with_context(&ctx, args)
}

pub fn run_command_with_paths(
    config_path: PathBuf,
    data_path: PathBuf,
    workspace_root: PathBuf,
    command: &str,
) -> Result<String, String> {
    let args = split_command_line(command)?;
    run_with_paths(config_path, data_path, workspace_root, &args)
}

fn run_with_context(ctx: &CliContext, args: &[String]) -> Result<String, String> {
    clear_output_buffer();
    let command = args.first().map(String::as_str).unwrap_or("");
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    match command {
        "" | "help" | "--help" | "-h" => handle_help(ctx, rest)?,
        "check" => handle_check(ctx, rest)?,
        "reload" => handle_reload(ctx, rest)?,
        // 供应商配置命令当前有意不开放，保持原样。
        "provider" => {
            return Err("provider 命令当前未开放，请不要通过 config 工具修改供应商。".to_string())
        }
        other => return Err(removed_command_hint(other).unwrap_or_else(|| unknown_command_hint(other))),
    }
    Ok(take_output_buffer())
}

fn unknown_command_hint(command: &str) -> String {
    format!(
        "未知命令: {command}\n可用命令: help / check / reload。\n先运行 config \"help\" 看目录地图。"
    )
}

/// 已废除的子命令：一律给迁移提示，不静默成功。
fn removed_command_hint(command: &str) -> Option<String> {
    let hint = match command {
        "agent" => {
            "agent 系列命令已废除。人格定义现在直接改文件：\n\
             1. config \"help\" -agent 看 config/agents/<id>.json 的字段清单（外部智能体在 config/external_agents/，形状相同）；\n\
             2. 按字段直接编辑 config/agents/<id>.json，一人格一个文件；\n\
             3. config \"check\" -agent 校验（两个目录都校验），通过后 config \"reload\" 生效。"
        }
        "mcp" => {
            "mcp 系列命令已废除。MCP 服务现在直接改文件：\n\
             1. config \"help\" -mcp 看字段清单；\n\
             2. 服务定义写 llm-workspace/mcp/servers/<id>.json，启停策略写 llm-workspace/mcp/policies/<id>.json；\n\
             3. config \"check\" -mcp 校验，通过后 config \"reload\" 生效。"
        }
        "skill" => {
            "skill 系列命令已废除。技能现在直接改文件：\n\
             1. config \"help\" -skill 看 frontmatter 字段；\n\
             2. 在 llm-workspace/skills/<name>/SKILL.md 里写 frontmatter 与正文；\n\
             3. config \"check\" -skill 校验，通过后 config \"reload\" 生效。"
        }
        "approot" => {
            "approot 命令已废除。\n\
             直接运行 config \"help\"，目录地图里已给出 app_root 与 config_dir 的绝对路径。"
        }
        "store" => {
            "store 命令已从 config 工具面移除，能力商店的搜索与安装这条路暂时不可用。\n\
             现在只能手工落文件：技能写到 llm-workspace/skills/<name>/SKILL.md，\n\
             MCP 写到 llm-workspace/mcp/servers/<id>.json，再 config \"reload\" 生效。\n\
             字段清单用 config \"help\" -skill 或 config \"help\" -mcp 查。"
        }
        "update" | "delete" | "enable" | "disable" | "new" => {
            "这些顶层命令已废除。\n\
             配置改动一律直接编辑文件；改完 config \"check\" 校验，再 config \"reload\" 生效。\n\
             结构性问题（新建人格、组织父子边、头像路径）也走文件：先看 config \"help\" -agent。"
        }
        _ => return None,
    };
    Some(format!("{hint}\n（原命令: config \"{command}\"）"))
}

// ==================== help：目录地图 ====================

struct LayoutEntry {
    /// 相对 app_root 的路径；以 `/` 结尾表示目录，含 `<...>` 表示占位符。
    path: &'static str,
    desc: &'static str,
}

/// 目录地图的唯一来源，须与 `docs/data-schema-v2.md` 的「布局总表」保持一致。
/// 只列「改配置要看/要改」的东西：运行时产物目录（avatars、media、exports、auth、indexes、
/// remote-im、web-access、temp、tool-review-reports、delegate-conversations）一律不列，
/// 它们跟改配置无关，列出来只会把地图冲淡。
const LAYOUT: &[LayoutEntry] = &[
    LayoutEntry {
        path: "config/app_config.json",
        desc: "应用主配置的全局部分：界面、模型绑定、记忆与工具开关。含明文密钥。",
    },
    LayoutEntry {
        path: "config/providers/",
        desc: "模型供应商，一供应商一文件（<供应商id>.json）；kind 区分 api / image / search，models 以模型名为键。",
    },
    LayoutEntry {
        path: "config/remote_contacts/",
        desc: "远程 IM 联系人，一渠道一文件（<渠道id>.json）。",
    },
    LayoutEntry {
        path: "config/agents/",
        desc: "智能体定义与组织关系，一个智能体一文件（<id>.json），父子边写在 childAgentIds 里。",
    },
    LayoutEntry {
        path: "config/external_agents/",
        desc: "外部智能体，一人一文件（<id>.json），形状与人格文件相同、external 必须有值；读出来与人格合成同一份名单。",
    },
    LayoutEntry {
        path: "config/llm-workspace/",
        desc: "未配置系统工作区时的默认工作区根；配了 shellWorkspaces 的 system 项就改用那一项。",
    },
    LayoutEntry {
        path: "state/state.sqlite",
        desc: "全局状态总库：窗口布局、缓存、远程 IM 联系人、定时器（timers 表）。",
    },
    LayoutEntry {
        path: "chat/chat_metadata.sqlite",
        desc: "会话元数据、消息定位索引、用量统计。",
    },
    LayoutEntry {
        path: "chat/conversations/<id>/",
        desc: "单个会话的正文压缩块。",
    },
    LayoutEntry {
        path: "backups/",
        desc: "迁移与导出的备份，按 backups/<时间戳>/ 组织。",
    },
    LayoutEntry {
        path: "memory/memory_store.db",
        desc: "记忆库。",
    },
    LayoutEntry {
        path: "delegate/delegate_store.db",
        desc: "委托库。",
    },
];

fn handle_help(ctx: &CliContext, args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        push_output(&render_directory_map(ctx));
        return Ok(());
    }
    let requests = parse_topic_flags(args)?;
    let mut blocks = Vec::new();
    for request in &requests {
        blocks.push(render_topic(ctx, request)?);
    }
    push_output(&blocks.join("\n\n"));
    Ok(())
}

fn render_directory_map(ctx: &CliContext) -> String {
    let app_root = ctx.app_root();
    let config_dir = ctx.config_dir();
    let workspace_root = effective_workspace_root(ctx);
    let mut out = String::new();
    out.push_str(&format!("app_root:   {}\n", app_root.display()));
    out.push_str(&format!("config_dir: {}\n", config_dir.display()));
    // skills / MCP 的落点由工作区根决定，不是固定挂在 config_dir 下：配了 shellWorkspaces 的
    // system 项就会整体搬到那一项指向的目录，照 config_dir 去找会扑空。
    out.push_str(&format!(
        "workspace_root: {}    （skills 与 MCP 的实际落点，取自 shellWorkspaces 里 level = \"system\" 那一项；没有配置时才是 config_dir/llm-workspace）\n\n",
        workspace_root.display()
    ));

    let mut current_group = String::new();
    for entry in LAYOUT {
        let (label, group) = match entry.path.split_once('/') {
            Some((group, rest)) if !rest.is_empty() => (rest, Some(group)),
            _ => (entry.path, None),
        };
        match group {
            Some(group) => {
                if group != current_group {
                    out.push_str(&format!("{group}/\n"));
                    current_group = group.to_string();
                }
            }
            None => current_group.clear(),
        }
        // app_config.json 的真实位置是 config_dir 下；Linux / macOS 标准安装时 config_dir 就是
        // app_root，硬拼 app_root/config/ 会把它误报成「尚未创建」。
        let exists = if entry.path == "config/app_config.json" {
            ctx.config_path.exists()
        } else {
            layout_entry_exists(&app_root, entry.path)
        };
        let suffix = if exists { "" } else { "  （尚未创建）" };
        match group {
            Some(_) => out.push_str(&format!("  {:<26} {}{}\n", label, entry.desc, suffix)),
            None => out.push_str(&format!("{:<28} {}{}\n", label, entry.desc, suffix)),
        }
    }

    out.push_str("\nllm-workspace/downloads/（相对 app_root）是下载落点，与 config/llm-workspace/ 同名不同位：\n");
    out.push_str("前者存下载下来的文件，后者是工作区根。\n");
    out.push_str("其余目录（state/runtime_state.json、avatars/ media/ exports/ auth/ indexes/ remote-im/\n");
    out.push_str("web-access/ temp/ tool-review-reports/ delegate-conversations/）是运行时产物，与改配置无关，\n");
    out.push_str("不在地图里，完整清单见 docs/data-schema-v2.md。\n");
    out.push_str("\n核心文件：config/app_config.json、config/providers/<供应商id>.json、config/agents/<id>.json、config/external_agents/<id>.json\n");
    out.push_str(
        "改法：直接编辑上面的文件，改完 config \"check\" 校验，再 config \"reload\" 让运行中的应用重新加载内存态。\n",
    );
    out.push_str("配置按文件 mtime 自动失效（主配置与 providers/、remote_contacts/ 下的文件都算），不需要 reload 就能被读到。\n");
    out.push('\n');
    out.push_str(&available_topics_line());
    out
}

fn layout_entry_exists(app_root: &Path, entry_path: &str) -> bool {
    let trimmed = entry_path.trim_end_matches('/');
    let probe = if trimmed.contains('<') {
        trimmed.rsplit_once('/').map(|(head, _)| head).unwrap_or("")
    } else {
        trimmed
    };
    if probe.is_empty() {
        return true;
    }
    app_root.join(probe).exists()
}

fn available_topics_line() -> String {
    "主题参数（可一次给多个）：\n  -app    config/app_config.json 与 config/providers/<供应商id>.json\n  -agent  config/agents/<id>.json 与 config/external_agents/<id>.json\n  -mcp    llm-workspace/mcp/servers/<id>.json 与 policies/<id>.json\n  -skill  llm-workspace/skills/<name>/SKILL.md 的 frontmatter\n  -theme  自定义皮肤主题 theme/<id>/ 的目录结构与写法".to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Topic {
    App,
    Agent,
    Mcp,
    Skill,
    Theme,
}

struct TopicRequest {
    topic: Topic,
    selectors: Vec<String>,
}

fn parse_topic_flags(args: &[String]) -> Result<Vec<TopicRequest>, String> {
    let mut requests: Vec<TopicRequest> = Vec::new();
    for arg in args {
        let topic = match arg.as_str() {
            "-app" | "--app" => Some(Topic::App),
            "-agent" | "--agent" => Some(Topic::Agent),
            "-mcp" | "--mcp" => Some(Topic::Mcp),
            "-skill" | "--skill" => Some(Topic::Skill),
            "-theme" | "--theme" => Some(Topic::Theme),
            _ => None,
        };
        match topic {
            Some(topic) => requests.push(TopicRequest {
                topic,
                selectors: Vec::new(),
            }),
            None => {
                if arg.starts_with('-') {
                    return Err(format!(
                        "未知主题: {arg}\n{}",
                        available_topics_line()
                    ));
                }
                match requests.last_mut() {
                    Some(last) => last.selectors.push(arg.clone()),
                    None => {
                        return Err(format!(
                            "主题参数前缺少文件名: {arg}\n{}",
                            available_topics_line()
                        ))
                    }
                }
            }
        }
    }
    if requests.is_empty() {
        return Err(available_topics_line());
    }
    Ok(requests)
}

struct FieldSpec {
    name: &'static str,
    ty: &'static str,
    required: bool,
    desc: &'static str,
}

const APP_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "hotkey", ty: "string", required: true, desc: "全局呼出热键。" },
    FieldSpec { name: "uiLanguage", ty: "string", required: false, desc: "界面语言。" },
    FieldSpec { name: "uiFont", ty: "string", required: false, desc: "界面字体。" },
    FieldSpec { name: "codeFont", ty: "string", required: false, desc: "代码字体。" },
    FieldSpec { name: "uiSizeScale", ty: "integer | string", required: false, desc: "界面字号档位：75=紧凑 / 100=默认 / 125=大 / 150=特大。只会落在这四档：任意 75-150 的旧整数与旧预设字符串 small / default / large / extraLarge 都按就近归入四档（旧键名 uiSizePreset）。" },
    FieldSpec { name: "webAccessPort", ty: "integer", required: false, desc: "Web 访问端口。" },
    FieldSpec { name: "webAccessEnabled", ty: "boolean", required: false, desc: "是否开启 Web 访问。" },
    FieldSpec { name: "webAccessPassword", ty: "string", required: false, desc: "Web 访问口令。" },
    FieldSpec { name: "openMcp", ty: "object", required: false, desc: "openmcp 外部工具端点开关：{ enabled }。" },
    FieldSpec { name: "githubUpdateMethod", ty: "string", required: false, desc: "GitHub 更新方式。" },
    FieldSpec { name: "skippedGithubUpdateVersion", ty: "string", required: false, desc: "用户跳过提醒的版本号。" },
    FieldSpec { name: "recordHotkey", ty: "string", required: false, desc: "录音热键。" },
    FieldSpec { name: "recordBackgroundWakeEnabled", ty: "boolean", required: false, desc: "是否允许后台唤醒录音。" },
    FieldSpec { name: "minRecordSeconds", ty: "integer", required: false, desc: "最短录音秒数。" },
    FieldSpec { name: "maxRecordSeconds", ty: "integer", required: false, desc: "最长录音秒数。" },
    FieldSpec { name: "toolMaxIterations", ty: "integer", required: false, desc: "单轮工具执行上限。" },
    FieldSpec { name: "llmRoundLogCapacity", ty: "integer", required: false, desc: "轮次日志保留条数。" },
    FieldSpec { name: "messageNotificationEnabled", ty: "boolean", required: false, desc: "消息通知开关。" },
    FieldSpec { name: "messageNotificationSoundEnabled", ty: "boolean", required: false, desc: "消息通知声音开关。" },
    FieldSpec { name: "desktopOperationNoticeEnabled", ty: "boolean", required: false, desc: "桌面操作提示开关。" },
    FieldSpec { name: "desktopOperateEnabled", ty: "boolean", required: false, desc: "桌面操作能力开关。" },
    FieldSpec { name: "expertApiConfigId", ty: "string", required: false, desc: "主对话模型：端点 id，形如 `供应商::模型名::思考等级`（旧键 chatApiConfigId）。" },
    FieldSpec { name: "visionApiConfigId", ty: "string | null", required: false, desc: "视觉模型端点 id（同上三段式），null 表示不配。" },
    FieldSpec { name: "toolReviewApiConfigId", ty: "string | null", required: false, desc: "工具审查模型端点 id。" },
    FieldSpec { name: "sttApiConfigId", ty: "string | null", required: false, desc: "语音转写模型端点 id。" },
    FieldSpec { name: "imageGenerationModelId", ty: "string | null", required: false, desc: "图像生成模型：`图像供应商::模型名`（图像端点没有思考等级）。" },
    FieldSpec { name: "imageToVideoModelId", ty: "string | null", required: false, desc: "图生视频模型：`图像供应商::模型名`。" },
    FieldSpec { name: "sttAutoSend", ty: "boolean", required: false, desc: "转写完成后自动发送。" },
    FieldSpec { name: "terminalShellKind", ty: "string", required: false, desc: "终端 shell 类型。" },
    FieldSpec { name: "pythonExecutorPath", ty: "string", required: false, desc: "Python 执行器路径；空串表示使用自动探测到的 Python（需 3.10+）。" },
    FieldSpec { name: "pythonExecutorDetected", ty: "object", required: false, desc: "自动探测结果（后端维护，只探测一次即写入）：{ attempted, path, leadingArgs }。" },
    FieldSpec { name: "simpleSetupMode", ty: "boolean", required: false, desc: "是否精简设置模式。" },
    FieldSpec { name: "onboardingCompletedPages", ty: "array<string>", required: false, desc: "已完成首次启动引导页的稳定 id 列表。" },
    FieldSpec { name: "searchMode", ty: "object", required: false, desc: "搜索调度模式：{ \"mode\": \"auto\" } 或 { \"mode\": \"fixed\", \"engineId\": \"<搜索引擎id>\" }。" },
    FieldSpec { name: "shellWorkspaces", ty: "array<object>", required: false, desc: "工作区列表，元素：name / path / level。" },
    FieldSpec { name: "providerNonStreamBaseUrls", ty: "array<string>", required: false, desc: "走非流式接口的 base URL 名单。" },
];

const AGENT_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "id", ty: "string", required: true, desc: "智能体 id，全局唯一；重复即冲突（不是按 name 判重）。" },
    FieldSpec { name: "name", ty: "string", required: true, desc: "显示名。" },
    FieldSpec { name: "systemPrompt", ty: "string", required: true, desc: "系统提示词。" },
    FieldSpec { name: "isBuiltInUser", ty: "boolean", required: false, desc: "是否内置用户人格。" },
    FieldSpec { name: "isBuiltInSystem", ty: "boolean", required: false, desc: "是否内置系统人格。" },
    FieldSpec { name: "isSubagent", ty: "boolean", required: false, desc: "子智能体标记：内置 worker / reviewer / explore 等为 true，由应用按内置默认维护，文件里改它会被覆盖；这些子智能体的提示词 / 记忆 / 权限随标记锁定。委托时与 external 一起决定目标能否被直接委托。" },
    FieldSpec { name: "privateMemoryEnabled", ty: "boolean", required: false, desc: "是否启用私有记忆。" },
    FieldSpec { name: "memoryRecallMode", ty: "string", required: false, desc: "记忆召回模式：auto（默认）/ manual（只在被要求时召回）/ off（不召回）。其它值按 auto 处理。" },
    FieldSpec { name: "scope", ty: "string", required: false, desc: "可见范围，默认 global。" },
    FieldSpec { name: "summary", ty: "string", required: false, desc: "人格简介。" },
    FieldSpec { name: "residentSkillNames", ty: "array<string>", required: false, desc: "常驻技能：全文注入系统提示词。" },
    FieldSpec { name: "optionalSkillNames", ty: "array<string>", required: false, desc: "可选技能：只注入名字。" },
    FieldSpec { name: "apiConfigIds", ty: "array<string>", required: false, desc: "子智能体的委托模型 id 列表（仅 isSubagent=true 生效；普通智能体读取时忽略）。" },
    FieldSpec { name: "apiConfigId", ty: "string", required: false, desc: "已停用的旧单值字段：读取时忽略，写回时清除。" },
    FieldSpec { name: "permissionControl", ty: "object | null", required: false, desc: "智能体权限：工具 / 技能 / MCP 可见性，结构见下；null 表示不限制。" },
    FieldSpec { name: "childAgentIds", ty: "array<string>", required: false, desc: "下级智能体 id：组织树父子边，语义为可直接委托。" },
    FieldSpec { name: "external", ty: "object | null", required: false, desc: "外部智能体：{ \"backend\": \"claude|codex|acp|qoder|agy\", \"program\"?, \"cwd\"?, \"model\"?, \"thinkingLevel\"? }；null 表示内置智能体。" },
    // 以下四项是元数据，渲染时单独归纳成一行，不占字段表篇幅；保留在清单里是为了让
    // `topic_field_lists_match_structs` 继续钉住「清单 = AgentProfile 序列化字段集合」。
    FieldSpec { name: "createdAt", ty: "string", required: false, desc: "创建时间，应用维护。" },
    FieldSpec { name: "updatedAt", ty: "string", required: false, desc: "更新时间，应用维护。" },
    FieldSpec { name: "avatarPath", ty: "string", required: false, desc: "头像文件路径，应用维护。" },
    FieldSpec { name: "avatarUpdatedAt", ty: "string", required: false, desc: "头像更新时间，应用维护。" },
];

/// 只由应用写入、改人格时基本不碰的字段，渲染时归纳成一行。
const AGENT_METADATA_FIELDS: &[&str] = &["createdAt", "updatedAt", "avatarPath", "avatarUpdatedAt"];

/// `permissionControl` 的内部结构。它管工具 / 技能 / MCP 可见性，是实质配置，不能只写 `object | null`。
const PERMISSION_CONTROL_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "enabled", ty: "boolean", required: false, desc: "是否启用权限控制；false 时不看后面几项，全部放行。" },
    FieldSpec { name: "mode", ty: "string", required: false, desc: "blacklist（默认，列表里的是禁止项）或 whitelist（列表里的是唯一允许项）。" },
    FieldSpec { name: "builtinToolNames", ty: "array<string>", required: false, desc: "内置工具名，如 read / exec / websearch。" },
    FieldSpec { name: "skillNames", ty: "array<string>", required: false, desc: "技能名。" },
    FieldSpec { name: "mcpToolNames", ty: "array<string>", required: false, desc: "MCP 工具名（带服务前缀的完整名）。" },
];

/// `providers/<供应商id>.json` 的元素结构。这是模型配置的真身，加/改模型都改这里。
const API_PROVIDER_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "kind", ty: "string", required: true, desc: "只读类型标记：api（对话 / 语音模型）/ image（图像生成）/ search（搜索引擎）。由应用写，改它等于换一个文件类型。" },
    FieldSpec { name: "id", ty: "string", required: true, desc: "供应商 id，与文件名（不含 .json）一致；端点 id 的第一段就是它。" },
    FieldSpec { name: "name", ty: "string", required: true, desc: "供应商显示名（search 类没有这一项）。" },
    FieldSpec { name: "baseUrl", ty: "string", required: true, desc: "接口根地址（search 类没有这一项）。" },
    FieldSpec { name: "requestFormat", ty: "string", required: false, desc: "请求格式：openai / openai_responses / anthropic / gemini / deepseek 等。" },
    FieldSpec { name: "apiKeys", ty: "array<string>", required: false, desc: "密钥列表，轮换使用；明文。" },
    FieldSpec { name: "models", ty: "object<模型名, 模型对象>", required: false, desc: "该供应商下的模型，键就是模型名（模型没有 id），结构见下一节。" },
    FieldSpec { name: "deprecated", ty: "boolean", required: false, desc: "标记后不再展开成端点。" },
    FieldSpec { name: "allowConcurrentRequests", ty: "boolean", required: false, desc: "是否允许并发请求。" },
    FieldSpec { name: "maxConcurrentRequests", ty: "integer | null", required: false, desc: "并发上限，null 表示默认。" },
    FieldSpec { name: "enableText", ty: "boolean", required: false, desc: "该供应商是否提供文本能力。" },
    FieldSpec { name: "enableTools", ty: "boolean", required: false, desc: "是否允许工具调用。" },
    FieldSpec { name: "failureRetryCount", ty: "integer", required: false, desc: "失败重试次数。" },
];

/// `providers/*.json` 里 `models` 的值结构。键是模型名，值里不再重复写模型名。
const API_MODEL_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "displayName", ty: "string", required: false, desc: "显示名，只影响界面。" },
    FieldSpec { name: "enableImage", ty: "boolean", required: false, desc: "是否支持图像输入。" },
    FieldSpec { name: "enableAudio", ty: "boolean", required: false, desc: "是否支持音频。" },
    FieldSpec { name: "enableVideo", ty: "boolean", required: false, desc: "是否支持视频。" },
    FieldSpec { name: "enableTools", ty: "boolean", required: false, desc: "是否允许工具调用。" },
    FieldSpec { name: "reasoningEfforts", ty: "array<string>", required: false, desc: "旧版的每模型思考等级列表，读取时完全忽略（保留只为兼容旧文件）：思考等级只由 requestFormat 决定——codex 固定 low/medium/high/xhigh/max，语音/嵌入/重排只有 medium，其余协议为 none/low/medium/high/xhigh/max 全量；已废弃的 default 档读入时一律按 medium 处理，minimal 档不再支持。" },
    FieldSpec { name: "temperature", ty: "number", required: false, desc: "采样温度。" },
    FieldSpec { name: "contextWindowTokens", ty: "integer", required: false, desc: "上下文窗口。" },
    FieldSpec { name: "maxOutputTokens", ty: "integer", required: false, desc: "单次输出上限。" },
    FieldSpec { name: "deprecated", ty: "boolean", required: false, desc: "标记后不再展开成端点。" },
];

const MCP_FILE_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "mcpServers", ty: "object<显示名, 服务定义>", required: false, desc: "界面保存的形态：键是显示名，不是服务 id。" },
    FieldSpec { name: "name", ty: "string", required: false, desc: "商店安装的形态：服务显示名。" },
    FieldSpec { name: "definitionJson", ty: "string", required: false, desc: "商店安装的形态：定义 JSON 的字符串形式。" },
];

const MCP_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "command", ty: "string", required: false, desc: "stdio 方式的启动命令。" },
    FieldSpec { name: "args", ty: "array<string>", required: false, desc: "stdio 方式的参数。" },
    FieldSpec { name: "env", ty: "object<string,string>", required: false, desc: "启动时注入的环境变量。" },
    FieldSpec { name: "cwd", ty: "string", required: false, desc: "stdio 方式的工作目录。" },
    FieldSpec { name: "url", ty: "string", required: false, desc: "HTTP / SSE / streamable-http 方式的地址。" },
    FieldSpec { name: "type", ty: "string", required: false, desc: "传输方式，如 streamable-http、sse、stdio。" },
    FieldSpec { name: "transport", ty: "string", required: false, desc: "传输方式的旧写法，与 type 二选一。" },
    FieldSpec { name: "headers", ty: "object<string,string>", required: false, desc: "HTTP 请求头，常用于 Authorization。" },
    FieldSpec { name: "httpHeaders", ty: "object<string,string>", required: false, desc: "headers 的别名写法。" },
    FieldSpec { name: "envHttpHeaders", ty: "object<string,string>", required: false, desc: "从环境变量取值的请求头。" },
    FieldSpec { name: "bearerTokenEnvVar", ty: "string", required: false, desc: "存放 Bearer token 的环境变量名。" },
    FieldSpec { name: "enabledTools", ty: "array<string>", required: false, desc: "只启用这些工具；空数组等于不限制。" },
    FieldSpec { name: "disabledTools", ty: "array<string>", required: false, desc: "排除这些工具。与 enabledTools 同时给时，disabledTools 优先——先查禁止名单，命中即不可用。" },
];

const MCP_POLICY_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "serverId", ty: "string", required: true, desc: "自述字段，必须等于文件名（不含 .json）。文件名才是加载依据；两者不一致时 check 不会报，但以文件名为准。" },
    FieldSpec { name: "enabled", ty: "boolean", required: true, desc: "是否启用该服务。" },
    FieldSpec { name: "oauthCapable", ty: "boolean", required: false, desc: "该服务是否需要 OAuth 授权。由应用在授权流程中写入，不手改。" },
    FieldSpec { name: "tools", ty: "array<table>", required: false, desc: "工具级策略，元素：toolName / enabled。" },
];

const SKILL_FIELDS: &[FieldSpec] = &[
    FieldSpec { name: "name", ty: "string", required: true, desc: "技能名，与目录名一致。" },
    FieldSpec { name: "description", ty: "string", required: false, desc: "技能说明：模型据此判断何时使用。" },
];

fn render_topic(ctx: &CliContext, request: &TopicRequest) -> Result<String, String> {
    let mut out = String::new();
    match request.topic {
        Topic::App => {
            out.push_str("app_config.json — 应用主配置的全局部分：界面、搜索引擎开关、模型绑定、记忆与工具开关。\n");
            out.push_str("（文件里是明文密钥，读文件才能拿到值；不要把内容整段贴进日志或对话。）\n");
            out.push_str(&format!("路径: {}\n", ctx.config_path.display()));
            out.push_str("顶层字段（JSON，camelCase；未列出的键会被忽略）：\n");
            out.push_str(&render_fields(APP_FIELDS));
            out.push_str("\n模型供应商不在这份文件里，各自一个文件：\n");
            out.push_str(&format!("  目录: {}\n", ctx.providers_dir().display()));
            out.push_str("  · 文件名就是供应商 id（<供应商id>.json），顶层 kind 只读地区分 api / image / search。\n");
            out.push_str("  · 加供应商 / 加模型 —— 新建或改对应的供应商文件；models 是「模型名 → 模型对象」的 map。\n");
            out.push_str("  · 模型没有 id：端点 id 是 `供应商id::模型名::思考等级` 三段，思考等级由该供应商的 requestFormat 决定（旧模型的 reasoningEfforts 字段会被忽略）；\n");
            out.push_str("    图像端点没有等级，只有 `供应商id::模型名` 两段。\n");
            out.push_str("  · 那 6 个 *ApiConfigId / *ModelId 字段里填的就是这种端点 id；apiConfigs 是读时按供应商文件重算的派生数据，不落盘。\n");
            out.push_str("  · 远程联系人（微信 / 飞书 / 钉钉 / OneBot / QQ）同样各自一个文件：\n");
            out.push_str(&format!("    {}\n", ctx.remote_contacts_dir().display()));
            out.push_str("供应商文件结构：\n");
            out.push_str(&render_fields(API_PROVIDER_FIELDS));
            out.push_str("供应商文件里 models 的值结构（键是模型名）：\n");
            out.push_str(&render_fields(API_MODEL_FIELDS));
            out.push_str("\nMCP 不在这里配：定义只认工作区 mcp/servers/<id>.json，启停策略在 mcp/policies/<id>.json，见 help -mcp。\n");
        }
        Topic::Agent => {
            out.push_str("config/agents/<id>.json — 智能体定义与组织父子边，一个智能体一文件。\n");
            out.push_str(&format!(
                "目录: {}\n",
                ctx.app_root().join("config").join("agents").display()
            ));
            out.push_str("外部智能体放在平级的 config/external_agents/<id>.json：形状相同，external 必须有值。\n");
            out.push_str(&format!(
                "外部智能体目录: {}\n",
                ctx.app_root()
                    .join("config")
                    .join("external_agents")
                    .display()
            ));
            out.push_str("check -agent 同时校验两个目录。\n");
            out.push_str("每个 *.json 文件就是一个智能体对象，字段直接写在顶层。\n");
            out.push_str("智能体字段（JSON，camelCase）：\n");
            let editable = AGENT_FIELDS
                .iter()
                .filter(|field| !AGENT_METADATA_FIELDS.contains(&field.name));
            out.push_str(&render_field_rows(
                editable,
                AGENT_FIELDS.len() - AGENT_METADATA_FIELDS.len(),
            ));
            out.push_str("元数据字段 createdAt / updatedAt / avatarPath / avatarUpdatedAt 由应用维护，不必手填。\n");
            out.push_str("permissionControl 结构：\n");
            out.push_str(&render_fields(PERMISSION_CONTROL_FIELDS));
        }
        Topic::Mcp => {
            let servers_dir = mcp_servers_dir(ctx);
            let policies_dir = mcp_policies_dir(ctx);
            out.push_str("MCP — 每个服务一份定义文件，启停与工具开关落在对应的 policy 文件。\n");
            match request.selectors.first() {
                Some(id) => {
                    let server = mcp_server_file_for_id(ctx, id);
                    out.push_str(&format!(
                        "定义: {}\n",
                        server
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|| format!("未找到服务 {id} 的定义文件"))
                    ));
                    out.push_str(&format!(
                        "策略: {}\n",
                        mcp_policy_file_for_id(ctx, id)
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|| "尚未创建".to_string())
                    ));
                }
                None => {
                    out.push_str(&format!("定义目录: {}\n", servers_dir.display()));
                    out.push_str(&format!("策略目录: {}\n", policies_dir.display()));
                    out.push_str("服务 id 就是文件名（不含 .json）；policies/<id>.json 与之同名。\n");
                }
            }
            out.push_str("服务文件字段（JSON，camelCase）：\n");
            out.push_str(&render_fields(MCP_FILE_FIELDS));
            out.push_str("\n外壳形态：常规就两种——界面保存的 { \"mcpServers\": { 显示名: 定义 } }，和商店安装的 name + definitionJson。\n");
            out.push_str("其余四种（根级数组、{ \"mcpServers\": [定义] }、根级命名集合、单服务直接字段）是旧数据兼容，读得懂，不要再新写。\n");
            out.push_str("同一个文件里出现多种外壳时的判断顺序是固定的：根级数组 → mcpServers 对象 → mcpServers 数组 → 根级命名集合 → 单服务直接字段。命中即停，后面的不再看。\n");
            out.push_str("服务定义本身的字段（定义对象那层）：\n");
            out.push_str(&render_fields(MCP_FIELDS));
            out.push_str("policy 字段（JSON，camelCase）：\n");
            out.push_str(&render_fields(MCP_POLICY_FIELDS));
        }
        Topic::Skill => {
            let skills_dir = effective_workspace_root(ctx).join("skills");
            out.push_str("Skill — 一个目录一个技能，说明在 SKILL.md 的 YAML frontmatter 里。\n");
            match request.selectors.first() {
                Some(name) => {
                    out.push_str(&format!(
                        "路径: {}\n",
                        skills_dir.join(name).join("SKILL.md").display()
                    ));
                }
                None => {
                    out.push_str(&format!("目录: {}\n", skills_dir.join("<name>").join("SKILL.md").display()));
                }
            }
            out.push_str("frontmatter 字段（写在文件开头的 --- 之间）：\n");
            out.push_str(&render_fields(SKILL_FIELDS));
            out.push_str("--- 之后是 markdown 正文，技能的完整说明。\n");
            out.push_str("\n技能不止一个根：\n");
            out.push_str("  · 工作区根（上面那个目录）：全局技能，有启用/停用状态，check 会校验它下面每个 SKILL.md。\n");
            out.push_str("  · 项目根：<项目>/.pai/skills、.claude/skills、.agents/skills、.codex/skills，绑定到会话所在项目。\n");
            out.push_str("  · 项目技能默认全部启用、没有启用状态表，也不在 check 的校验范围内——改完只能靠实际加载看结果。\n");
            out.push_str("  · 多根同名时按上面的顺序取第一个（.pai 优先），后面的同名技能被忽略。\n");
        }
        Topic::Theme => {
            let theme_root = ctx.app_root().join("theme");
            out.push_str("Theme — 自定义皮肤主题，一个目录一个主题，目录下放 theme.json + theme.css。\n");
            match request.selectors.first() {
                Some(id) => {
                    out.push_str(&format!("目录: {}\n", theme_root.join(id).display()));
                }
                None => {
                    out.push_str(&format!("目录: {}\n", theme_root.join("<id>").display()));
                }
            }
            out.push_str("theme.json（可缺省，<=64KiB）：{ \"id\"?: \"<小写-kebab，<=48字符>\", \"name\"?: \"显示名\", \"description\"?: \"简介\" }；id 缺省用目录名。\n");
            out.push_str("theme.css（必填，<=512KiB）：整份皮肤样式，按作用域 :root[data-pai-theme=\"<id>\"] 写；\n");
            out.push_str("  明暗分支用 :root[data-pai-theme=\"<id>\"][data-pai-theme-mode=\"light\"] / [data-pai-theme-mode=\"dark\"]。\n");
            out.push_str("写法与内置皮肤同源：克隆项目后参考 src/themes/scholar/（skin.css / depth.css 等）和 src/themes/registry.ts，\n");
            out.push_str("按现有 CSS 变量与结构照做即可；外观页的浅色 / 深色两行可以各自选择不同主题。\n");
            out.push_str("主题不参与 config check / reload：写好后在外观页点「重扫自定义主题」或重启应用；\n");
            out.push_str("加载失败看运行日志里 [主题] 前缀的记录（坏主题会跳过，不影响其余主题和界面）。\n");
        }
    }
    Ok(out.trim_end().to_string())
}

/// 字段表渲染：必填项名字后加 `*`，其余不再逐行标「可选」。
/// 39 行里 38 行都可选时，重复标「可选」等于没标，还把真正的必填项埋了。
fn render_fields(fields: &[FieldSpec]) -> String {
    render_field_rows(fields.iter(), fields.len())
}

/// `render_fields` 的底层形态：调用方可以先过滤掉不该逐行展开的字段。
fn render_field_rows<'a>(fields: impl Iterator<Item = &'a FieldSpec>, count: usize) -> String {
    let mut out = format!("  共 {count} 个字段，标 * 的是必填。\n");
    for field in fields {
        let name = if field.required {
            format!("{} *", field.name)
        } else {
            field.name.to_string()
        };
        out.push_str(&format!("  {:<34} {:<18} {}\n", name, field.ty, field.desc));
    }
    out
}

// ==================== check：校验 ====================

/// `check` 的能力边界声明。结论要落到输出上，不能只写在文档里——
/// 用户看到「校验通过」时的真实含义，必须在这一屏里说清。
struct CheckReport {
    /// 通过校验的文件，按分类记：(分类, 路径)。分类用于汇总，取值 app / agents / mcp / skill。
    checked: Vec<(&'static str, String)>,
    errors: Vec<String>,
}

impl CheckReport {
    fn new() -> Self {
        Self {
            checked: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn record(&mut self, category: &'static str, path: &Path, result: Result<(), String>) {
        match result {
            Ok(()) => self.checked.push((category, path.display().to_string())),
            Err(err) => self
                .errors
                .push(format!("{}: {err}", path.display())),
        }
    }

    fn count_of(&self, category: &str) -> usize {
        self.checked
            .iter()
            .filter(|(item, _)| *item == category)
            .count()
    }

    fn into_result(self) -> Result<String, String> {
        let mut out = String::new();
        if !self.errors.is_empty() {
            out.push_str("校验未通过，配置未进入生效环节：\n");
            for err in &self.errors {
                out.push_str(&format!("  {err}\n"));
            }
            return Err(out.trim_end().to_string());
        }
        out.push_str("校验通过：\n");
        if self.checked.is_empty() {
            out.push_str("  （没有找到可校验的配置文件）\n");
        } else {
            // 配置类与 MCP 定义文件都只有几个，逐条列；技能可能几十个，只给总数——
            // 24 行绝对路径里，用户真正要知道的只有「都过了没」。
            for (category, path) in &self.checked {
                if *category != "skill" {
                    out.push_str(&format!("  {path}\n"));
                }
            }
            let skill_count = self.count_of("skill");
            if skill_count > 0 {
                out.push_str(&format!("  skills：{skill_count} 个技能全部通过\n"));
            }
        }
        Ok(out.trim_end().to_string())
    }
}

fn handle_check(ctx: &CliContext, args: &[String]) -> Result<(), String> {
    let report = if args.is_empty() {
        check_all(ctx)
    } else {
        let requests = parse_topic_flags(args)?;
        let mut report = CheckReport::new();
        for request in &requests {
            match request.topic {
                Topic::App => check_app_config(ctx, &mut report),
                Topic::Agent => check_agents(ctx, &mut report),
                Topic::Mcp => check_mcp(ctx, request.selectors.first().map(String::as_str), &mut report),
                Topic::Skill => check_skills(
                    ctx,
                    request.selectors.first().map(String::as_str),
                    &mut report,
                ),
                Topic::Theme => {
                    return Err("主题不参与 config check：写好后请在「外观」页点「重扫自定义主题」或重启应用。".to_string())
                }
            }
        }
        report
    };
    push_output(&report.into_result()?);
    Ok(())
}

fn check_all(ctx: &CliContext) -> CheckReport {
    let mut report = CheckReport::new();
    check_app_config(ctx, &mut report);
    check_agents(ctx, &mut report);
    check_mcp(ctx, None, &mut report);
    check_skills(ctx, None, &mut report);
    report
}

fn check_app_config(ctx: &CliContext, report: &mut CheckReport) {
    let path = ctx.config_path.clone();
    if !path.exists() {
        report
            .errors
            .push(format!("{}: 配置文件不存在", path.display()));
    } else {
        report.record("app", &path, validate_app_config_file(&path));
    }
    check_provider_files(ctx, report);
    check_remote_contact_files(ctx, report);
}

fn check_provider_files(ctx: &CliContext, report: &mut CheckReport) {
    let dir = ctx.providers_dir();
    if !dir.is_dir() {
        return;
    }
    let paths = match json_files(&dir) {
        Ok(paths) => paths,
        Err(err) => {
            report.errors.push(format!("{}: {err}", dir.display()));
            return;
        }
    };
    for path in paths {
        report.record("provider", &path, validate_provider_file(&path));
    }
}

fn check_remote_contact_files(ctx: &CliContext, report: &mut CheckReport) {
    let dir = ctx.remote_contacts_dir();
    if !dir.is_dir() {
        return;
    }
    let paths = match json_files(&dir) {
        Ok(paths) => paths,
        Err(err) => {
            report.errors.push(format!("{}: {err}", dir.display()));
            return;
        }
    };
    for path in paths {
        report.record("contact", &path, validate_remote_contact_file(&path));
    }
}

fn validate_app_config_file(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    // 语法层：serde_json 的报错带行列信息。
    let _syntax: JsonValue =
        serde_json::from_str(&text).map_err(|err| format!("JSON 语法错误: {err}"))?;
    // 类型与必填层：与 read_config 的反序列化判定一致。
    let probe: AppConfigProbe = serde_json::from_str(&text).map_err(|err| {
        format!(
            "字段校验失败: {}{}",
            err,
            field_hint(&text, &err, APP_FIELDS)
        )
    })?;
    validate_app_config_probe(&probe)
}

/// serde_json 只报行列、不报字段名，而这里是人手改的文件，知道「哪个键错了」比知道列号有用。
///
/// 做法：按行列算出出错位置，在它之前找最近的、属于本文件字段清单的 `"键名"`。
/// 找不到就不补——猜错字段名比不写更糟。
fn field_hint(text: &str, err: &serde_json::Error, known: &[FieldSpec]) -> String {
    let mut offset = 0usize;
    for (index, line) in text.lines().enumerate() {
        if index + 1 == err.line() {
            offset += err.column().saturating_sub(1).min(line.len());
            break;
        }
        offset += line.len() + 1;
    }
    let head = &text[..offset.min(text.len())];
    let found = known
        .iter()
        .filter_map(|field| {
            let needle = format!("\"{}\"", field.name);
            head.rfind(&needle).map(|index| (index, field.name))
        })
        .max_by_key(|(index, _)| *index);
    match found {
        Some((_, name)) => format!("（最近的键是 {name}）"),
        None => String::new(),
    }
}

fn validate_provider_file(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    let _syntax: JsonValue =
        serde_json::from_str(&text).map_err(|err| format!("JSON 语法错误: {err}"))?;
    let probe: ProviderFileProbe = serde_json::from_str(&text).map_err(|err| {
        format!(
            "字段校验失败: {}{}",
            err,
            field_hint(&text, &err, API_PROVIDER_FIELDS)
        )
    })?;
    validate_provider_probe(path, &probe)
}

/// 远程联系人文件的必需项只有 id，且与文件名一致：渠道类型等逐字段约定归应用读取侧，
/// 这里不复刻（复刻一份就会和读取侧漂移成两套判定）。
fn validate_remote_contact_file(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    let value: JsonValue =
        serde_json::from_str(&text).map_err(|err| format!("JSON 语法错误: {err}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "远程联系人文件顶层必须是对象".to_string())?;
    let id = object.get("id").and_then(JsonValue::as_str).unwrap_or_default();
    validate_id_matches_file_name(path, id)
}

/// 供应商文件与文件名的一致性：文件由应用按 `id` 命名，两边不一致时下次保存会把旧文件名
/// 当垃圾清掉，用户改了半天的那份文件会消失，所以这里直接报出来。
fn validate_id_matches_file_name(path: &Path, id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("缺少 id：文件名（不含 .json）就是 id，文件里也要写上同一个值".to_string());
    }
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if id != stem {
        return Err(format!(
            "id（{id}）与文件名（{stem}）不一致：文件按 id 落盘，两边不同名时下次保存会把这份文件当多余文件清掉"
        ));
    }
    Ok(())
}

fn validate_provider_probe(path: &Path, probe: &ProviderFileProbe) -> Result<(), String> {
    match probe.kind.trim() {
        "api" | "image" | "search" => {}
        "" => {
            return Err(
                "缺少 kind（api / image / search）：一个目录装三种供应商，没有它就无法判断这个文件是什么"
                    .to_string(),
            )
        }
        other => return Err(format!("kind 只能是 api / image / search，当前是 {other}")),
    }
    validate_id_matches_file_name(path, &probe.id)?;
    if probe.kind.trim() != "search" && probe.name.trim().is_empty() {
        return Err("缺少 name：供应商显示名".to_string());
    }
    if probe.kind.trim() != "search" && probe.base_url.trim().is_empty() {
        return Err("缺少 baseUrl：接口根地址".to_string());
    }
    match &probe.models {
        None | Some(JsonValue::Null) => Ok(()),
        Some(JsonValue::Object(_)) => Ok(()),
        Some(JsonValue::Array(_)) => Err(
            "models 必须是「模型名 → 模型对象」的 map，不是数组：模型已没有 id，键就是模型名"
                .to_string(),
        ),
        Some(_) => Err("models 必须是对象（模型名 → 模型对象）".to_string()),
    }
}

/// 带自定义 serde 的字段不复刻类型，改按各自真实的序列化形态做轻量校验，
/// 避免和应用侧的判定漂移成两套。
fn validate_app_config_probe(probe: &AppConfigProbe) -> Result<(), String> {
    if let Some(value) = &probe.search_mode {
        // SearchMode 是内部标记枚举，落盘形态是 { "mode": "auto" }，
        // 锁定引擎时额外带 engineId。
        let object = value
            .as_object()
            .ok_or_else(|| "searchMode 必须是对象，形如 { \"mode\": \"auto\" }".to_string())?;
        let mode = object
            .get("mode")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "searchMode.mode 必须是字符串".to_string())?;
        match mode {
            "auto" => {}
            "fixed" => {
                // 应用侧 `SearchMode::Fixed { engine_id: String }` 只要求字段在场，
                // 不校验非空，所以这里也只要求在场，避免 check 比 read_config 严。
                if object.get("engineId").and_then(JsonValue::as_str).is_none() {
                    return Err("searchMode.mode = \"fixed\" 时必须给 engineId".to_string());
                }
            }
            other => {
                return Err(format!(
                    "searchMode.mode 只能是 auto 或 fixed，当前是 {other}"
                ))
            }
        }
    }
    if let Some(value) = &probe.ui_size_scale {
        // uiSizeScale：整数档位，或旧预设字符串（small / default / large / extraLarge）。
        if value.as_i64().is_none() && value.as_str().is_none() {
            return Err("uiSizeScale 必须是整数（75-150）或旧预设字符串".to_string());
        }
    }
    Ok(())
}

fn check_agents(ctx: &CliContext, report: &mut CheckReport) {
    let config_dir = ctx.app_root().join("config");
    let mut parsed = Vec::<(PathBuf, AgentProfile)>::new();
    check_agents_in_dir(report, &config_dir.join("agents"), false, &mut parsed);
    // 外部智能体住在平级的另一个目录，形状相同；不一起校验的话，手改坏那边的文件没人报。
    check_agents_in_dir(
        report,
        &config_dir.join("external_agents"),
        true,
        &mut parsed,
    );
    // 同一个 id 出现在两个文件里：运行时按 id 合并，后一个会静默覆盖前一个。
    // 跨目录也算——两个目录合成同一份名单，重名同样是丢一个。
    let mut seen_ids = HashMap::<String, &Path>::new();
    for (path, agent) in &parsed {
        let id = agent.id.trim();
        if id.is_empty() {
            continue;
        }
        match seen_ids.get(id) {
            Some(first_path) => report.errors.push(format!(
                "{}: 智能体 id `{id}` 与 {} 重复，运行时只会保留其中一个",
                path.display(),
                first_path.display()
            )),
            None => {
                seen_ids.insert(id.to_string(), path);
            }
        }
    }
    // 不再校验 `childAgentIds` 是否都能在目录里找到：内置人格只从代码取、不落盘，
    // 它们天然不在目录里，按文件集合核对会把「改过 Pai 之后它指向副手/reviewer/support」
    // 这类完全正常的情况报成错误，check 失败、reload 被拦。
    // 这个工具跑在 lib 侧，看不到 bin 侧的内置人格名单，也没有可靠办法补上。
}

/// 校验一个目录里的全部人格文件。
///
/// `only_external` 表示这个目录只装外部智能体：读侧会跳过 `external` 为空的条目，
/// 但 check 要把它报成错误——那个目录里出现不带 `external` 的文件，说明放错了地方，
/// 静默跳过会让人以为「文件没问题，只是没生效」。
fn check_agents_in_dir(
    report: &mut CheckReport,
    dir: &Path,
    only_external: bool,
    parsed: &mut Vec<(PathBuf, AgentProfile)>,
) {
    if !dir.is_dir() {
        return;
    }
    let paths = match json_files(dir) {
        Ok(paths) => paths,
        Err(err) => {
            report.errors.push(format!("{}: {err}", dir.display()));
            return;
        }
    };
    for path in paths {
        match read_agent_file(&path) {
            Ok(agent) => {
                report.record("agent", &path, validate_agent_fields(&agent));
                if only_external && agent.external.is_none() {
                    report.errors.push(format!(
                        "{}: 外部智能体目录里的人格必须有 external，这一份没有（放错地方了？）",
                        path.display()
                    ));
                }
                parsed.push((path, agent));
            }
            Err(err) => report.errors.push(format!("{}: {err}", path.display())),
        }
    }
}

fn read_agent_file(path: &Path) -> Result<AgentProfile, String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    serde_json::from_str::<AgentProfile>(&text).map_err(|err| format!("JSON 解析失败: {err}"))
}

/// 单个文件的字段校验。一个文件就是一个人格，所以不再有 `agents[i]` 这种下标。
fn validate_agent_fields(agent: &AgentProfile) -> Result<(), String> {
    if agent.id.trim().is_empty() {
        return Err("id 不能为空".to_string());
    }
    if agent.name.trim().is_empty() {
        return Err(format!("name 不能为空（id: {}）", agent.id));
    }
    // 外部智能体自带提示词体系，`systemPrompt` 空串是它的正常状态（启用命令造出来就是空的），
    // 这里不能按内置人格的规矩要求非空，否则 `check` 会把每一条正常的外部智能体都判成错。
    if agent.external.is_none() && agent.system_prompt.trim().is_empty() {
        return Err(format!("systemPrompt 不能为空（id: {}）", agent.id));
    }
    if agent.child_agent_ids.iter().any(|child| child == &agent.id) {
        return Err(format!("childAgentIds 指向自己: {}", agent.id));
    }
    Ok(())
}

fn check_mcp(ctx: &CliContext, selector: Option<&str>, report: &mut CheckReport) {
    let servers_dir = mcp_servers_dir(ctx);
    let policies_dir = mcp_policies_dir(ctx);
    let server_paths = match selector {
        Some(id) => match mcp_server_file_for_id(ctx, id) {
            Some(path) => vec![path],
            None => {
                report
                    .errors
                    .push(format!("MCP 服务 {id}: 在 {} 下找不到定义", servers_dir.display()));
                Vec::new()
            }
        },
        None => json_files(&servers_dir).unwrap_or_default(),
    };
    for path in server_paths.iter().filter(|path| path.is_file()) {
        report.record("mcp", path, validate_mcp_server_file(path));
    }

    let policy_paths = match selector {
        Some(id) => mcp_policy_file_for_id(ctx, id).into_iter().collect::<Vec<_>>(),
        None => json_files(&policies_dir).unwrap_or_default(),
    };
    for path in policy_paths {
        report.record("mcp", &path, validate_mcp_policy_file(&path));
    }
}

/// 写入侧 `features/mcp/workspace.rs::sanitize_mcp_server_id_for_filename` 会把
/// 非字母数字、非 `-` `_` 的字符换成 `_` 再拼文件名，这里按同一规则清洗，
/// 否则 id 里带中文或点号时按原样找文件会落空。规则改动要两边一起改。
fn sanitize_mcp_server_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').trim().to_string();
    if trimmed.is_empty() {
        "mcp_server".to_string()
    } else {
        trimmed
    }
}

/// 服务 id 就是文件名 stem（`features/mcp/workspace.rs` 的读取口径），
/// `mcpServers` 的键与 `name` 只是显示名，不参与定位。
fn mcp_server_file_for_id(ctx: &CliContext, id: &str) -> Option<PathBuf> {
    let path = mcp_servers_dir(ctx).join(format!("{}.json", sanitize_mcp_server_id(id)));
    path.is_file().then_some(path)
}

fn mcp_policy_file_for_id(ctx: &CliContext, id: &str) -> Option<PathBuf> {
    let path = mcp_policies_dir(ctx).join(format!("{}.json", sanitize_mcp_server_id(id)));
    path.is_file().then_some(path)
}

fn validate_mcp_server_file(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    let value: JsonValue =
        serde_json::from_str(&text).map_err(|err| format!("JSON 解析失败: {err}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "文件根必须是 JSON 对象".to_string())?;
    if object.is_empty() {
        return Err("文件是空对象，至少要有一个服务".to_string());
    }
    let definitions = mcp_definitions_from_file_value(&value)?;
    for (display_name, server) in &definitions {
        validate_mcp_server(server).map_err(|err| format!("{display_name}: {err}"))?;
    }
    Ok(())
}

/// 文件内容 → 定义值，口径与 `features/mcp/workspace.rs` 的
/// `parse_workspace_mcp_server_from_file` 一致：有 `definitionJson` 字符串就用它，
/// 没有就把整个文件对象本身当作定义。
fn mcp_definitions_from_file_value(
    value: &JsonValue,
) -> Result<Vec<(String, McpServerEntry)>, String> {
    let root = value
        .as_object()
        .ok_or_else(|| "文件根必须是 JSON 对象".to_string())?;
    let raw = root
        .get("definitionJson")
        .or_else(|| root.get("definition_json"))
        .and_then(JsonValue::as_str);
    if let Some(raw) = raw {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("definitionJson 是空字符串".to_string());
        }
        let definition: JsonValue = serde_json::from_str(trimmed)
            .map_err(|err| format!("definitionJson 不是合法 JSON: {err}"))?;
        return mcp_definitions_from_value(&definition);
    }
    mcp_definitions_from_value(value)
}

/// MCP 服务定义里属于「单个服务直接字段」的键。
/// 与 `features/mcp/parser.rs::is_server_direct_field` 逐字对齐，改那边要回来改这里。
const MCP_SERVER_DIRECT_FIELDS: &[&str] = &[
    "command",
    "args",
    "env",
    "cwd",
    "url",
    "transport",
    "type",
    "headers",
    "httpHeaders",
    "envHttpHeaders",
    "bearerTokenEnvVar",
    "enabledTools",
    "disabledTools",
];

fn is_mcp_server_direct_field(key: &str) -> bool {
    MCP_SERVER_DIRECT_FIELDS.contains(&key)
}

/// 把一份服务定义展开成「显示名 -> 服务定义」。
///
/// 形态集合与 `features/mcp/parser.rs::parse_mcp_definition_servers` 保持一致，
/// 共五种，判断顺序也照它走；改那边要回来改这里：
/// 1. `{ "mcpServers": { 名: { … } } }`
/// 2. `{ 名: { … } }` 根级平铺命名对象（没有任何直接字段、且所有值都是对象）
/// 3. `{ "mcpServers": [ { name, … } ] }`
/// 4. `[ { name, … } ]` 根级数组
/// 5. 单服务直接字段（`name` / `transport` / `command` / `args` 这一套，界面新增连接器的默认模板就是它）
fn mcp_definitions_from_value(value: &JsonValue) -> Result<Vec<(String, McpServerEntry)>, String> {
    if let Some(items) = value.as_array() {
        if items.is_empty() {
            return Err("根级数组为空，至少要有一个服务".to_string());
        }
        return mcp_definitions_from_array(items, "根级数组");
    }
    let root = value
        .as_object()
        .ok_or_else(|| "服务定义必须是 JSON 对象或数组".to_string())?;
    if let Some(servers) = root.get("mcpServers") {
        if let Some(map) = servers.as_object() {
            return mcp_definitions_from_map(map, "mcpServers");
        }
        if let Some(items) = servers.as_array() {
            if items.is_empty() {
                return Err("mcpServers 数组为空，至少要有一个服务".to_string());
            }
            return mcp_definitions_from_array(items, "mcpServers");
        }
        return Err("mcpServers 必须是对象或数组".to_string());
    }
    let has_direct_field = root
        .keys()
        .any(|key| is_mcp_server_direct_field(key) || key.eq_ignore_ascii_case("name"));
    if !has_direct_field && root.values().all(JsonValue::is_object) {
        return mcp_definitions_from_map(root, "根级命名集合");
    }
    let name = root
        .get("name")
        .and_then(JsonValue::as_str)
        .unwrap_or("mcp-server")
        .to_string();
    let entry: McpServerEntry = serde_json::from_value(value.clone())
        .map_err(|err| format!("服务定义字段类型不对: {err}"))?;
    Ok(vec![(name, entry)])
}

fn mcp_definitions_from_map(
    map: &serde_json::Map<String, JsonValue>,
    path: &str,
) -> Result<Vec<(String, McpServerEntry)>, String> {
    if map.is_empty() {
        return Err(format!("{path} 为空，至少要有一个服务"));
    }
    let mut out = Vec::with_capacity(map.len());
    for (name, item) in map {
        let entry: McpServerEntry = serde_json::from_value(item.clone())
            .map_err(|err| format!("{path}.{name}: {err}"))?;
        out.push((name.clone(), entry));
    }
    Ok(out)
}

fn mcp_definitions_from_array(
    items: &[JsonValue],
    path: &str,
) -> Result<Vec<(String, McpServerEntry)>, String> {
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let name = item
            .get("name")
            .and_then(JsonValue::as_str)
            .unwrap_or("mcp-server")
            .to_string();
        let entry: McpServerEntry = serde_json::from_value(item.clone())
            .map_err(|err| format!("{path}[{index}]: {err}"))?;
        out.push((name, entry));
    }
    Ok(out)
}

fn validate_mcp_server(server: &McpServerEntry) -> Result<(), String> {
    let has_command = server
        .command
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_some();
    let has_url = server
        .url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_some();
    if has_command && has_url {
        return Err("command 与 url 只能给一个".to_string());
    }
    if has_command || has_url {
        return Ok(());
    }
    Err("服务至少要给 command（stdio）或 url（http / sse / streamable-http）".to_string())
}

fn validate_mcp_policy_file(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|err| format!("读取失败: {err}"))?;
    let policy: McpPolicyFile =
        serde_json::from_str(&text).map_err(|err| format!("JSON 解析失败: {err}"))?;
    if policy.server_id.trim().is_empty() {
        return Err("policy.serverId 不能为空".to_string());
    }
    let mut seen = HashSet::new();
    for tool in &policy.tools {
        if tool.tool_name.trim().is_empty() {
            return Err("policy.tools[].toolName 不能为空".to_string());
        }
        if !seen.insert(tool.tool_name.clone()) {
            return Err(format!("policy.tools[].toolName 重复: {}", tool.tool_name));
        }
    }
    Ok(())
}

fn check_skills(ctx: &CliContext, selector: Option<&str>, report: &mut CheckReport) {
    let skills_dir = effective_workspace_root(ctx).join("skills");
    let paths = match selector {
        Some(name) => {
            let path = skills_dir.join(name).join("SKILL.md");
            if !path.is_file() {
                report.errors.push(format!("{}: 文件不存在", path.display()));
                return;
            }
            vec![path]
        }
        None => skill_md_files(&skills_dir),
    };
    for path in paths {
        report.record("skill", &path, validate_skill_file(&path));
    }
}

fn skill_md_files(skills_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(skills_dir) else {
        return out;
    };
    for entry in entries.filter_map(Result::ok) {
        let skill_md = entry.path().join("SKILL.md");
        if skill_md.is_file() {
            out.push(skill_md);
        }
    }
    out.sort();
    out
}

fn validate_skill_file(path: &Path) -> Result<(), String> {
    let (name, _description, _body) = parse_skill_frontmatter(path)?;
    if name.trim().is_empty() {
        return Err("frontmatter 缺少 name".to_string());
    }
    Ok(())
}

/// 读 SKILL.md 的 frontmatter，取 name / description 与正文。
/// 本模块是独立编译单元，用不到主程序的解析函数，这里保留最小实现。
fn parse_skill_frontmatter(skill_md_path: &Path) -> Result<(String, String, String), String> {
    let content = fs::read_to_string(skill_md_path)
        .map_err(|err| format!("读取失败: {err}"))?;
    let mut lines = content.lines();
    let first = lines
        .next()
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .trim();
    if first != "---" {
        return Err("SKILL.md 必须以 YAML frontmatter（---）开头".to_string());
    }
    let mut name = String::new();
    let mut description = String::new();
    let mut closed = false;
    for line in lines.by_ref() {
        let trimmed = line.trim();
        if trimmed == "---" {
            closed = true;
            break;
        }
        let Some((key, raw_value)) = trimmed.split_once(':') else {
            continue;
        };
        let mut value = raw_value.trim().to_string();
        if value.len() >= 2 {
            let bytes = value.as_bytes();
            let first_byte = bytes[0];
            let last_byte = bytes[value.len() - 1];
            if (first_byte == b'"' && last_byte == b'"')
                || (first_byte == b'\'' && last_byte == b'\'')
            {
                value = value[1..value.len() - 1].to_string();
            }
        }
        match key.trim() {
            "name" => name = value,
            "description" => description = value,
            _ => {}
        }
    }
    if !closed {
        return Err("frontmatter 没有闭合的 ---".to_string());
    }
    if name.trim().is_empty() {
        name = skill_md_path
            .parent()
            .and_then(|path| path.file_name())
            .and_then(|value| value.to_str())
            .unwrap_or("skill")
            .to_string();
    }
    let body = content
        .split_once("\n---")
        .map(|(_, rest)| rest.trim_start_matches(['\r', '\n']).trim().to_string())
        .unwrap_or_default();
    Ok((name, description, body))
}

// ==================== reload：生效 ====================

/// 先校验再声明生效范围。校验不过直接返回 Err，调用方不会进入重载环节。
/// 这里只负责「校验 + 声明要重载什么」；真正的重载由应用侧同步执行，
/// 结果（各源加载成功/失败明细）由调用方作为 `runtimeEffect` 附在同一次回执里。
fn handle_reload(ctx: &CliContext, args: &[String]) -> Result<(), String> {
    if let Some(extra) = args.first() {
        return Err(format!(
            "reload 不接受参数: {extra}\n先 config \"check\" 校验，再 config \"reload\" 生效。"
        ));
    }
    let report = check_all(ctx);
    report.into_result()?;
    print_json(&serde_json::json!({
        "type": "workspaceReloadRequest",
        "scope": ["mcp", "skills", "privateAgents", "agents"],
        "sync": true,
        "note": "同步执行：本回执返回时重载已经完成。实际加载结果（ok / status、mcp 与 skills 各自的成功与失败条数、failedSummary）在同一次回执的 runtimeEffect（type = workspaceReload）里，不在本段 JSON 里。",
    }))
}

// ==================== 路径解析 ====================

fn app_root_from_cli_data_path(data_path: &Path) -> PathBuf {
    let parent = data_path
        .parent()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| PathBuf::from("."));
    let is_config_dir = parent
        .file_name()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("config"))
        .unwrap_or(false);
    if is_config_dir {
        if let Some(root) = parent.parent() {
            return root.to_path_buf();
        }
    }
    parent
}

fn load_config_doc(ctx: &CliContext) -> Result<JsonValue, String> {
    let text = fs::read_to_string(&ctx.config_path)
        .map_err(|err| format!("读取配置失败 ({}): {err}", ctx.config_path.display()))?;
    serde_json::from_str(&text).map_err(|err| format!("解析配置失败: {err}"))
}

fn snapshot_from_doc(doc: &JsonValue) -> Result<AppConfigSnapshot, String> {
    serde_json::from_value::<AppConfigSnapshot>(doc.clone())
        .map_err(|err| format!("配置结构不匹配: {err}"))
}

fn load_snapshot(ctx: &CliContext) -> Result<AppConfigSnapshot, String> {
    snapshot_from_doc(&load_config_doc(ctx)?)
}

fn effective_workspace_root(ctx: &CliContext) -> PathBuf {
    load_snapshot(ctx)
        .ok()
        .and_then(|snapshot| {
            snapshot.shell_workspaces.into_iter().find_map(|workspace| {
                if workspace.level.trim() != "system" {
                    return None;
                }
                let path = workspace.path.trim();
                if path.is_empty() {
                    return None;
                }
                let candidate = PathBuf::from(normalize_path_text(path));
                if candidate.is_absolute() {
                    Some(candidate)
                } else {
                    Some(ctx.workspace_root.join(candidate))
                }
            })
        })
        .unwrap_or_else(|| ctx.workspace_root.clone())
}

fn normalize_path_text(value: &str) -> String {
    let mut out = value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string();
    if let Some(rest) = out.strip_prefix("~/") {
        if let Some(home) = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf()) {
            out = home.join(rest).to_string_lossy().to_string();
        }
    }
    out
}

fn mcp_servers_dir(ctx: &CliContext) -> PathBuf {
    effective_workspace_root(ctx).join("mcp").join("servers")
}

fn mcp_policies_dir(ctx: &CliContext) -> PathBuf {
    effective_workspace_root(ctx).join("mcp").join("policies")
}

fn json_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = fs::read_dir(dir)
        .map_err(|err| format!("读取目录失败 ({}): {err}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| path.is_file())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
        .collect::<Vec<_>>();
    files.sort();
    Ok(files)
}

fn detect_portable_runtime_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let marker = exe_dir.join("PORTABLE");
    marker.exists().then(|| exe_dir.join("data"))
}

fn resolve_standard_config_dir() -> Result<PathBuf, String> {
    let dirs = ProjectDirs::from("ai", "easycall", "p-ai")
        .ok_or_else(|| "无法解析应用配置目录".to_string())?;
    Ok(dirs.config_dir().to_path_buf())
}

// ==================== 输出 ====================

fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| format!("序列化输出失败: {err}"))?;
    push_output(&text);
    Ok(())
}

fn clear_output_buffer() {
    OUTPUT_BUFFER.with(|buffer| buffer.borrow_mut().clear());
}

fn take_output_buffer() -> String {
    OUTPUT_BUFFER.with(|buffer| std::mem::take(&mut *buffer.borrow_mut()))
}

fn push_output(text: &str) {
    OUTPUT_BUFFER.with(|buffer| {
        let mut buffer = buffer.borrow_mut();
        if !buffer.is_empty() {
            buffer.push('\n');
        }
        buffer.push_str(text);
    });
}

pub fn split_command_line(command: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::<String>::new();
    let mut current = String::new();
    let mut quote = None::<char>;

    for ch in command.chars() {
        match quote {
            Some(active_quote) if ch == active_quote => {
                quote = None;
            }
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
            }
            None if ch.is_whitespace() => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            None => current.push(ch),
        }
    }

    if quote.is_some() {
        return Err("config command 解析失败，请检查引号是否闭合".to_string());
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use uuid::Uuid;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("pai-config-tool-test-{}", Uuid::new_v4()));
        fs::create_dir_all(root.join("config")).expect("create config dir");
        fs::create_dir_all(root.join("llm-workspace")).expect("create workspace dir");
        root
    }

    fn run(root: &Path, command: &str) -> Result<String, String> {
        run_command_with_paths(
            root.join("app_config.json"),
            root.join("config_mark"),
            root.join("llm-workspace"),
            command,
        )
    }

    fn run_portable(root: &Path, command: &str) -> Result<String, String> {
        run_command_with_paths(
            root.join("config").join("app_config.json"),
            root.join("config").join("config_mark"),
            root.join("config").join("llm-workspace"),
            command,
        )
    }

    /// 应用自己保存出来的 app_config.json 形态：全局字段齐全，searchMode 落成对象，
    /// 供应商集合已经不在主配置里。故意不写成极简版——极简版只能验证「能过」，
    /// 验证不了「应用产的配置能过」。
    /// 系统工作区路径用真实临时目录，避免指向不存在的真实路径。
    fn valid_app_config(workspace: &Path) -> JsonValue {
        serde_json::json!({
            "hotkey": "Alt+·",
            "uiLanguage": "zh-CN",
            "uiFont": "auto",
            "codeFont": "auto",
            "uiSizeScale": 100,
            "webAccessPort": 43129,
            "webAccessEnabled": true,
            "webAccessPassword": "changeme",
            "githubUpdateMethod": "manual",
            "skippedGithubUpdateVersion": "",
            "recordHotkey": "CAPSLOCK",
            "recordBackgroundWakeEnabled": false,
            "minRecordSeconds": 1,
            "maxRecordSeconds": 60,
            "toolMaxIterations": 10,
            "llmRoundLogCapacity": 10,
            "messageNotificationEnabled": true,
            "messageNotificationSoundEnabled": true,
            "desktopOperationNoticeEnabled": true,
            "desktopOperateEnabled": false,
            "expertApiConfigId": "provider-a::demo-model::medium",
            "visionApiConfigId": "provider-a::demo-model::medium",
            "toolReviewApiConfigId": "provider-a::demo-model::medium",
            "sttApiConfigId": "provider-a::demo-model::medium",
            "imageGenerationModelId": "image-provider::image-model",
            "imageToVideoModelId": "image-provider::video-model",
            "sttAutoSend": false,
            "terminalShellKind": "git-bash",
            "pythonExecutorPath": "",
            "pythonExecutorDetected": { "attempted": false, "path": "", "leadingArgs": [] },
            "simpleSetupMode": false,
            "searchMode": { "mode": "auto" },
            "shellWorkspaces": [{
                "id": "system-workspace",
                "name": "主工作区",
                "path": workspace.display().to_string(),
                "level": "system"
            }],
            "providerNonStreamBaseUrls": []
        })
    }

    fn valid_provider_files() -> Vec<(&'static str, JsonValue)> {
        vec![
            (
                "provider-a",
                serde_json::json!({
                    "kind": "api",
                    "id": "provider-a",
                    "name": "Provider A",
                    "requestFormat": "openai",
                    "baseUrl": "https://api.example.com/v1",
                    "apiKeys": ["sk-test"],
                    "models": { "demo-model": { "reasoningEfforts": ["medium"] } }
                }),
            ),
            (
                "image-provider",
                serde_json::json!({
                    "kind": "image",
                    "id": "image-provider",
                    "name": "Image Provider",
                    "baseUrl": "https://image.example.com/v1",
                    "models": { "image-model": {}, "video-model": {} }
                }),
            ),
            (
                "exa",
                serde_json::json!({
                    "kind": "search",
                    "id": "exa",
                    "apiKeys": []
                }),
            ),
        ]
    }

    fn write_json(path: &Path, value: &JsonValue) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create json parent");
        }
        fs::write(path, serde_json::to_vec_pretty(value).expect("serialize json"))
            .expect("write json");
    }

    fn seed_providers(root: &Path) {
        for (id, value) in valid_provider_files() {
            write_json(&root.join("providers").join(format!("{id}.json")), &value);
        }
    }

    fn seed_valid(root: &Path) {
        write_json(
            &root.join("app_config.json"),
            &valid_app_config(&root.join("llm-workspace")),
        );
        seed_providers(root);
        let agents_dir = root.join("config").join("agents");
        fs::create_dir_all(&agents_dir).expect("create agents dir");
        fs::write(
            agents_dir.join("a.json"),
            "{\"id\":\"a\",\"name\":\"A\",\"systemPrompt\":\"p\"}",
        )
        .expect("write agent file");
    }

    /// 商店安装写出来的 MCP 文件（`catalog/install.rs`）：name + definitionJson，
    /// policy 的 serverId 是文件名 stem。
    fn seed_store_installed_mcp(root: &Path) -> String {
        let servers = root.join("llm-workspace").join("mcp").join("servers");
        let policies = root.join("llm-workspace").join("mcp").join("policies");
        fs::create_dir_all(&servers).expect("create servers dir");
        fs::create_dir_all(&policies).expect("create policies dir");
        let stem = "playwright-demo";
        let definition = "{\"mcpServers\":{\"playwright\":{\"command\":\"npx\",\"args\":[\"-y\",\"@playwright/mcp@latest\"]}}}";
        let payload = serde_json::json!({
            "name": "Playwright MCP",
            "definitionJson": definition,
        });
        fs::write(
            servers.join(format!("{stem}.json")),
            serde_json::to_vec_pretty(&payload).expect("serialize payload"),
        )
        .expect("write server");
        let policy = serde_json::json!({
            "serverId": stem,
            "enabled": false,
            "tools": [],
        });
        fs::write(
            policies.join(format!("{stem}.json")),
            serde_json::to_vec_pretty(&policy).expect("serialize policy"),
        )
        .expect("write policy");
        stem.to_string()
    }

    #[test]
    fn directory_map_shows_standard_and_portable_roots() {
        // Windows 标准安装：config_dir 末段就是 config，app_root 上提一级。
        let standard = test_root();
        let output = run_portable(&standard, "help").expect("run help");
        assert!(
            output.contains(&format!("app_root:   {}", standard.display())),
            "{output}"
        );
        assert!(
            output.contains(&format!("config_dir: {}", standard.join("config").display())),
            "{output}"
        );

        // 便携模式：数据根 data/ 下同样是 config/ + llm-workspace/。
        let portable = test_root();
        let output = run_portable(&portable, "help").expect("run help portable");
        assert!(
            output.contains(&format!("app_root:   {}", portable.display())),
            "{output}"
        );
        assert!(
            output.contains(&format!("config_dir: {}", portable.join("config").display())),
            "{output}"
        );

        // Linux / macOS 标准安装：config_dir 就是业务根本身，app_root 与它重合。
        let flat = std::env::temp_dir().join(format!("pai-config-flat-{}", Uuid::new_v4()));
        fs::create_dir_all(&flat).expect("create flat root");
        let output = run(&flat, "help").expect("run help flat");
        assert!(
            output.contains(&format!("app_root:   {}", flat.display())),
            "{output}"
        );
        assert!(
            output.contains(&format!("config_dir: {}", flat.display())),
            "{output}"
        );
    }

    #[test]
    fn directory_map_marks_missing_dirs_and_lists_topics() {
        let root = test_root();
        let output = run(&root, "help").expect("run help");
        assert!(output.contains("config/app_config.json") || output.contains("app_config.json"), "{output}");
        // config/ 已建、state/ 未建：只有后者带「尚未创建」。
        assert!(output.contains("config/agents/"), "{output}");
        assert!(output.contains("state.sqlite"), "{output}");
        assert!(output.contains("尚未创建"), "{output}");
        assert!(output.contains("-app") && output.contains("-skill"), "{output}");
        assert!(output.contains("-theme"), "{output}");
    }

    #[test]
    fn theme_topic_explains_custom_theme_layout() {
        let output = run(&test_root(), "help -theme").expect("run help -theme");
        assert!(output.contains("theme.json"), "{output}");
        assert!(output.contains("theme.css"), "{output}");
        assert!(output.contains("data-pai-theme"), "{output}");
        assert!(output.contains("data-pai-theme-mode"), "{output}");
        assert!(output.contains("src/themes/scholar"), "{output}");
        assert!(output.contains("重扫自定义主题"), "{output}");
    }

    #[test]
    fn directory_map_matches_docs_layout_table() {
        let docs = include_str!("../../../../docs/data-schema-v2.md");
        let mut in_section = false;
        let mut documented = BTreeSet::new();
        for line in docs.lines() {
            let line = line.trim_end_matches('\r');
            if line.starts_with("### 布局总表") {
                in_section = true;
                continue;
            }
            if !in_section {
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            if !line.starts_with('|') {
                break;
            }
            let Some(start) = line.find('`') else { continue };
            let rest = &line[start + 1..];
            let Some(end) = rest.find('`') else { continue };
            let path = rest[..end].trim().trim_end_matches('/').to_string();
            if path.is_empty() || path == "路径" {
                continue;
            }
            documented.insert(path);
        }
        assert!(!documented.is_empty(), "没有解析到布局总表");
        let ours = LAYOUT
            .iter()
            .map(|entry| entry.path.trim_end_matches('/').to_string())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            ours, documented,
            "目录地图与 docs/data-schema-v2.md 的布局总表不一致"
        );
    }

    #[test]
    fn topic_field_lists_match_structs() {
        // agents.json：字段清单与 AgentProfile 的反序列化字段集合一致。
        let probe: AgentProfile =
            serde_json::from_str("{\"id\":\"a\",\"name\":\"A\",\"systemPrompt\":\"p\",\"permissionControl\":{},\"external\":{\"backend\":\"acp\"}}")
                .expect("parse agent");
        let keys = serde_json::to_value(&probe)
            .expect("serialize agent")
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect::<HashSet<_>>();
        let declared = AGENT_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<HashSet<_>>();
        assert_eq!(keys, declared, "agents.json 字段清单与 AgentProfile 不一致");

        // app_config.json：字段清单与 AppConfigProbe 的字段集合一致。
        let probe: AppConfigProbe =
            serde_json::from_str("{\"hotkey\":\"Alt+·\"}").expect("parse app config probe");
        let keys = serde_json::to_value(&probe)
            .expect("serialize app probe")
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect::<HashSet<_>>();
        let declared = APP_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<HashSet<_>>();
        assert_eq!(keys, declared, "app_config.json 字段清单与 AppConfigProbe 不一致");

        // MCP 文件外壳不再有单一结构体可对：界面保存与商店安装是两套写法，
        // 校验走 `mcp_definitions_from_file_value` 按原始 JSON 展开。
        // 这里只对服务定义与 policy 两份清单做结构体对齐。
        let keys = serde_json::to_value(McpServerEntry::default())
            .expect("serialize mcp entry")
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect::<HashSet<_>>();
        let declared = MCP_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<HashSet<_>>();
        assert_eq!(keys, declared, "MCP 服务定义字段清单与 McpServerEntry 不一致");

        let policy = McpPolicyFile {
            server_id: "s".to_string(),
            enabled: true,
            oauth_capable: false,
            tools: Vec::new(),
        };
        let keys = serde_json::to_value(&policy)
            .expect("serialize policy")
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect::<HashSet<_>>();
        let declared = MCP_POLICY_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<HashSet<_>>();
        assert_eq!(keys, declared, "MCP policy 字段清单与 McpPolicyFile 不一致");

        // skill：frontmatter 只认 name / description，与解析实现一致。
        let declared = SKILL_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<HashSet<_>>();
        assert_eq!(
            declared,
            HashSet::from(["name".to_string(), "description".to_string()]),
            "skill 字段清单与 frontmatter 解析字段不一致"
        );
    }

    #[test]
    fn app_config_field_list_matches_appconfig_struct() {
        let source = include_str!("../core/domain/types_config.rs");
        let marker = "struct AppConfig {";
        let start = source.find(marker).expect("找不到 struct AppConfig");
        let body = &source[start + marker.len()..];
        let end = body.find("\n}\n").expect("找不到 struct AppConfig 结尾");
        let mut expected = BTreeSet::new();
        for line in body[..end].lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("#[") {
                continue;
            }
            let Some((name, _)) = trimmed.split_once(':') else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() || name.contains(' ') || name.contains('=') {
                continue;
            }
            expected.insert(to_camel_case(name));
        }
        let declared = APP_FIELDS
            .iter()
            .map(|field| field.name.to_string())
            .collect::<BTreeSet<_>>();
        // 供应商 / 联系人已经各自成文件，主配置不再写它们；派生数据 apiConfigs 与运行态
        // mcpServers 也不写。字段清单只列 app_config.json 里真实存在的东西。
        for moved in APP_CONFIG_FILE_EXCLUDED_FIELDS {
            expected.remove(*moved);
        }
        assert_eq!(
            declared, expected,
            "help -app 的字段清单与 AppConfig 的字段集合（减去已拆分的集合）不一致"
        );
    }

    /// 不落在 `app_config.json` 里的 AppConfig 字段：前四个各自住在 `providers/` 或
    /// `remote_contacts/` 下的文件里，`apiConfigs` 是读时重算的派生数据，
    /// `mcpServers` 是运行态（真身在 workspace 的 mcp/servers/）。
    const APP_CONFIG_FILE_EXCLUDED_FIELDS: &[&str] = &[
        "apiProviders",
        "imageProviders",
        "searchEngines",
        "remoteImChannels",
        "apiConfigs",
        "mcpServers",
    ];

    fn to_camel_case(snake: &str) -> String {
        let mut out = String::new();
        let mut upper_next = false;
        for ch in snake.chars() {
            if ch == '_' {
                upper_next = true;
                continue;
            }
            if upper_next {
                out.extend(ch.to_uppercase());
                upper_next = false;
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn unknown_topic_lists_available_topics() {
        let root = test_root();
        let err = run(&root, "help -foo").expect_err("unknown topic should fail");
        assert!(err.contains("未知主题"), "{err}");
        assert!(err.contains("-app") && err.contains("-agent") && err.contains("-mcp") && err.contains("-skill"), "{err}");
    }

    #[test]
    fn check_reports_syntax_type_and_required_errors() {
        let root = test_root();
        // 一、JSON 语法错：报错带行列。
        fs::write(root.join("app_config.json"), "{\"hotkey\": \"Alt+·\",\n").expect("write");
        let err = run(&root, "check -app").expect_err("syntax error");
        assert!(err.contains("JSON 语法错误"), "{err}");
        assert!(err.contains("line"), "{err}");

        // 二、字段类型错：能定位到字段名。
        fs::write(
            root.join("app_config.json"),
            "{\"hotkey\": \"Alt+·\", \"webAccessPort\": \"abc\"}",
        )
        .expect("write");
        let err = run(&root, "check -app").expect_err("type error");
        assert!(err.contains("webAccessPort"), "{err}");

        // 三、缺必填字段：hotkey 没有 default，read_config 会直接 Err。
        fs::write(root.join("app_config.json"), "{\"uiLanguage\": \"zh-CN\"}").expect("write");
        let err = run(&root, "check -app").expect_err("missing required");
        assert!(err.contains("hotkey"), "{err}");
    }

    /// 阻断 1 的守门用例：应用自己保存出来的配置里 searchMode 是对象，check 必须收下。
    #[test]
    fn check_accepts_app_saved_config_with_search_mode_object() {
        let root = test_root();
        seed_valid(&root);
        let output = run(&root, "check -app").expect("app-saved config must pass");
        assert!(output.contains("校验通过"), "{output}");
    }

    /// 反向：把 searchMode 写成裸字符串必须报错，且指向 searchMode。
    #[test]
    fn check_rejects_bare_string_search_mode() {
        let root = test_root();
        seed_valid(&root);
        let mut broken = valid_app_config(&root.join("llm-workspace"));
        broken["searchMode"] = serde_json::json!("auto");
        write_json(&root.join("app_config.json"), &broken);
        let err = run(&root, "check -app").expect_err("bare string searchMode must fail");
        assert!(err.contains("searchMode"), "{err}");
    }

    #[test]
    fn check_accepts_legacy_ui_size_scale_preset() {
        let root = test_root();
        seed_valid(&root);
        let mut legacy = valid_app_config(&root.join("llm-workspace"));
        legacy["uiSizeScale"] = serde_json::json!("large");
        write_json(&root.join("app_config.json"), &legacy);
        run(&root, "check -app").expect("legacy preset must pass");

        let mut broken = valid_app_config(&root.join("llm-workspace"));
        broken["uiSizeScale"] = serde_json::json!(true);
        write_json(&root.join("app_config.json"), &broken);
        let err = run(&root, "check -app").expect_err("bool uiSizeScale must fail");
        assert!(err.contains("uiSizeScale"), "{err}");
    }

    /// 供应商文件：models 必须是「模型名 → 模型对象」的 map。
    /// 写成旧版数组要明确报出来——那是配置 JSON 化之前的形态，手改回去等于把模型 id 又请回来。
    #[test]
    fn check_rejects_provider_models_array() {
        let root = test_root();
        seed_valid(&root);
        let mut legacy = valid_provider_files()[0].1.clone();
        legacy["models"] = serde_json::json!([{ "model": "demo-model" }]);
        write_json(&root.join("providers").join("provider-a.json"), &legacy);
        let err = run(&root, "check").expect_err("models array must fail");
        assert!(err.contains("provider-a.json"), "{err}");
        assert!(err.contains("map"), "{err}");
    }

    /// 供应商文件：缺 kind 就没法判断这是 api / image / search 哪一种，必须报。
    #[test]
    fn check_rejects_provider_without_kind() {
        let root = test_root();
        seed_valid(&root);
        let mut broken = valid_provider_files()[0].1.clone();
        let object = broken.as_object_mut().expect("provider object");
        object.remove("kind");
        write_json(&root.join("providers").join("provider-a.json"), &broken);
        let err = run(&root, "check").expect_err("missing kind must fail");
        assert!(err.contains("kind"), "{err}");
    }

    /// 供应商文件：id 与文件名不一致时要报——文件按 id 落盘，两边不同名时下次保存会把
    /// 这份文件当多余文件清掉。
    #[test]
    fn check_rejects_provider_id_mismatching_file_name() {
        let root = test_root();
        seed_valid(&root);
        let mut broken = valid_provider_files()[0].1.clone();
        broken["id"] = serde_json::json!("provider-renamed");
        write_json(&root.join("providers").join("provider-a.json"), &broken);
        let err = run(&root, "check").expect_err("id mismatch must fail");
        assert!(err.contains("不一致"), "{err}");
    }

    /// search 供应商的身份是 id：`SearchEngineConfig` 只有 id / api_keys / api_key，
    /// 没有 name。reload 校验必须放行这种真实文件，否则五份搜索引擎全被「缺少 name」拦下。
    #[test]
    fn search_provider_without_name_should_pass_probe() {
        let root = test_root();
        // 不依赖通用种子里那份 exa：种子以后补字段时，这条用例不会跟着失效。
        write_json(
            &root.join("app_config.json"),
            &valid_app_config(&root.join("llm-workspace")),
        );
        write_json(
            &root.join("providers").join("exa.json"),
            &serde_json::json!({
                "kind": "search",
                "id": "exa",
                "apiKeys": []
            }),
        );
        run(&root, "check").expect("search provider without name must pass");
    }

    /// search 的豁免不能扩散：api / image 没有 name 仍然要报。
    #[test]
    fn api_and_image_provider_without_name_should_fail_probe() {
        for (file, kind) in [("provider-a", "api"), ("image-provider", "image")] {
            let root = test_root();
            seed_valid(&root);
            let mut broken = valid_provider_files()
                .into_iter()
                .find(|(id, _)| *id == file)
                .expect("provider seed")
                .1;
            broken
                .as_object_mut()
                .expect("provider object")
                .remove("name");
            write_json(&root.join("providers").join(format!("{file}.json")), &broken);
            let err = run(&root, "check").expect_err("missing name must fail");
            assert!(
                err.contains("name"),
                "{kind} 供应商缺 name 必须报：{err}"
            );
        }
    }

    /// 人格上的外部智能体：`external` 的形状错必须在这一屏就报出来。
    ///
    /// 不报的后果是「手写类型错的字段 → check 通过 → 加载时整条人格被当成坏条静默跳过」，
    /// 而用户不会去看加载日志。
    #[test]
    fn check_rejects_agent_with_wrong_typed_external() {
        let root = test_root();
        seed_valid(&root);
        let agent_path = root
            .join("config")
            .join("agents")
            .join("agent-external.json");
        let mut agent = serde_json::json!({
            "id": "agent-external",
            "name": "外部智能体",
            "systemPrompt": "p",
        });

        // 形状正确必须先通过：这道门要拦坏配置，不能顺手误伤好配置。
        agent["external"] = serde_json::json!({ "backend": "acp", "program": "gemini" });
        write_json(&agent_path, &agent);
        run(&root, "check -agent").expect("形状正确的外部智能体必须通过");

        // 空对象也是合法形状：主程序把「没有 backend」归一成内置智能体。
        agent["external"] = serde_json::json!({});
        write_json(&agent_path, &agent);
        run(&root, "check -agent").expect("空 external 等于内置智能体，不该报错");

        // backend 写成数字：形状错，必须在这一屏报出来。
        agent["external"] = serde_json::json!({ "backend": 123 });
        write_json(&agent_path, &agent);
        let err = run(&root, "check -agent").expect_err("类型错的 external 必须让 check 失败");
        assert!(err.contains("external"), "{err}");
        assert!(err.contains("agent-external.json"), "{err}");
    }

    /// 外部智能体住在 `config/external_agents/`：check 必须一起校验。
    /// 不覆盖那个目录的话，手改坏了没人报，而读侧只是静默跳过——用户会以为「文件在、只是没生效」。
    #[test]
    fn check_covers_external_agents_dir() {
        let root = test_root();
        seed_valid(&root);
        let external_dir = root.join("config").join("external_agents");
        fs::create_dir_all(&external_dir).expect("create external dir");

        // 正常的外部智能体必须通过：这道门拦坏配置，不能误伤好配置。
        write_json(
            &external_dir.join("agent-ext.json"),
            &serde_json::json!({
                "id": "agent-ext",
                "name": "外部",
                "systemPrompt": "",
                "external": { "backend": "acp", "program": "gemini" },
            }),
        );
        run(&root, "check -agent").expect("外部智能体目录里的正常条目必须通过");

        // 缺 external 的条目：读侧会静默跳过，check 必须报出来。
        write_json(
            &external_dir.join("agent-misplaced.json"),
            &serde_json::json!({
                "id": "agent-misplaced",
                "name": "放错了",
                "systemPrompt": "p",
            }),
        );
        let err = run(&root, "check -agent").expect_err("外部智能体目录里缺 external 必须报");
        assert!(err.contains("agent-misplaced.json"), "{err}");
        assert!(err.contains("external"), "{err}");
        fs::remove_file(external_dir.join("agent-misplaced.json")).expect("清理放错的条目");

        // 同一个 id 同时出现在两个目录：运行时按 id 合并，会静默丢掉一个。
        write_json(
            &external_dir.join("a.json"),
            &serde_json::json!({
                "id": "a",
                "name": "外部 A",
                "systemPrompt": "",
                "external": { "backend": "acp" },
            }),
        );
        let err = run(&root, "check -agent").expect_err("跨目录重复 id 必须报");
        assert!(err.contains("重复"), "{err}");
    }

    /// 阻断 2 的守门用例：商店装出来的 MCP 文件（name + definitionJson）必须能过，    /// 且 id 是文件名 stem —— 用显示名去找必须失败。
    #[test]
    fn check_accepts_store_installed_mcp_file_by_file_stem() {
        let root = test_root();
        seed_valid(&root);
        let stem = seed_store_installed_mcp(&root);

        let output =
            run(&root, &format!("check -mcp {stem}")).expect("store-installed mcp must pass");
        assert!(output.contains(&format!("{stem}.json")), "{output}");

        // 显示名不是 id：按显示名找必须找不到，否则模型会写出 policies/<显示名>.json。
        let err = run(&root, "check -mcp \"Playwright MCP\"").expect_err("display name is not id");
        assert!(err.contains("找不到定义"), "{err}");
    }

    /// 界面保存的那种外壳（mcpServers 包一层）同样要过。
    #[test]
    fn check_accepts_ui_saved_mcp_file() {
        let root = test_root();
        seed_valid(&root);
        let servers = root.join("llm-workspace").join("mcp").join("servers");
        fs::create_dir_all(&servers).expect("create servers dir");
        fs::write(
            servers.join("mcp-1700000000000.json"),
            "{\"mcpServers\":{\"Tavily\":{\"type\":\"streamable-http\",\"url\":\"https://example.com/mcp\"}}}",
        )
        .expect("write server");
        let output = run(&root, "check -mcp mcp-1700000000000").expect("ui-saved mcp must pass");
        assert!(output.contains("mcp-1700000000000.json"), "{output}");
    }

    /// 写一份只含 definitionJson 外壳的 MCP 文件（商店安装形态）。
    fn write_mcp_definition_file(root: &Path, stem: &str, definition: &str) -> PathBuf {
        let servers = root.join("llm-workspace").join("mcp").join("servers");
        fs::create_dir_all(&servers).expect("create servers dir");
        let payload = serde_json::json!({
            "name": "demo",
            "definitionJson": definition,
        });
        let path = servers.join(format!("{stem}.json"));
        fs::write(&path, serde_json::to_vec_pretty(&payload).expect("serialize"))
            .expect("write server");
        path
    }

    /// 界面「新增连接器」的默认模板（`src/features/config/views/config-tabs/McpTab.vue`
    /// 的 `addServer()` 种子值）：没有 definitionJson，整个文件对象就是单服务直接字段形态。
    #[test]
    fn check_accepts_ui_new_connector_template() {
        let root = test_root();
        seed_valid(&root);
        let servers = root.join("llm-workspace").join("mcp").join("servers");
        fs::create_dir_all(&servers).expect("create servers dir");
        fs::write(
            servers.join("mcp-new-connector.json"),
            "{
  \"name\": \"mcp-server\",
  \"transport\": \"stdio\",
  \"command\": \"npx\",
  \"args\": [\"-y\", \"@upstash/context7-mcp\"]
}",
        )
        .expect("write server");
        let output = run(&root, "check -mcp mcp-new-connector")
            .expect("ui default connector template must pass");
        assert!(output.contains("mcp-new-connector.json"), "{output}");
    }

    /// 真机 app_config 里那几条 `[[mcpServers]]` 的 definitionJson 是根级命名集合。
    #[test]
    fn check_accepts_root_named_collection_definition() {
        let root = test_root();
        seed_valid(&root);
        write_mcp_definition_file(
            &root,
            "mcp-1771896035612",
            "{\"Tavily\":{\"args\":[\"-y\",\"tavily-mcp\"],\"command\":\"npx\",\"env\":{\"TAVILY_API_KEY\":\"k\"}}}",
        );
        let output = run(&root, "check -mcp mcp-1771896035612")
            .expect("root named collection must pass");
        assert!(output.contains("mcp-1771896035612.json"), "{output}");
    }

    /// `mcpServers` 是数组时也要展开。
    #[test]
    fn check_accepts_mcp_servers_array_definition() {
        let root = test_root();
        seed_valid(&root);
        write_mcp_definition_file(
            &root,
            "mcp-array-shell",
            "{\"mcpServers\":[{\"name\":\"a\",\"command\":\"npx\"},{\"name\":\"b\",\"url\":\"https://example.com/mcp\"}]}",
        );
        let output = run(&root, "check -mcp mcp-array-shell").expect("mcpServers array must pass");
        assert!(output.contains("mcp-array-shell.json"), "{output}");
    }

    /// 根级数组形态。
    #[test]
    fn check_accepts_root_array_definition() {
        let root = test_root();
        seed_valid(&root);
        write_mcp_definition_file(
            &root,
            "mcp-root-array",
            "[{\"name\":\"a\",\"command\":\"npx\"},{\"name\":\"b\",\"url\":\"https://example.com/mcp\"}]",
        );
        let output = run(&root, "check -mcp mcp-root-array").expect("root array must pass");
        assert!(output.contains("mcp-root-array.json"), "{output}");
    }

    /// 根级命名集合里某条定义没有 command 也没有 url，仍要报错——展开之后照样逐条校验。
    #[test]
    fn check_rejects_named_collection_entry_without_transport() {
        let root = test_root();
        seed_valid(&root);
        write_mcp_definition_file(
            &root,
            "mcp-broken",
            "{\"broken\":{\"args\":[\"-y\"]}}",
        );
        let err = run(&root, "check -mcp mcp-broken").expect_err("missing transport must fail");
        assert!(err.contains("服务至少要给"), "{err}");
    }

    /// id 含中文或点号时，写入侧会清洗成 `_`；check 要按同一规则找文件。
    #[test]
    fn check_resolves_mcp_id_with_sanitized_filename() {
        let root = test_root();
        seed_valid(&root);
        let servers = root.join("llm-workspace").join("mcp").join("servers");
        fs::create_dir_all(&servers).expect("create servers dir");
        // sanitize_mcp_server_id("中文.名") 全被替换成下划线后 trim 成空，兜底 mcp_server。
        fs::write(
            servers.join("mcp_server.json"),
            "{\"mcpServers\":{\"x\":{\"url\":\"https://example.com/mcp\"}}}",
        )
        .expect("write server");
        let output = run(&root, "check -mcp \"中文.名\"").expect("sanitized id must resolve");
        assert!(output.contains("mcp_server.json"), "{output}");
    }

    /// `mode = "fixed"` 配空 engineId：应用侧只要求字段在场，check 不额外收紧。
    #[test]
    fn check_accepts_fixed_search_mode_with_empty_engine_id() {
        let root = test_root();
        seed_valid(&root);
        let mut config = valid_app_config(&root.join("llm-workspace"));
        config["searchMode"] = serde_json::json!({ "mode": "fixed", "engineId": "" });
        write_json(&root.join("app_config.json"), &config);
        run(&root, "check -app").expect("empty engineId must pass");

        let mut missing = valid_app_config(&root.join("llm-workspace"));
        missing["searchMode"] = serde_json::json!({ "mode": "fixed" });
        write_json(&root.join("app_config.json"), &missing);
        let err = run(&root, "check -app").expect_err("missing engineId must fail");
        assert!(err.contains("engineId"), "{err}");
    }

    #[test]
    fn check_reports_missing_app_config() {
        let root = test_root();
        let err = run(&root, "check -app").expect_err("missing app config must fail");
        assert!(err.contains("配置文件不存在"), "{err}");
        let err = run(&root, "reload").expect_err("reload must fail without app config");
        assert!(err.contains("配置文件不存在"), "{err}");
        assert!(!err.contains("workspaceReloadRequest"), "{err}");
    }

    #[test]
    fn reload_rejects_extra_arguments() {
        let root = test_root();
        seed_valid(&root);
        let err = run(&root, "reload -app").expect_err("reload takes no argument");
        assert!(err.contains("不接受参数"), "{err}");
    }

    #[test]
    fn check_passes_on_valid_files() {
        let root = test_root();
        seed_valid(&root);
        let output = run(&root, "check").expect("check should pass");
        assert!(output.contains("校验通过"), "{output}");
        assert!(output.contains("app_config.json"), "{output}");
        assert!(output.contains("provider-a.json"), "{output}");
        // 列出来的是真实文件路径，分隔符随平台走，断言只关心列出了 agents 目录下的文件。
        assert!(
            output.replace('\\', "/").contains("config/agents/"),
            "{output}"
        );
    }

    #[test]
    fn check_failure_blocks_reload() {
        let root = test_root();
        fs::write(root.join("app_config.json"), "{\"hotkey\": \"Alt+·\",\n").expect("write");
        let err = run(&root, "reload").expect_err("reload must fail on invalid config");
        assert!(err.contains("校验未通过"), "{err}");
        assert!(!err.contains("workspaceReloadRequest"), "{err}");
    }

    #[test]
    fn reload_scope_covers_mcp_skills_agents() {
        let root = test_root();
        seed_valid(&root);
        let output = run(&root, "reload").expect("reload should pass");
        assert!(output.contains("workspaceReloadRequest"), "{output}");
        assert!(output.contains("\"mcp\"") && output.contains("\"skills\""), "{output}");
        assert!(output.contains("\"privateAgents\"") && output.contains("\"agents\""), "{output}");
    }

    #[test]
    fn removed_commands_return_migration_hint() {
        let root = test_root();
        seed_valid(&root);
        for command in [
            "agent ls",
            "mcp ls",
            "skill ls",
            "store search pdf",
            "approot",
            "update",
            "delete",
            "enable",
            "disable",
            "new",
        ] {
            let err = run(&root, command).expect_err(command);
            assert!(err.contains("已废除") || err.contains("已从 config 工具面移除"), "{command}: {err}");
            assert!(err.contains("help"), "{command}: {err}");
        }
        let err = run(&root, "wat").expect_err("unknown command");
        assert!(err.contains("未知命令"), "{err}");
    }
}
