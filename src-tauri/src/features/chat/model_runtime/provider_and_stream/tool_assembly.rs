fn tool_manifest_item(
    source: &str,
    name: &str,
    enabled: bool,
    attached: bool,
    reason: Option<String>,
) -> Value {
    serde_json::json!({
        "source": source,
        "name": name,
        "enabled": enabled,
        "attached": attached,
        "reason": reason
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CachedRuntimeToolSource {
    Builtin,
    Mcp {
        server_id: String,
        server_name: String,
        runtime_tool_name: String,
    },
}

#[derive(Debug, Clone)]
struct CachedRuntimeToolSchema {
    source: CachedRuntimeToolSource,
    definition: ProviderToolDefinition,
    compatibility_error: Option<String>,
}

impl CachedRuntimeToolSchema {
    fn builtin(definition: ProviderToolDefinition) -> Self {
        Self {
            source: CachedRuntimeToolSource::Builtin,
            definition,
            compatibility_error: None,
        }
    }

    fn mcp(
        server_id: &str,
        server_name: &str,
        runtime_tool_name: &str,
        compatibility_error: Option<String>,
        definition: ProviderToolDefinition,
    ) -> Self {
        Self {
            source: CachedRuntimeToolSource::Mcp {
                server_id: server_id.to_string(),
                server_name: server_name.to_string(),
                runtime_tool_name: runtime_tool_name.to_string(),
            },
            definition,
            compatibility_error,
        }
    }

    /// 权限名单里该工具的唯一身份：模型实际调用名。
    fn permission_name(&self) -> &str {
        self.definition.name.trim()
    }

    fn source_label(&self) -> String {
        match &self.source {
            CachedRuntimeToolSource::Builtin => "builtin".to_string(),
            CachedRuntimeToolSource::Mcp { server_id, .. } => format!("mcp:{server_id}"),
        }
    }
}

fn tool_schema_cache_store() -> &'static Mutex<Option<Vec<CachedRuntimeToolSchema>>> {
    static STORE: OnceLock<Mutex<Option<Vec<CachedRuntimeToolSchema>>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(None))
}

fn cached_tool_to_manifest_item(tool: &CachedRuntimeToolSchema) -> Value {
    tool_manifest_item(
        &tool.source_label(),
        &tool.definition.name,
        true,
        true,
        None,
    )
}

fn runtime_tool_names_for_log(tool_assembly: &RuntimeToolAssembly) -> Option<Value> {
    let mut names = Vec::<String>::new();
    for item in &tool_assembly.tool_manifest {
        let Some(name) = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let attached = item.get("attached").and_then(Value::as_bool).unwrap_or(true);
        if enabled && attached && !names.iter().any(|existing| existing == name) {
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        return None;
    }
    Some(Value::Array(
        names
            .into_iter()
            .map(|name| serde_json::json!({ "name": name }))
            .collect(),
    ))
}

fn windows_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        WINDOWS_TOOL_NAME,
        "窗口管理工具。入参只有 script:string，一行一个动作。\n可用语法：\nlist windows\nactivate window id=<windowId>\n参数说明：id 支持十进制或 0x 前缀十六进制（与控件树返回的 windowId 一致）。\n规则：list windows 返回全部可见顶层窗口（含当前应用自身，标题/进程ID/位置/最小化/聚焦状态）；activate window 会把目标窗口还原并切换到前台（ok=false 表示未激活，可先 list windows 复核 windowId 与窗口状态再重试，或改用聚焦方式），切换后可配合 operate 的 screenshot focused_window 截取该窗口。\n平台说明：Windows 全量枚举可见窗口（windowId 是窗口句柄）；Linux（X11）经 EWMH 枚举、xcb 激活，Wayland 下原生窗口不可见、激活不生效；macOS 经 CGWindowList 枚举、AXUIElement+NSRunningApplication 激活，控件树与激活需在系统设置中授予辅助功能权限，窗口标题需屏幕录制权限。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "script": {
                    "type": "string",
                    "description": "窗口管理脚本文本，一行一个动作。"
                },
                "timeout_ms": {
                    "type": "integer",
                    "minimum": 1,
                    "default": 60000,
                    "description": "本次窗口管理工具调用的超时时间，单位毫秒；未指定时默认 60000ms。"
                }
            },
            "required": ["script"]
        }),
    )
}

fn operate_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        OPERATE_TOOL_NAME,
        "统一桌面脚本工具。script 一行一个动作，按顺序执行，遇错即停。\n何时用：目标程序或界面没有可用 API/CLI 接口、只能靠鼠标点击、键盘输入、剪贴板或桌面截图完成操作时使用。\n何时不用：能用 exec、read、write、update 等专用工具完成的文件读写、代码修改或命令执行，不要走桌面脚本；仅列举或激活顶层窗口优先用 windows，不要用 operate。\n代价：前台操作会抢占鼠标键盘焦点并可能改变用户桌面状态，截图编码与 UI 轮询耗时明显高于命令行工具，失败重试也会额外消耗轮次与重试预算（retry 0~3）。\n\n可选入参：retry（输入步骤失败重试 0~3 次）、restore_focus（结束切回执行前的前台）、timeout_ms。\n动作：\nmouse <button> click @x,y [repeat=n] [delay=s] [pre_delay=s] [press=s] [verify=true]\nmouse <button> drag @x1,y1 @x2,y2 [duration=s] [pre_delay=s]\nmouse <button> down|up [pre_delay=s]\nmouse scroll_up|scroll_down|scroll_left|scroll_right [repeat=n] [delay=s] [pre_delay=s]\nmouse move @x,y [pre_delay=s]\nw = app \"窗口名\"\nw click \"名\"|@x,y [repeat=n] [dblclick=true] [pre_delay=s] [post_delay=s]\nw setvalue \"名\" = \"内容\" [pre_delay=s] [post_delay=s] [verify=true]\nw getvalue \"名\"\nw scroll_up|scroll_down|scroll_left|scroll_right \"名\"|@x,y [repeat=n] [delay=s] [pre_delay=s] [post_delay=s]\nw key <combo> [repeat=n] [delay=s] [pre_delay=s] [post_delay=s]\nkey <combo> [repeat=n] [delay=s] [pre_delay=s] [press=s] [verify=true]\ntext \"内容\" [repeat=n] [delay=s] [pre_delay=s] [verify=true]\nwait <seconds>\nwait until window|element \"值\" [timeout=s] [target=<id|\"标题\">]\nwindow list\nwindow activate <id|\"标题\">\nclipboard read\nclipboard write \"内容\"\nscreenshot [focused_window|window_id=<id>|window=\"名\"|monitor=<id>] [region=@x,y,w,h] [elements=true] [text=true] [save=\"绝对路径\"] [quality=1..100] [max_pixels=n] [grid=列x行]\n\n坐标：虚拟桌面绝对物理像素，必须整数；主屏左上角为 (0,0)，副屏在主屏左/上方时坐标为负；小数或越界直接报错。\n选项：button=left|right|middle|back|forward（mouse down|up 只按下/释放，不移动光标）；combo 用 + 连接按键，如 Control+L；repeat=1~100；delay/pre_delay/post_delay/press/duration=0~300 秒；dblclick=true 走后台双击；save 必须绝对路径；quality 默认 75；max_pixels 取 40000~100000000，不给即全尺寸；grid=列x行（每项 2~32）在图上画等分灰色参考线，靠肉眼估位置时才开，默认不画；参考线会一并写入 save 指定的文件，且不同 grid 会让同一画面重新发送（内容哈希变化，不去重）；region 必须完整落在一块显示器内，跨显示器分次截图；monitor 仅 screenshot 可用，截取指定显示器全屏（0 起）；windowId 支持十进制或 0x；clipboard 仅 Windows 可用。\ntarget=<windowId|\"标题\"> 声明本条前台动作的目标窗口；未声明时直接注入当前前台，不校验。focus 仅在声明 target 时生效：verify（默认）不激活、前台不符即失败；best_effort 尝试激活、失败继续；strict 激活失败即中止。\n禁止名单：命中用户配置的标题子串时，输入动作与窗口激活直接失败；截图、等待、窗口列举不受影响。\n窗口引用：优先标题子串、其次进程名，需唯一命中，否则报错并列出候选；也可用十进制或 0x 的 windowId。w = app \"名\" 声明的变量仅本次调用内有效。\nverify=true：mouse click / key / text 附带当前前台确认，w setvalue 读回比对；只进摘要，不改变成败。\nwait until：window \"标题\" 等可见窗口出现；element \"名称\" 等目标窗口（未给 target 时用当前前台）内可交互元素出现；每 200ms 轮询，timeout 默认 30 秒。\n响应：ok；steps（line/kind/summary/ok/savedPath）；failure（line/message/focusFailed）；warnings（环境提示，如 DPI 感知未生效导致坐标可能偏移）；windows（window list 结果，windowId/title/processName/focused/minimized）；screenshots（本次截取的每张图，含 line/mode/bounds/savedPath；图片作为用户消息转发，画面与上次相同则 dedup=true 不重复传）；latestScreenshot（最后一张图的 mode/width/height/bounds/tree；bounds 是该图对应的屏幕矩形，图被 max_pixels 缩小过时按 bounds 与 width/height 的比例把图内位置换算成屏幕坐标）。中途失败时 steps 保留已完成步骤，可从失败行重试；timeout_ms 超时在步骤之间中断。\nmouse click 的步骤摘要附带该坐标命中的元素（controlType 与 name）。\nw 动作（后台执行，不抢焦点、不移动光标，仅 Windows）：元素按名寻址、每次新鲜扫描，需唯一命中；找不到或命中多个会列出候选，可换更具体的名或改用 w click @x,y 兜底。结果 method 字段为 invoke/valuepattern/scrollpattern 时按 UIA 模式投递，为 postmessage 时已退化为坐标投递、结果不保证。focus 字段报告动作后窗口内焦点去向，setvalue/key 后用它确认焦点位置。post_delay 等待 UI 响应后再返回。\n控件树（elements=true 时在 latestScreenshot.tree）：元素含 windowId/windowTitle/controlType/name/x/y/width/height/focused，坐标与 @x,y 同源；区域外已过滤。focused_window 只扫聚焦窗口；window_id=<id> 扫指定后台窗口；region 只扫该区域；desktop 扫全部可见窗口（元素多）。text=true 额外带非交互文本标签，元素上限 500。平台：Windows 用 UIA；Linux（X11）用 AT-SPI2，Wayland 下为空；macOS 用 AXUIElement，需辅助功能权限。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "script": {
                    "type": "string",
                    "description": "桌面脚本文本，一行一个动作。"
                },
                "timeout_ms": {
                    "type": "integer",
                    "minimum": 1,
                    "default": 300000,
                    "description": "本次桌面脚本工具调用的超时时间，单位毫秒；未指定时默认 300000ms。长时间 wait 或自动化脚本应显式传入足够大的值。"
                },
                "retry": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": 3,
                    "default": 0,
                    "description": "单步重试预算：每个输入步骤失败时最多重试次数（0~3，默认0）。瞬态失败（焦点竞争、加载慢）可设 1~3。"
                },
                "restore_focus": {
                    "type": "boolean",
                    "default": false,
                    "description": "执行后焦点恢复：为 true 时脚本结束后把前台切回执行前的窗口（默认 false）。"
                }
            },
            "required": ["script"]
        }),
    )
}

fn read_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        READ_TOOL_NAME,
        "读取本地文档内容。支持文本、代码、PDF 与 Office 文件；path 必须是绝对路径；对文本、代码、Office 等非 PDF 内容，offset 表示跳过行，limit 表示返回行数；对 PDF 则代表页。图片、音频、视频请改用 read_media。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "要读取的本地文件绝对路径。"
                },
                "offset": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "跳过数，默认从 0 开始。"
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "返回数。"
                }
            },
            "required": ["path"]
        }),
    )
}

fn read_media_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        READ_MEDIA_TOOL_NAME,
        "解析本地图片、音频或视频。图片在当前模型支持图片输入时始终直接返回原图（图片随结果一起提供给当前模型观察）；音频、视频不直接返回文件，而是由多模态分析模型生成文字描述，description 决定这次分析看什么、听什么——不填就退成通用概括，结果往往不对题。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "要解析的本地媒体文件绝对路径。"
                },
                "description": {
                    "type": "string",
                    "description": "解析侧重点，例如要看什么、听什么、提取什么。图片会随原图一并作为提示透传；音频、视频靠它引导分析模型，留空时只给通用提示、结果常常不对题。除非用户没给任何线索，否则应当填写。"
                }
            },
            "required": ["path"]
        }),
    )
}

const OPERATE_TOOL_DEFAULT_TIMEOUT_MS: u64 = 300_000;
const READ_MEDIA_IMAGE_TOOL_TIMEOUT_SECS: u64 = 90;
const READ_MEDIA_AUDIO_TOOL_TIMEOUT_SECS: u64 = 4 * 60;
const READ_MEDIA_VIDEO_TOOL_TIMEOUT_SECS: u64 = 10 * 60;

fn operate_tool_timeout_override(args_json: &str) -> std::time::Duration {
    let timeout_ms = parse_runtime_tool_args::<OperateRequest>(args_json)
        .ok()
        .and_then(|args| args.timeout_ms)
        .unwrap_or(OPERATE_TOOL_DEFAULT_TIMEOUT_MS)
        .max(1);
    std::time::Duration::from_millis(timeout_ms)
}

const WINDOWS_TOOL_DEFAULT_TIMEOUT_MS: u64 = 60_000;

fn windows_tool_timeout_override(args_json: &str) -> std::time::Duration {
    let timeout_ms = parse_runtime_tool_args::<WindowsRequest>(args_json)
        .ok()
        .and_then(|args| args.timeout_ms)
        .unwrap_or(WINDOWS_TOOL_DEFAULT_TIMEOUT_MS)
        .max(1);
    std::time::Duration::from_millis(timeout_ms)
}

fn read_media_tool_timeout_override(args_json: &str) -> std::time::Duration {
    let media_type = parse_runtime_tool_args::<ReadMediaToolArgs>(args_json)
        .ok()
        .and_then(|args| detect_read_media_type(std::path::Path::new(args.path.trim())));
    let timeout_secs = match media_type {
        Some(ReadMediaDetectedType::Audio) => READ_MEDIA_AUDIO_TOOL_TIMEOUT_SECS,
        Some(ReadMediaDetectedType::Video) => READ_MEDIA_VIDEO_TOOL_TIMEOUT_SECS,
        Some(ReadMediaDetectedType::Image) | None => READ_MEDIA_IMAGE_TOOL_TIMEOUT_SECS,
    };
    std::time::Duration::from_secs(timeout_secs)
}

fn build_global_tool_schema_cache(state: &AppState) -> Vec<CachedRuntimeToolSchema> {
    let preview_session_id = "__tool_schema_cache__".to_string();
    let _preview_api_id = "__tool_schema_cache__".to_string();
    let preview_agent_id = DEFAULT_AGENT_ID.to_string();
    let preview_memory_context = build_memory_agent_context(&preview_agent_id, false, true)
        .unwrap_or(MemoryAgentContext {
            owner_agent_id: None,
            effective_agent_id: preview_agent_id.clone(),
            private_memory_enabled: false,
            recall_enabled: true,
        });
    let builtin_definitions = vec![
        BuiltinFetchTool { app_state: state.clone() }.provider_tool_definition(),
        BuiltinWebSearchTool {
            app_state: state.clone(),
            session_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinRememberTool {
            app_state: state.clone(),
            memory_context: preview_memory_context.clone(),
        }
        .provider_tool_definition(),
        BuiltinRecallTool {
            app_state: state.clone(),
            memory_context: preview_memory_context,
        }
        .provider_tool_definition(),
        operate_provider_tool_definition(),
        windows_provider_tool_definition(),
        read_provider_tool_definition(),
        read_media_provider_tool_definition(),
        code_execution_provider_tool_definition(),
        BuiltinTerminalExecTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinServerTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinConfigTool {
            app_state: state.clone(),
        }
        .provider_tool_definition(),
        BuiltinAutomationTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinWriteFileTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinDeleteFileTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinUpdateFileTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinMoveFileTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            executor_agent_id: String::new(),
        }
        .provider_tool_definition(),
        BuiltinPlanTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTodoTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinKanbanListTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinKanbanUpsertTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinKanbanSetPlanTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinQuestionTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinWrapUpTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinCreateGoalTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinUpdateGoalTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinGetSessionTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinBackgroundTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinInformSessionTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamInfoTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamCandidatesTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamRecruitTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamSendTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamDismissMemberTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamReadTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamModelTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTeamReportTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinSubmitDiscussionTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinTimerTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinDeepRecallTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            source_agent_id: preview_agent_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinDeepRecallSearchTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            agent_id: preview_agent_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinDeepRecallContextTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            agent_id: preview_agent_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinDelegateTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            source_agent_id: preview_agent_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinMemeTool {
            app_state: state.clone(),
            agent_id: preview_agent_id,
        }
        .provider_tool_definition(),
        BuiltinImageGenerateTool { app_state: state.clone() }.provider_tool_definition(),
        BuiltinImageEditTool { app_state: state.clone() }.provider_tool_definition(),
        BuiltinImageToVideoTool { app_state: state.clone() }.provider_tool_definition(),
        BuiltinQqGroupTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            turn: RemoteImToolTurn::default(),
        }.provider_tool_definition(),
        BuiltinQqChannelTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
            turn: RemoteImToolTurn::default(),
        }.provider_tool_definition(),
        BuiltinContactSendFilesTool {
            app_state: state.clone(),
            session_id: preview_session_id.clone(),
        }
        .provider_tool_definition(),
        BuiltinMarkChapterTool {
            app_state: state.clone(),
            session_id: preview_session_id,
        }
        .provider_tool_definition(),
        gettool_provider_tool_definition(),
    ];
    let mut definitions = builtin_definitions
        .into_iter()
        .map(CachedRuntimeToolSchema::builtin)
        .collect::<Vec<_>>();

    // 内置浏览器工具面（7 条）在 MCP 段之前并入 builtin_definitions 同一清单，
    // 走同一条可见性过滤（策略表 LocalConversation 档）。
    for definition in browser_tool_definitions() {
        definitions.push(CachedRuntimeToolSchema::builtin(definition));
    }

    match load_workspace_mcp_servers(state) {
        Ok(servers) => {
            let mcp_tools = servers
                .into_iter()
                .filter(|server| server.enabled)
                .flat_map(|server| {
                    list_tools_from_runtime(&server)
                        .into_iter()
                        .filter(|tool| tool.enabled)
                        .map(move |tool| (server.clone(), tool))
                })
                .collect::<Vec<_>>();
            for (server, tool) in mcp_tools {
                // 工具名（别名）在探测时已按规则生成：原始名带成员前缀则保持，裸名补 {成员}_ 前缀。
                // 注册、展示、AI 调用全部统一用该别名，执行时才反查 raw_tool_name 调远端。
                let provider_tool_name = tool.tool_name.clone();
                definitions.push(CachedRuntimeToolSchema::mcp(
                    &server.id,
                    &server.name,
                    &tool.tool_name,
                    tool.compatibility_error,
                    ProviderToolDefinition::new(
                        provider_tool_name,
                        tool.description,
                        tool.parameters,
                    ),
                ));
            }
        }
        Err(err) => runtime_log_warn(format!("[工具] 加载 MCP 配置失败: {err}")),
    }

    definitions
}

fn refresh_global_tool_schema_cache(state: &AppState) -> Vec<CachedRuntimeToolSchema> {
    let definitions = build_global_tool_schema_cache(state);
    match tool_schema_cache_store().lock() {
        Ok(mut guard) => {
            *guard = Some(definitions.clone());
        }
        Err(err) => runtime_log_warn(format!("[工具] 刷新失败，缓存锁已损坏: {err}")),
    }
    definitions
}

fn clear_global_tool_schema_cache() {
    match tool_schema_cache_store().lock() {
        Ok(mut guard) => {
            *guard = None;
        }
        Err(err) => runtime_log_warn(format!("[工具] 清空失败，缓存锁已损坏: {err}")),
    }
}

fn read_global_tool_schema_cache(_state: Option<&AppState>) -> Vec<CachedRuntimeToolSchema> {
    match tool_schema_cache_store().lock() {
        Ok(guard) => {
            if let Some(definitions) = guard.as_ref() {
                return definitions.clone();
            }
        }
        Err(err) => runtime_log_warn(format!("[工具] 读取失败，缓存锁已损坏: {err}")),
    }
    Vec::new()
}

const QQ_GUILD_TOOL_DENIED: &str = "远程 QQ 频道只允许获准的内置 qq_channel 查询";

#[derive(Debug, Clone, Default)]
struct RuntimeToolPolicy {
    conversation_resolved: bool,
    local_conversation: bool,
    /// 是否为本地主会话（`chat`）：比 `local_conversation` 更严，排除 side_chat。
    main_chat_conversation: bool,
    delegate_conversation: bool,
    remote_reply_delegate: bool,
    qq_tool: Option<&'static str>,
    qq_turn: Option<RemoteImToolTurn>,
    /// 与 qq_tool 独立：来源冲突、撤权时仍是远端频道轮，不能退回普通工具集。
    remote_qq_guild: bool,
    contact_send_files_allowed: bool,
    origin_scope: RuntimeToolOriginScope,
    /// 当前会话是否为 deeprecall 发起的深度回忆委托（决定检索工具是否挂载）。
    deep_recall_delegate: bool,
    /// 浏览器实例键：每个主会话取自己的 id，在役队员取队长会话 id（与队长共用页面）；
    /// `None` 表示不授浏览器工具。
    browser_instance_key: Option<String>,
}

impl RuntimeToolPolicy {
    fn from_conversation(conversation: Option<&Conversation>) -> Self {
        let Some(conversation) = conversation else {
            return Self::default();
        };
        Self {
            conversation_resolved: true,
            local_conversation: conversation_is_local_normal_chat(conversation),
            main_chat_conversation: conversation_is_local_main_chat(conversation),
            delegate_conversation: conversation_is_delegate(conversation),
            origin_scope: if conversation_is_local_normal_chat(conversation) {
                RuntimeToolOriginScope::Local
            } else if conversation_is_remote_im_contact(conversation) {
                RuntimeToolOriginScope::RemoteUnknown
            } else {
                RuntimeToolOriginScope::Unknown
            },
            ..Self::default()
        }
    }

    fn tool_unavailable_reason(&self, tool_name: &str) -> Option<String> {
        if self.remote_qq_guild && tool_name != "qq_channel" {
            return Some(QQ_GUILD_TOOL_DENIED.to_string());
        }
        if matches!(tool_name, "qq_group" | "qq_channel") && self.qq_tool != Some(tool_name) {
            return Some(format!("{tool_name} 不适用于当前绑定的 QQ 会话"));
        }
        // 浏览器工具只在「主会话 + 其名下队员」存在实例键；委托、追问、远程会话都没有。
        if BROWSER_TOOL_NAMES.contains(&tool_name) && self.browser_instance_key.is_none() {
            return Some(format!(
                "`{}` 仅在主会话及其队员会话中可用，当前会话没有可归属的浏览器实例",
                tool_name.trim()
            ));
        }
        let scope_reason = builtin_tool_runtime_unavailable_reason(
            tool_name,
            self.origin_scope,
            self.conversation_resolved,
            self.local_conversation,
            self.delegate_conversation,
            self.remote_reply_delegate,
            self.contact_send_files_allowed,
            self.deep_recall_delegate,
        );
        if scope_reason.is_some() {
            return scope_reason;
        }
        // 严判档位：仅本地主会话。追问（side_chat）与队员会话在这里被挡下，
        // 不能只靠 `local_conversation`，它把 side_chat 一并放行。
        if builtin_tool_policy(tool_name).runtime_scope
            == BuiltinToolRuntimeScope::LocalMainChatOnly
            && !self.main_chat_conversation
        {
            return Some(format!(
                "`{}` 仅在本地主会话中可用，讨论会话、队员会话与远程会话不可用",
                tool_name.trim()
            ));
        }
        None
    }
}

/// 判定委托会话是否由 deeprecall 发起：只有深度回忆委托才挂载检索工具。
fn deep_recall_delegate_conversation(state: &AppState, conversation_id: &str) -> bool {
    let delegate_id = conversation_id.trim();
    if delegate_id.is_empty() {
        return false;
    }
    match delegate_store_get_delegate(&state.data_path, delegate_id) {
        Ok(entry) => entry.kind.trim() == DELEGATE_TOOL_KIND_DEEP_RECALL,
        Err(_) => false,
    }
}

fn runtime_tool_policy_from_session(
    app_state: Option<&AppState>,
    tool_session_id: &str,
    resolve_contact_send_files: bool,
) -> RuntimeToolPolicy {
    let Some(state) = app_state else {
        return RuntimeToolPolicy::default();
    };
    let Ok(conversation_id) = goal_tool_conversation_id(tool_session_id) else {
        return RuntimeToolPolicy::default();
    };
    let (mut policy, root_conversation_id) = if let Ok(conversation_meta) =
        conversation_service_v2().get_conversation_meta(state, &conversation_id)
    {
        let conversation_kind = conversation_meta.conversation_kind.trim();
        (
            RuntimeToolPolicy {
                conversation_resolved: true,
                local_conversation: conversation_kind_is_local_chat(conversation_kind),
                main_chat_conversation: conversation_kind_is_local_main_chat(conversation_kind),
                delegate_conversation: conversation_kind == CONVERSATION_KIND_DELEGATE,
                remote_reply_delegate: delegate_session_is_remote_reply_delegate(tool_session_id)
                    && conversation_kind == CONVERSATION_KIND_REMOTE_IM_CONTACT,
                origin_scope: if conversation_kind_is_local_chat(conversation_kind) {
                    RuntimeToolOriginScope::Local
                } else if conversation_kind == CONVERSATION_KIND_REMOTE_IM_CONTACT {
                    RuntimeToolOriginScope::RemoteUnknown
                } else {
                    RuntimeToolOriginScope::Unknown
                },
                ..RuntimeToolPolicy::default()
            },
            conversation_meta.root_conversation_id,
        )
    } else {
        let conversation = delegate_runtime_thread_conversation_get(state, &conversation_id)
            .ok()
            .flatten();
        (
            RuntimeToolPolicy::from_conversation(conversation.as_ref()),
            conversation.and_then(|conversation| conversation.root_conversation_id),
        )
    };
    policy.browser_instance_key = browser_instance_key_for_conversation(state, &conversation_id);
    // 委托会话按委托记录 kind 细分：只有 deeprecall 发起的委托才挂载检索工具。
    if policy.delegate_conversation {
        policy.deep_recall_delegate = deep_recall_delegate_conversation(state, &conversation_id);
    }
    let Ok(turn) = RemoteImToolTurn::current(state, &conversation_id) else {
        // 无法读取来源时不能按普通会话开放工具。
        return RuntimeToolPolicy {
            remote_qq_guild: true,
            ..Default::default()
        };
    };
    policy.remote_qq_guild = turn.is_remote_qq_guild();
    let bound_contact = remote_im_bound_contact_for_turn(state, &conversation_id, &turn).ok();
    if let Some(RemoteImToolTarget { channel, contact, .. }) = bound_contact.as_ref() {
        policy.qq_tool = qq_enabled_tool(channel, contact);
        policy.qq_turn = policy.qq_tool.map(|_| turn);
        let resolved_scope = if policy.qq_tool == Some("qq_channel") && !policy.remote_qq_guild
            && qq_is_local_guild_turn(state, &conversation_id) {
            policy.local_conversation = true;
            RuntimeToolOriginScope::Local
        } else {
            runtime_tool_origin_scope_from_contact_type(&contact.remote_contact_type)
        };
        policy.origin_scope = if resolved_scope == RuntimeToolOriginScope::Unknown
            && policy.origin_scope == RuntimeToolOriginScope::RemoteUnknown
        {
            RuntimeToolOriginScope::RemoteUnknown
        } else {
            resolved_scope
        };
    } else if matches!(
        policy.origin_scope,
        RuntimeToolOriginScope::Unknown | RuntimeToolOriginScope::RemoteUnknown
    ) {
        let root_scope = runtime_tool_origin_scope_from_root_conversation_key(
            root_conversation_id.as_deref(),
        )
        .unwrap_or(RuntimeToolOriginScope::Unknown);
        if root_scope != RuntimeToolOriginScope::Unknown {
            policy.origin_scope = root_scope;
        }
    }
    if resolve_contact_send_files {
        policy.contact_send_files_allowed = bound_contact
            .as_ref()
            .map(|target| remote_im_contact_file_tool_enabled(&target.channel, &target.contact))
            .unwrap_or(false);
    }
    policy
}

fn runtime_tool_origin_scope_from_root_conversation_key(
    root_conversation_id: Option<&str>,
) -> Option<RuntimeToolOriginScope> {
    let root = root_conversation_id?.trim();
    let suffix = root.strip_prefix("remote_im_contact:")?;
    let contact_type = suffix.split(':').nth(1)?;
    Some(runtime_tool_origin_scope_from_contact_type(contact_type))
}

fn runtime_tool_origin_scope_from_conversation(
    state: &AppState,
    conversation: &Conversation,
) -> RuntimeToolOriginScope {
    let session_id = format!("{}::{}", conversation.agent_id, conversation.id);
    let policy = runtime_tool_policy_from_session(Some(state), &session_id, false);
    if policy.origin_scope != RuntimeToolOriginScope::Unknown {
        return policy.origin_scope;
    }
    runtime_tool_origin_scope_from_root_conversation_key(
        conversation.root_conversation_id.as_deref(),
    )
    .unwrap_or(RuntimeToolOriginScope::Unknown)
}

#[derive(Debug, Clone)]
struct ResolvedLegalRuntimeTools {
    attached: Vec<CachedRuntimeToolSchema>,
    manifest: Vec<Value>,
    /// 当前会话未挂载的内置工具及原因：get_tool 必须照此回答「不可用」，
    /// 不能因为名字在全局 schema 缓存里就回「已常驻可用」。
    builtin_unavailable_reasons: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct GetToolBuiltinState {
    available_builtins: std::collections::HashSet<String>,
    unavailable_builtin_reasons: std::collections::HashMap<String, String>,
}

fn runtime_tool_denied_reason(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    current_agent: &AgentProfile,
    runtime_policy: &RuntimeToolPolicy,
    memory_context: Option<&MemoryAgentContext>,
    tool: &CachedRuntimeToolSchema,
) -> Option<String> {
    let tool_name = tool.definition.name.trim();
    if let Some(reason) = headless_cli_tool_denied_reason(tool_name) {
        return Some(reason);
    }
    if !selected_api.enable_tools {
        return Some("当前模型未启用工具调用".to_string());
    }
    if runtime_policy.remote_qq_guild && !matches!(tool.source, CachedRuntimeToolSource::Builtin) {
        // 名字相同的 MCP 也不是内置工具。
        return Some(QQ_GUILD_TOOL_DENIED.to_string());
    }
    if let Some(reason) = runtime_policy.tool_unavailable_reason(tool_name) {
        return Some(reason);
    }
    match &tool.source {
        CachedRuntimeToolSource::Builtin => {
            if matches!(tool_name, "image_generate" | "image_edit")
                && app_config
                    .image_generation_model_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none()
            {
                return Some("未选择默认生图模型，生图工具不挂载".to_string());
            }
            if tool_name == "image_to_video"
                && app_config
                    .image_to_video_model_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none()
            {
                return Some("未选择默认生视频模型，图生视频工具不挂载".to_string());
            }
            if tool_name == "read_media" {
                // 图片可由当前对话模型直返（enable_image）；音频/视频需走多模态分析模型。
                // 任一通道可用即挂载，两者都不可用时才跳过。
                let vision_configured = app_config
                    .vision_api_config_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_some();
                if !selected_api.enable_image && !vision_configured {
                    return Some("当前模型未启用图片输入且未配置多模态分析模型，read_media 工具不挂载".to_string());
                }
            }
            if matches!(tool_name, "remember" | "recall")
                && !memory_context.map(|context| context.recall_enabled).unwrap_or(false)
            {
                return Some("当前智能体的记忆功能已关闭".to_string());
            }
            if matches!(tool_name, "remember" | "recall") && memory_context.is_none() {
                return Some("当前智能体的记忆上下文不可用".to_string());
            }
            if builtin_tool_is_fixed_system(tool_name)
                || builtin_tool_is_local_conversation_fixed(tool_name)
                || builtin_tool_is_contact_only_hidden(tool_name)
            {
                return None;
            }
            tool_restricted_by_agent_permission(current_agent, tool_name)
        }
        CachedRuntimeToolSource::Mcp { .. } => {
            let name = tool.permission_name();
            if agent_permission_allows_name(
                Some(current_agent),
                AgentPermissionCategory::McpTool,
                name,
            ) {
                None
            } else {
                Some(format!("当前智能体权限不允许 MCP 工具 `{name}`"))
            }
        }
    }
}

fn resolve_legal_runtime_tools(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    current_agent: &AgentProfile,
    runtime_policy: &RuntimeToolPolicy,
    memory_context: Option<&MemoryAgentContext>,
    discoverable_tools: &[CachedRuntimeToolSchema],
) -> ResolvedLegalRuntimeTools {
    let mut attached = Vec::<CachedRuntimeToolSchema>::new();
    let mut manifest = Vec::<Value>::new();
    let mut attached_provider_names = HashSet::<String>::new();
    let mut builtin_unavailable_reasons = std::collections::HashMap::<String, String>::new();
    for tool in discoverable_tools {
        if let Some(reason) = tool.compatibility_error.clone() {
            if matches!(tool.source, CachedRuntimeToolSource::Builtin) {
                builtin_unavailable_reasons.insert(tool.definition.name.clone(), reason.clone());
            }
            if let CachedRuntimeToolSource::Mcp {
                server_id,
                server_name,
                ..
            } = &tool.source
            {
                runtime_log_warn(format!(
                    "[工具] 跳过 服务={} 服务名={} 工具={} 原因={}",
                    server_id,
                    server_name,
                    tool.definition.name,
                    reason
                ));
            }
            manifest.push(tool_manifest_item(
                &tool.source_label(),
                &tool.definition.name,
                true,
                false,
                Some(reason),
            ));
            continue;
        }
        if let Some(reason) = runtime_tool_denied_reason(
            app_config,
            selected_api,
            current_agent,
            runtime_policy,
            memory_context,
            tool,
        ) {
            if matches!(tool.source, CachedRuntimeToolSource::Builtin) {
                builtin_unavailable_reasons.insert(tool.definition.name.clone(), reason.clone());
            }
            let manifest_source = tool.source_label();
            runtime_log_warn(format!(
                "[工具] 装配拦截 工具={} 来源={} 原因={}",
                tool.definition.name, manifest_source, reason
            ));
            manifest.push(tool_manifest_item(
                &manifest_source,
                &tool.definition.name,
                false,
                false,
                Some(reason),
            ));
            continue;
        }
        if !attached_provider_names.insert(tool.definition.name.clone()) {
            let reason = "同名工具已由更高优先级来源挂载".to_string();
            if matches!(tool.source, CachedRuntimeToolSource::Builtin) {
                builtin_unavailable_reasons.insert(tool.definition.name.clone(), reason.clone());
            }
            manifest.push(tool_manifest_item(
                &tool.source_label(),
                &tool.definition.name,
                true,
                false,
                Some(reason),
            ));
            continue;
        }
        attached.push(tool.clone());
    }
    ResolvedLegalRuntimeTools {
        attached,
        manifest,
        builtin_unavailable_reasons,
    }
}

struct AuthorizationCheckedRuntimeTool {
    inner: Arc<dyn RuntimeToolDyn>,
    app_state: AppState,
    tool_name: String,
    tool_session_id: String,
    executor_agent_id: String,
}

fn runtime_builtin_tool_authorization_error(
    state: &AppState,
    tool_name: &str,
    tool_session_id: &str,
    executor_agent_id: &str,
) -> Option<String> {
    let runtime_policy = runtime_tool_policy_from_session(
        Some(state),
        tool_session_id,
        tool_name == "contact_send_files",
    );
    if let Some(reason) = runtime_policy.tool_unavailable_reason(tool_name) {
        return Some(reason);
    }
    if !builtin_tool_is_permission_controlled(tool_name) {
        return None;
    }
    let agents = match state_read_agents_cached(state) {
        Ok(agents) => agents,
        Err(err) => return Some(format!("读取最新权限失败，已跳过本工具：{err}")),
    };
    let current_agent = agents
        .iter()
        .find(|agent| agent.id.trim() == executor_agent_id.trim());
    let Some(current_agent) = current_agent else {
        return Some("缺少当前执行智能体，受控工具已降级为不可用".to_string());
    };
    tool_restricted_by_agent_permission(current_agent, tool_name)
}

fn session_checked_tool(
    state: &AppState,
    session_id: &str,
    executor_agent_id: &str,
    inner: Arc<dyn RuntimeToolDyn>,
) -> Arc<dyn RuntimeToolDyn> {
    Arc::new(AuthorizationCheckedRuntimeTool {
        tool_name: inner.name(),
        inner,
        app_state: state.clone(),
        tool_session_id: session_id.to_owned(),
        executor_agent_id: executor_agent_id.to_owned(),
    })
}

// 旧执行器可能晚于本机轮次抵达。固定工具和 MCP 只读内存态，不为每次调用再查联系人。
fn remote_qq_guild_tool_restricted(state: &AppState, session: &str) -> bool {
    let Some(id) = delegate_session_conversation_id(session) else {
        return false;
    };
    lock_conversation_runtime_slots(state).map_or(true, |slots| {
        slots.get(&id).is_some_and(|slot| {
            slot.active_remote_im_activation_sources.iter().any(is_qq_guild_activation)
        })
    })
}

impl RuntimeToolDyn for AuthorizationCheckedRuntimeTool {
    fn name(&self) -> String {
        self.inner.name()
    }

    fn timeout_override(&self, args_json: &str) -> Option<std::time::Duration> {
        self.inner.timeout_override(args_json)
    }

    fn is_mcp_tool(&self) -> bool {
        self.inner.is_mcp_tool()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        let denied = if !self.inner.is_mcp_tool()
            && self.tool_name != ADVISE_TOOL_NAME
            && builtin_tool_requires_execution_reauthorization(&self.tool_name)
        {
            runtime_builtin_tool_authorization_error(
                &self.app_state,
                &self.tool_name,
                &self.tool_session_id,
                &self.executor_agent_id,
            )
        } else {
            remote_qq_guild_tool_restricted(&self.app_state, &self.tool_session_id)
                .then(|| QQ_GUILD_TOOL_DENIED.to_string())
        };
        if let Some(reason) = denied {
            let tool_name = self.tool_name.clone();
            return Box::pin(async move {
                Ok(ProviderToolResult::error(format!(
                    "工具 `{tool_name}` 当前不可用：{reason}"
                )))
            });
        }
        self.inner.call_json(args_json)
    }
}

/// 本轮真正可见的工具清单：读缓存 + 电脑使用总开关 + MCP 按需 + 队伍门控。
/// 装配与 token 估算共用这一份口径，过滤逻辑只能改在这里，避免两边各算一套。
fn discoverable_runtime_tools_for_session(
    state: &AppState,
    tool_session_id: &str,
) -> Vec<CachedRuntimeToolSchema> {
    let policy = runtime_tool_policy_from_session(Some(state), tool_session_id, false);
    discoverable_runtime_tools_for_policy(state, tool_session_id, &policy)
}

fn discoverable_runtime_tools_for_policy(
    state: &AppState,
    tool_session_id: &str,
    policy: &RuntimeToolPolicy,
) -> Vec<CachedRuntimeToolSchema> {
    // 先按真实来源分流，不触碰工作区或动态 MCP 缓存，也不暴露本机管理参数。
    if policy.remote_qq_guild {
        return if policy.qq_tool == Some("qq_channel") {
            vec![CachedRuntimeToolSchema::builtin(qq_remote_channel_definition())]
        } else {
            Vec::new()
        };
    }
    let mut discoverable_tools = read_global_tool_schema_cache(Some(state));
    if discoverable_tools.is_empty() {
        runtime_log_debug("[工具] Schema缓存为空，尝试按当前可发现能力重建".to_string());
        discoverable_tools = refresh_global_tool_schema_cache(state);
    }
    // 已退役工具：全局撤下，任何身份都拿不到。
    // `get_session` / `inform_session` 是「跨会话查询与投递」时代的产物，现在会话间
    // 协作走队伍（team_send / team_report），对外投递走远程渠道，留着只会让模型在
    // 「往哪个会话发」上做无意义的选择。
    const RETIRED_TOOL_NAMES: [&str; 2] = ["get_session", "inform_session"];
    discoverable_tools.retain(|tool| {
        !RETIRED_TOOL_NAMES
            .iter()
            .any(|name| tool.definition.name.trim().eq_ignore_ascii_case(name))
    });
    // 电脑使用总开关：关闭时不提供 operate / windows 工具（模型看不到、调不了）
    let desktop_operate_enabled = state_read_config_cached(state)
        .map(|config| config.desktop_operate_enabled)
        .unwrap_or(true);
    if !desktop_operate_enabled {
        discoverable_tools.retain(|tool| {
            tool.definition.name != OPERATE_TOOL_NAME
                && tool.definition.name != WINDOWS_TOOL_NAME
        });
        runtime_log_info("[工具] 电脑使用已关闭，operate 与 windows 工具不挂载".to_string());
    }
    // MCP 按需加载：默认全折叠，只挂本会话已点名的临时名单。
    // 内置常驻不动；目录走 system 常驻，参数下轮尾部追加，按拿取顺序排。
    {
        let loaded = mcp_loaded_tool_names_for_session(state, tool_session_id);
        let order: std::collections::HashMap<String, usize> = loaded
            .iter()
            .enumerate()
            .map(|(idx, name)| (name.trim().to_string(), idx))
            .collect();
        discoverable_tools.retain(|tool| match &tool.source {
            CachedRuntimeToolSource::Builtin => true,
            CachedRuntimeToolSource::Mcp { .. } => {
                order.contains_key(tool.definition.name.trim())
            }
        });
        // 内置保持原序，MCP 按拿取顺序追加到尾部，保证顺序固定。
        let (mut builtin_tools, mut mcp_tools): (
            Vec<CachedRuntimeToolSchema>,
            Vec<CachedRuntimeToolSchema>,
        ) = discoverable_tools.into_iter().partition(|tool| {
            matches!(tool.source, CachedRuntimeToolSource::Builtin)
        });
        mcp_tools.sort_by_key(|tool| {
            order
                .get(tool.definition.name.trim())
                .copied()
                .unwrap_or(usize::MAX)
        });
        builtin_tools.extend(mcp_tools);
        discoverable_tools = builtin_tools;
    }
    // 队伍工具按拆分门控挂载：队长会话 team_info / team_recruit 只看队长身份、
    // team_send / team_model 只看到名册里还有没有在队队员；
    // 队员会话剔除队长工具与会话间通知工具，非队伍工具按各自策略保留。
    // 讨论提交工具只给普通讨论会话（无队员身份的 side_chat 且父会话是本地主会话）；
    // 其余身份一律撤下，执行函数内还有同一判定的硬校验兜底。
    let discussion_submit_allowed =
        discussion_parent_for_session(state, tool_session_id).is_some();
    match team_role_for_session(state, tool_session_id) {
        TeamToolRole::Leader => {
            // 看板与名册开关无关，只看会话本身是不是本地主会话。
            let kanban_allowed = team_session_allows_kanban(state, tool_session_id);
            if team_leader_mount_flags(state, tool_session_id).is_some() {
                // 队长工具一律常驻，不按名册内容增减：名册为空时撤下 team_send /
                // team_read / team_model / team_dismiss_member，会让模型在队伍建好之前
                // 完全看不到这些工具（用户问「有没有模型工具」只能答没有）。名册为空
                // 是调用期条件，由执行函数返回「先用 team_recruit 招人」，不靠改工具表表达。
                discoverable_tools.retain(|tool| {
                    let name = tool.definition.name.trim();
                    if name.eq_ignore_ascii_case("submit_discussion") {
                        return discussion_submit_allowed;
                    }
                    if name.eq_ignore_ascii_case(kanban::KANBAN_LIST_TOOL_NAME)
                        || name.eq_ignore_ascii_case(kanban::KANBAN_UPSERT_TOOL_NAME)
                        || name.eq_ignore_ascii_case(kanban::KANBAN_SET_PLAN_TOOL_NAME)
                    {
                        return kanban_allowed;
                    }
                    !name.eq_ignore_ascii_case(TEAM_MEMBER_TOOL_NAME)
                });
            } else {
                discoverable_tools.retain(|tool| {
                    let name = tool.definition.name.trim();
                    if name.eq_ignore_ascii_case("submit_discussion") {
                        return discussion_submit_allowed;
                    }
                    !team_tool_is_leader_tool(name)
                        && !name.eq_ignore_ascii_case(TEAM_MEMBER_TOOL_NAME)
                });
            }
        }
        TeamToolRole::Member => {
            // 队员内容不允许外发到远程渠道，所以会话间通知工具不给队员挂。
            // 这里只是纵深防御，减少误触；硬保证在 inform_session 的来源校验里，
            // 因为本分支依赖 team_role_for_session 的成功读取，读不到会退化到 None。
            discoverable_tools.retain(|tool| {
                let name = tool.definition.name.trim();
                if name.eq_ignore_ascii_case("submit_discussion") {
                    return discussion_submit_allowed;
                }
                !team_tool_is_leader_tool(name) && !name.eq_ignore_ascii_case("inform_session")
            });
        }
        TeamToolRole::None => {
            discoverable_tools.retain(|tool| {
                let name = tool.definition.name.trim();
                if name.eq_ignore_ascii_case("submit_discussion") {
                    return discussion_submit_allowed;
                }
                if name.eq_ignore_ascii_case(kanban::KANBAN_LIST_TOOL_NAME)
                    || name.eq_ignore_ascii_case(kanban::KANBAN_UPSERT_TOOL_NAME)
                    || name.eq_ignore_ascii_case(kanban::KANBAN_SET_PLAN_TOOL_NAME)
                {
                    // 普通讨论会话经父主会话看板使用议题工具（执行期定位父看板）；
                    // 秘书等非普通讨论会话的 discussion_submit_allowed 为 false，仍撤下。
                    return discussion_submit_allowed;
                }
                !team_tool_is_leader_tool(name) && !name.eq_ignore_ascii_case(TEAM_MEMBER_TOOL_NAME)
            });
        }
    }
    discoverable_tools
}

/// 本轮实际会发给模型的工具定义，只解析定义、不构建执行器。
/// token 估算走这里，保证算的是真发出去的那一份，而不是配置里的历史副本。
pub(crate) fn resolve_runtime_tool_definitions(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    app_state: Option<&AppState>,
    tool_session_id: &str,
) -> Vec<ProviderToolDefinition> {
    if !selected_api.enable_tools {
        return Vec::new();
    }
    let Some(state) = app_state else {
        return Vec::new();
    };
    let runtime_tool_policy = runtime_tool_policy_from_session(app_state, tool_session_id, true);
    let memory_context = match memory_agent_context_from_agent(agent) {
        Ok(context) => Some(context),
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 记忆工具降级 原因={err}"
            ));
            None
        }
    };
    let discoverable_tools =
        discoverable_runtime_tools_for_policy(state, tool_session_id, &runtime_tool_policy);
    let resolved = resolve_legal_runtime_tools(
        app_config,
        selected_api,
        agent,
        &runtime_tool_policy,
        memory_context.as_ref(),
        &discoverable_tools,
    );
    let mut definitions: Vec<ProviderToolDefinition> = resolved
        .attached
        .into_iter()
        .map(|tool| tool.definition)
        .collect();
    // 护航委托额外挂 advise 工具，与装配保持一致。
    if !runtime_tool_policy.remote_qq_guild && wheelchair_delegate_tool_session(state, tool_session_id) {
        definitions.push(advise_provider_tool_definition());
    }
    definitions
}

fn empty_runtime_tool_assembly(tool_manifest: Vec<Value>) -> RuntimeToolAssembly {
    RuntimeToolAssembly {
        tools: Vec::new(),
        tool_definitions: Vec::new(),
        tool_manifest,
    }
}

pub(crate) async fn assemble_runtime_tools(
    app_config: &AppConfig,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    app_state: Option<&AppState>,
    tool_session_id: &str,
) -> RuntimeToolAssembly {
    if !selected_api.enable_tools {
        return empty_runtime_tool_assembly(Vec::new());
    }
    let Some(state) = app_state else {
        runtime_log_debug("[工具] 跳过 原因=缺少AppState，聊天继续但本轮不挂载工具".to_string());
        return empty_runtime_tool_assembly(Vec::new());
    };
    // 执行上下文就是当前人格本身：权限、下级、模型全部从人格上取。
    let executor_agent = agent;
    let runtime_tool_policy = runtime_tool_policy_from_session(app_state, tool_session_id, true);
    let memory_context = match memory_agent_context_from_agent(agent) {
        Ok(context) => Some(context),
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 记忆工具降级 原因={err}"
            ));
            None
        }
    };
    let discoverable_tools =
        discoverable_runtime_tools_for_policy(state, tool_session_id, &runtime_tool_policy);
    let resolved = resolve_legal_runtime_tools(
        app_config,
        selected_api,
        executor_agent,
        &runtime_tool_policy,
        memory_context.as_ref(),
        &discoverable_tools,
    );
    let get_tool_builtin_state = GetToolBuiltinState {
        available_builtins: resolved
            .attached
            .iter()
            .filter(|descriptor| matches!(descriptor.source, CachedRuntimeToolSource::Builtin))
            .map(|descriptor| descriptor.definition.name.clone())
            .collect(),
        unavailable_builtin_reasons: resolved.builtin_unavailable_reasons.clone(),
    };
    // code_execution 的执行器要拿到本会话已装配的兄弟工具快照，先构建它并收集
    // 其余成功装配且允许在 Python 里调用的工具，再回填到原顺序槽位。
    let code_execution_slot = resolved
        .attached
        .iter()
        .position(|descriptor| descriptor.definition.name == CODE_EXECUTION_TOOL_NAME);
    let mut built_slots: Vec<Option<Arc<dyn RuntimeToolDyn>>> =
        (0..resolved.attached.len()).map(|_| None).collect();
    let mut manifest_slots: Vec<Option<Value>> =
        (0..resolved.attached.len()).map(|_| None).collect();
    let mut sibling_entries: Vec<(ProviderToolDefinition, Arc<dyn RuntimeToolDyn>)> = Vec::new();
    for (index, descriptor) in resolved.attached.iter().enumerate() {
        if descriptor.definition.name == CODE_EXECUTION_TOOL_NAME {
            continue;
        }
        let executor = match &descriptor.source {
            CachedRuntimeToolSource::Builtin => build_builtin_runtime_tool_executor(
                state,
                selected_api,
                agent,
                memory_context.as_ref(),
                tool_session_id,
                &descriptor.definition.name,
                None,
                Some(&get_tool_builtin_state),
                runtime_tool_policy.qq_turn.as_ref(),
            ),
            CachedRuntimeToolSource::Mcp {
                server_id,
                runtime_tool_name,
                ..
            } => {
                build_cached_mcp_runtime_tool_executor(
                    state,
                    server_id,
                    agent.id.trim(),
                    runtime_tool_name,
                    &descriptor.definition,
                )
                .map(|tool| session_checked_tool(state, tool_session_id, &agent.id, tool))
            }
        };
        match executor {
            Ok(executor) => {
                let executor_name = executor.name();
                if executor_name != descriptor.definition.name {
                    runtime_log_warn(format!(
                        "[工具] 单工具降级 工具={} 来源={} 原因=执行器名称不一致（执行器={}）",
                        descriptor.definition.name,
                        descriptor.source_label(),
                        executor_name
                    ));
                    manifest_slots[index] = Some(tool_manifest_item(
                        &descriptor.source_label(),
                        &descriptor.definition.name,
                        true,
                        false,
                        Some(format!("执行器名称不一致，已跳过：{executor_name}")),
                    ));
                    continue;
                }
                if ptc_nested_tool_allowed(&descriptor.definition.name) {
                    sibling_entries.push((descriptor.definition.clone(), executor.clone()));
                }
                manifest_slots[index] = Some(cached_tool_to_manifest_item(descriptor));
                built_slots[index] = Some(executor);
            }
            Err(err) => {
                runtime_log_warn(format!(
                    "[工具] 单工具降级 工具={} 来源={} 原因={err}",
                    descriptor.definition.name,
                    descriptor.source_label()
                ));
                manifest_slots[index] = Some(tool_manifest_item(
                    &descriptor.source_label(),
                    &descriptor.definition.name,
                    true,
                    false,
                    Some(format!("执行器不可用，已跳过：{err}")),
                ));
            }
        }
    }
    if let Some(index) = code_execution_slot {
        let interpreter = pai_ptc::interpreter::cached_python_interpreter();
        let siblings = Arc::new(PtcSiblingTable::from_entries(sibling_entries));
        let ptc_build = PtcExecutorBuildInput {
            interpreter,
            siblings,
        };
        let descriptor = &resolved.attached[index];
        let executor = build_builtin_runtime_tool_executor(
            state,
            selected_api,
            agent,
            memory_context.as_ref(),
            tool_session_id,
            &descriptor.definition.name,
            Some(&ptc_build),
            None,
            None,
        );
        match executor {
            Ok(executor) => {
                let executor_name = executor.name();
                if executor_name != descriptor.definition.name {
                    runtime_log_warn(format!(
                        "[工具] 单工具降级 工具={} 来源={} 原因=执行器名称不一致（执行器={}）",
                        descriptor.definition.name,
                        descriptor.source_label(),
                        executor_name
                    ));
                    manifest_slots[index] = Some(tool_manifest_item(
                        &descriptor.source_label(),
                        &descriptor.definition.name,
                        true,
                        false,
                        Some(format!("执行器名称不一致，已跳过：{executor_name}")),
                    ));
                } else {
                    manifest_slots[index] = Some(cached_tool_to_manifest_item(descriptor));
                    built_slots[index] = Some(executor);
                }
            }
            Err(err) => {
                runtime_log_warn(format!(
                    "[工具] 单工具降级 工具={} 来源={} 原因={err}",
                    descriptor.definition.name,
                    descriptor.source_label()
                ));
                manifest_slots[index] = Some(tool_manifest_item(
                    &descriptor.source_label(),
                    &descriptor.definition.name,
                    true,
                    false,
                    Some(format!("执行器不可用，已跳过：{err}")),
                ));
            }
        }
    }
    let mut tools: Vec<Arc<dyn RuntimeToolDyn>> = Vec::new();
    let mut tool_definitions = Vec::<ProviderToolDefinition>::new();
    let mut tool_manifest = resolved.manifest;
    for (index, descriptor) in resolved.attached.iter().enumerate() {
        if let Some(executor) = built_slots[index].take() {
            tool_definitions.push(descriptor.definition.clone());
            tools.push(executor);
        }
        if let Some(item) = manifest_slots[index].take() {
            tool_manifest.push(item);
        }
    }
    // 护航委托额外挂一个 advise 工具：建议以结构化参数回来，不再解析正文。
    if !runtime_tool_policy.remote_qq_guild && wheelchair_delegate_tool_session(state, tool_session_id) {
        tool_definitions.push(advise_provider_tool_definition());
        tools.push(session_checked_tool(
            state,
            tool_session_id,
            &agent.id,
            Arc::new(BuiltinAdviseTool {}),
        ));
        tool_manifest.push(tool_manifest_item(
            "builtin",
            ADVISE_TOOL_NAME,
            true,
            true,
            None,
        ));
    }
    RuntimeToolAssembly {
        tools,
        tool_definitions,
        tool_manifest,
    }
}

fn build_builtin_runtime_tool_executor(
    state: &AppState,
    selected_api: &ApiConfig,
    agent: &AgentProfile,
    memory_context: Option<&MemoryAgentContext>,
    tool_session_id: &str,
    tool_name: &str,
    ptc_build: Option<&PtcExecutorBuildInput>,
    get_tool_builtin_state: Option<&GetToolBuiltinState>,
    qq_turn: Option<&RemoteImToolTurn>,
) -> Result<Arc<dyn RuntimeToolDyn>, String> {
    let executor_agent_id = agent.id.trim().to_string();
    let tool = build_builtin_runtime_tool_instance(
        state,
        selected_api,
        &executor_agent_id,
        memory_context,
        tool_session_id,
        tool_name,
        ptc_build,
        get_tool_builtin_state,
        qq_turn,
    )?;
    Ok(session_checked_tool(state, tool_session_id, &executor_agent_id, Arc::from(tool)))
}

/// openmcp 无会话执行：不套人格权限复核包装，执行体本身只依赖占位会话键与共享记忆上下文。
fn build_openmcp_builtin_runtime_tool_executor(
    state: &AppState,
    selected_api: &ApiConfig,
    memory_context: &MemoryAgentContext,
    tool_session_id: &str,
    tool_name: &str,
) -> Result<Arc<dyn RuntimeToolDyn>, String> {
    let tool = build_builtin_runtime_tool_instance(
        state,
        selected_api,
        "",
        Some(memory_context),
        tool_session_id,
        tool_name,
        None,
        None,
        None,
    )?;
    Ok(Arc::from(tool))
}

fn build_builtin_runtime_tool_instance(
    state: &AppState,
    selected_api: &ApiConfig,
    executor_agent_id: &str,
    memory_context: Option<&MemoryAgentContext>,
    tool_session_id: &str,
    tool_name: &str,
    ptc_build: Option<&PtcExecutorBuildInput>,
    get_tool_builtin_state: Option<&GetToolBuiltinState>,
    qq_turn: Option<&RemoteImToolTurn>,
) -> Result<Box<dyn RuntimeToolDyn>, String> {
    let state = state.clone();
    let memory_context = memory_context.cloned();
    let executor_agent_id = executor_agent_id.trim().to_string();
    let tool: Box<dyn RuntimeToolDyn> = match tool_name {
        "code_execution" => {
            let ptc_build = ptc_build
                .ok_or_else(|| "缺少 Python 执行器装配上下文".to_string())?;
            let interpreter = ptc_build.interpreter.clone()?;
            Box::new(BuiltinCodeExecutionTool {
                app_state: state.clone(),
                session_id: tool_session_id.to_string(),
                interpreter,
                siblings: ptc_build.siblings.clone(),
            })
        }
        "fetch" => Box::new(BuiltinFetchTool { app_state: state.clone() }),
        "websearch" => Box::new(BuiltinWebSearchTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "remember" => Box::new(BuiltinRememberTool {
            app_state: state.clone(),
            memory_context: memory_context
                .clone()
                .ok_or_else(|| "记忆上下文不可用".to_string())?,
        }),
        "recall" => Box::new(BuiltinRecallTool {
            app_state: state.clone(),
            memory_context: memory_context.ok_or_else(|| "记忆上下文不可用".to_string())?,
        }),
        "operate" => Box::new(BuiltinOperateTool {
            app_state: state.clone(),
            model_supports_image: selected_api.enable_image,
            session_id: tool_session_id.to_string(),
        }),
        "windows" => Box::new(BuiltinWindowsTool { app_state: state.clone() }),
        "read" => Box::new(BuiltinReadFileTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            api_config_id: selected_api.id.clone(),
        }),
        "read_media" => Box::new(BuiltinReadMediaTool {
            app_state: state.clone(),
            model_supports_image: selected_api.enable_image,
        }),
        "exec" => Box::new(BuiltinTerminalExecTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "server" => Box::new(BuiltinServerTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "config" => Box::new(BuiltinConfigTool { app_state: state.clone() }),
        "automation" => Box::new(BuiltinAutomationTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "write" => Box::new(BuiltinWriteFileTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "delete" => Box::new(BuiltinDeleteFileTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "update" => Box::new(BuiltinUpdateFileTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "move" => Box::new(BuiltinMoveFileTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            executor_agent_id: executor_agent_id.clone(),
        }),
        "plan" => Box::new(BuiltinPlanTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "update_todo" => Box::new(BuiltinTodoTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "kanban_list" => Box::new(BuiltinKanbanListTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "kanban_upsert" => Box::new(BuiltinKanbanUpsertTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "kanban_set_plan" => Box::new(BuiltinKanbanSetPlanTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "question" => Box::new(BuiltinQuestionTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "wrap_up" => Box::new(BuiltinWrapUpTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "mark_chapter" => Box::new(BuiltinMarkChapterTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "create_goal" => Box::new(BuiltinCreateGoalTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "update_goal" => Box::new(BuiltinUpdateGoalTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "get_session" => Box::new(BuiltinGetSessionTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "background" => Box::new(BuiltinBackgroundTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "inform_session" => Box::new(BuiltinInformSessionTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_info" => Box::new(BuiltinTeamInfoTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_candidates" => Box::new(BuiltinTeamCandidatesTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_recruit" => Box::new(BuiltinTeamRecruitTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_send" => Box::new(BuiltinTeamSendTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_dismiss_member" => Box::new(BuiltinTeamDismissMemberTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_read" => Box::new(BuiltinTeamReadTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_model" => Box::new(BuiltinTeamModelTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "team_report" => Box::new(BuiltinTeamReportTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "submit_discussion" => Box::new(BuiltinSubmitDiscussionTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "timer" => Box::new(BuiltinTimerTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        "delegate" => Box::new(BuiltinDelegateTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            source_agent_id: executor_agent_id.clone(),
        }),
        "deeprecall" => Box::new(BuiltinDeepRecallTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            source_agent_id: executor_agent_id.clone(),
        }),
        "deeprecall_search" => Box::new(BuiltinDeepRecallSearchTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            agent_id: executor_agent_id.clone(),
        }),
        "deeprecall_context" => Box::new(BuiltinDeepRecallContextTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            agent_id: executor_agent_id.clone(),
        }),
        "meme" => Box::new(BuiltinMemeTool {
            app_state: state.clone(),
            agent_id: executor_agent_id.clone(),
        }),
        "image_generate" => Box::new(BuiltinImageGenerateTool { app_state: state.clone() }),
        "image_edit" => Box::new(BuiltinImageEditTool { app_state: state.clone() }),
        "image_to_video" => Box::new(BuiltinImageToVideoTool { app_state: state.clone() }),
        "qq_group" => Box::new(BuiltinQqGroupTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            turn: qq_turn.ok_or("缺少本轮 QQ 工具授权")?.clone(),
        }),
        "qq_channel" => Box::new(BuiltinQqChannelTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
            turn: qq_turn.ok_or("缺少本轮 QQ 工具授权")?.clone(),
        }),
        "contact_send_files" => Box::new(BuiltinContactSendFilesTool {
            app_state: state.clone(),
            session_id: tool_session_id.to_string(),
        }),
        GETTOOL_TOOL_NAME => {
            let state_snapshot = get_tool_builtin_state.cloned().unwrap_or_default();
            Box::new(BuiltinGetMcpTool {
                app_state: state.clone(),
                session_id: tool_session_id.to_string(),
                available_builtins: state_snapshot.available_builtins,
                unavailable_builtin_reasons: state_snapshot.unavailable_builtin_reasons,
            })
        }
        // 浏览器工具按会话取页面键：主会话取自身，在役队员解析为队长会话；
        // 后续仍走下方的 AuthorizationCheckedRuntimeTool 包装复核会话范围。
        _ if BROWSER_TOOL_NAMES.contains(&tool_name) => {
            let conversation_id = delegate_session_conversation_id(tool_session_id);
            let browser_instance_key = conversation_id
                .as_deref()
                .and_then(|id| browser_instance_key_for_conversation(&state, id));
            Box::new(BuiltinBrowserTool {
                app_state: state.clone(),
                tool_name: tool_name.to_string(),
                conversation_id,
                browser_instance_key,
            })
        }
        _ => return Err(format!("未知内置工具：{tool_name}")),
    };
    Ok(tool)
}

fn prepare_cached_mcp_runtime_definition(
    state: &AppState,
    server_id: &str,
    runtime_tool_name: &str,
    definition: &ProviderToolDefinition,
) -> Result<(String, rmcp::model::Tool), String> {
    let server = load_server_by_id(state, server_id)?;
    if !server.enabled {
        return Err(format!("MCP 服务器当前未启用：{}", server.id));
    }
    let current_tool = list_tools_from_runtime(&server)
        .into_iter()
        .find(|tool| tool.tool_name == runtime_tool_name && tool.enabled)
        .ok_or_else(|| format!("MCP 工具当前未启用：{}::{}", server.id, runtime_tool_name))?;
    let input_schema = Arc::new(match current_tool.parameters {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    });
    let runtime_definition = rmcp::model::Tool::new(
        definition.name.clone(),
        current_tool.description,
        input_schema,
    );
    Ok((server.id, runtime_definition))
}

fn build_openmcp_mcp_runtime_tool_executor(
    state: &AppState,
    server_id: &str,
    runtime_tool_name: &str,
    definition: &ProviderToolDefinition,
) -> Result<Arc<dyn RuntimeToolDyn>, String> {
    let (server_id, runtime_definition) = prepare_cached_mcp_runtime_definition(
        state,
        server_id,
        runtime_tool_name,
        definition,
    )?;
    Ok(Arc::new(OpenMcpCachedMcpRuntimeTool {
        app_state: state.clone(),
        server_id,
        runtime_tool_name: runtime_tool_name.to_string(),
        definition: runtime_definition,
    }))
}

fn build_cached_mcp_runtime_tool_executor(
    state: &AppState,
    server_id: &str,
    executor_agent_id: &str,
    runtime_tool_name: &str,
    definition: &ProviderToolDefinition,
) -> Result<Arc<dyn RuntimeToolDyn>, String> {
    let (server_id, runtime_definition) = prepare_cached_mcp_runtime_definition(
        state,
        server_id,
        runtime_tool_name,
        definition,
    )?;
    let cached: Arc<dyn RuntimeToolDyn> = Arc::new(CachedMcpRuntimeTool {
        app_state: state.clone(),
        server_id,
        executor_agent_id: executor_agent_id.to_string(),
        runtime_tool_name: runtime_tool_name.to_string(),
        definition: runtime_definition,
    });
    Ok(cached)
}

/// 模型即将操作电脑（operate 工具）时，发送一条系统通知提醒用户。
/// 每轮调度内最多提醒一次由调度器（tool_loop）控制，本函数只负责发通知；
/// 通知异步发出，不等待提交确认，不阻塞工具执行。
fn notify_desktop_operation_started(state: &AppState, script: &str, conversation_id: Option<&str>) {
    let enabled = match state_read_config_cached(state) {
        Ok(config) => config.desktop_operation_notice_enabled,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=读取通知设置失败 原因={err}"
            ));
            return;
        }
    };
    if !enabled {
        return;
    }
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.as_ref().cloned(),
        Err(poisoned) => poisoned.into_inner().as_ref().cloned(),
    };
    let Some(app_handle) = app_handle else {
        return;
    };
    let action_count = script
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    let body = format!("模型即将模拟鼠标/键盘操作你的电脑（脚本共 {action_count} 步），请注意不要与它同时操作。");
    let conversation_id = conversation_id.map(ToString::to_string);
    // 异步发送，不等待通知提交，不阻塞工具执行；发送失败仅记录日志。
    tauri::async_runtime::spawn(async move {
        if let Err(err) = send_native_notification(
            &app_handle,
            "PAI 正在操作你的电脑",
            &body,
            false,
            conversation_id.as_deref(),
        ) {
            runtime_log_warn(format!("[工具] 通知发送失败：{err}"));
        }
    });
}

const OPERATE_TOOL_NAME: &str = "operate";
const WINDOWS_TOOL_NAME: &str = "windows";

const GETTOOL_TOOL_NAME: &str = "get_tool";

fn gettool_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        GETTOOL_TOOL_NAME,
        "按精确工具名拿取 MCP 工具。MCP 默认折叠，参数未下发，先调 get_tool 点名，下轮才可用。参数 tool_names 为精确工具名数组，不限个数，写错名会回相近建议。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "tool_names": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "要拿取的 MCP 精确工具名数组，如 [\"deepwiki__ask_wiki_question\"]。以 MCP 目录中的工具名清单为准。"
                }
            },
            "required": ["tool_names"]
        }),
    )
}

#[derive(Debug, Clone)]
struct BuiltinGetMcpTool {
    app_state: AppState,
    session_id: String,
    /// 本轮实际挂载的内置工具名。只有这些才能回「已可用」。
    available_builtins: HashSet<String>,
    /// 当前会话未挂载的内置工具及原因（来自装配阶段同一套判定）。
    unavailable_builtin_reasons: std::collections::HashMap<String, String>,
}

fn truncate_chars_for_mcp_directory(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_string();
    }
    trimmed.chars().take(limit).collect::<String>()
}

fn mcp_edit_distance_for_suggestion(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.trim().to_lowercase().chars().collect();
    let b: Vec<char> = b.trim().to_lowercase().chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j] + cost).min((curr[j] + 1).min(prev[j + 1] + 1));
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn suggest_similar_mcp_tool_names(want: &str, candidates: &[String]) -> Vec<String> {
    let want = want.trim();
    if want.is_empty() || candidates.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, String)> = candidates
        .iter()
        .filter(|name| !name.trim().is_empty())
        .map(|name| (mcp_edit_distance_for_suggestion(want, name), name.clone()))
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(3).map(|(_, name)| name).collect()
}

fn mcp_loaded_tool_names_for_session(app_state: &AppState, tool_session_id: &str) -> Vec<String> {
    let Ok(conversation_id) = goal_tool_conversation_id(tool_session_id) else {
        return Vec::new();
    };
    // 只读会话元数据，不整读消息：装配是每轮请求的热路径。
    state_read_conversation_metadata_cached(app_state, &conversation_id)
        .map(|meta| meta.loaded_mcp_tools().to_vec())
        .unwrap_or_default()
}

fn build_mcp_directory_block(state: &AppState, agent: &AgentProfile) -> Option<String> {
    // 目录只列当前人格有权使用的工具，判据与装配阶段同用 agent_permission_allows_name(McpTool)：
    // 目录列了、get_tool 回已启用、装配却剔掉时，模型永远等不到那个工具。
    // 来源复用全局工具 schema 缓存：只在 MCP 部署变化时重建，平时复用。
    // 缓存为空时回退到运行时直读，避免首轮缓存未建时目录缺失。
    let cached = read_global_tool_schema_cache(Some(state));
    let mut ordered_servers = Vec::<(String, String)>::new();
    let mut tools_by_server = std::collections::HashMap::<String, Vec<(String, String)>>::new();
    for tool in cached.iter() {
        // 装配会跳过 schema 不兼容的 MCP 工具，目录不能把它们列出来，否则点了也拿不到。
        if tool.compatibility_error.is_some() {
            continue;
        }
        if !agent_permission_allows_name(
            Some(agent),
            AgentPermissionCategory::McpTool,
            tool.permission_name(),
        ) {
            continue;
        }
        if let CachedRuntimeToolSource::Mcp {
            server_id,
            server_name,
            ..
        } = &tool.source
        {
            let server_id = server_id.trim().to_string();
            if server_id.is_empty() {
                continue;
            }
            let server_name = server_name.trim().to_string();
            if !tools_by_server.contains_key(&server_id) {
                ordered_servers.push((server_id.clone(), server_name));
                tools_by_server.insert(server_id.clone(), Vec::new());
            }
            if let Some(list) = tools_by_server.get_mut(&server_id) {
                list.push((
                    tool.definition.name.clone(),
                    tool.definition.description.clone(),
                ));
            }
        }
    }
    if !ordered_servers.is_empty() {
        let mut lines = vec!["[MCP工具目录] MCP 默认折叠，参数未下发，按名调 get_tool 启用。".to_string()];
        let mut any_tool = false;
        for (server_id, server_name) in &ordered_servers {
            let Some(list) = tools_by_server.get(server_id) else {
                continue;
            };
            if list.is_empty() {
                continue;
            }
            any_tool = true;
            let server_label = if server_name.trim().is_empty() {
                server_id.clone()
            } else {
                server_name.clone()
            };
            // 服描述只用 MCP 握手 instructions（进程内内存态，不落盘）；拿不到就不写，
            // 不回退拼工具描述：目录只做路由，工具名已足够模型判断，拼描述只是把 schema 里的同一段话再花一遍 token。
            let description = mcp_server_instructions_get(server_id)
                .map(|text| truncate_chars_for_mcp_directory(&text, 1000))
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty());
            match description {
                Some(description) => lines.push(format!("{}：{}", server_label.trim(), description)),
                None => lines.push(server_label.trim().to_string()),
            }
            for (name, _) in list {
                lines.push(format!("- {}", name.trim()));
            }
        }
        if any_tool {
            return Some(lines.join("\n"));
        }
    }
    let servers = load_workspace_mcp_servers(state).ok()?;
    let enabled: Vec<_> = servers.into_iter().filter(|server| server.enabled).collect();
    if enabled.is_empty() {
        return None;
    }
    let mut lines = vec!["[MCP工具目录] MCP 默认折叠，参数未下发，按名调 get_tool 启用。".to_string()];
    let mut any_tool = false;
    for server in enabled {
        let tools = list_tools_from_runtime(&server)
            .into_iter()
            .filter(|tool| {
                tool.enabled
                    && tool.compatibility_error.is_none()
                    && agent_permission_allows_name(
                        Some(agent),
                        AgentPermissionCategory::McpTool,
                        &tool.tool_name,
                    )
            })
            .collect::<Vec<_>>();
        if tools.is_empty() {
            continue;
        }
        any_tool = true;
        let server_label = if server.name.trim().is_empty() {
            server.id.clone()
        } else {
            server.name.clone()
        };
        // 服描述只用 MCP 握手 instructions（进程内内存态，不落盘）；拿不到就不写，
        // 不回退拼工具描述：目录只做路由，工具名已足够模型判断，拼描述只是把 schema 里的同一段话再花一遍 token。
        let description = mcp_server_instructions_get(&server.id)
            .map(|text| truncate_chars_for_mcp_directory(&text, 1000))
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());
        match description {
            Some(description) => lines.push(format!("{}：{}", server_label.trim(), description)),
            None => lines.push(server_label.trim().to_string()),
        }
        for tool in &tools {
            lines.push(format!("- {}", tool.tool_name.trim()));
        }
    }
    if !any_tool {
        return None;
    }
    Some(lines.join("\n"))
}

impl RuntimeToolMetadata for BuiltinGetMcpTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        gettool_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinGetMcpTool {
    fn name(&self) -> String {
        GETTOOL_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        let app_state = self.app_state.clone();
        let session_id = self.session_id.clone();
        Box::pin(async move {
            let parsed: Value = serde_json::from_str(&args_json).unwrap_or(Value::Null);
            let mut requested = Vec::<String>::new();
            if let Some(names) = parsed.get("tool_names").and_then(Value::as_array) {
                for item in names {
                    if let Some(name) = item.as_str().map(str::trim).filter(|v| !v.is_empty()) {
                        requested.push(name.to_string());
                    }
                }
            }
            // 兼容单写一个名的调用：tool_name / name。
            if requested.is_empty() {
                for key in ["tool_name", "name"] {
                    if let Some(name) = parsed.get(key).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()) {
                        requested.push(name.to_string());
                        break;
                    }
                }
            }
            // 去重保序。
            {
                let mut seen = std::collections::HashSet::<String>::new();
                requested.retain(|name| seen.insert(name.trim().to_string()));
            }
            if requested.is_empty() {
                return Ok(ProviderToolResult::error(
                    "没有匹配到工具：tool_names 为空，请按目录中的精确工具名填写".to_string(),
                ));
            }
            let Ok(conversation_id) = goal_tool_conversation_id(&session_id) else {
                return Ok(ProviderToolResult::error(
                    "没有匹配到工具：当前会话无法解析，已取消拿取".to_string(),
                ));
            };
            if remote_qq_guild_tool_restricted(&app_state, &session_id) {
                return Ok(ProviderToolResult::error(QQ_GUILD_TOOL_DENIED.to_string()));
            }
            let cached = read_global_tool_schema_cache(Some(&app_state));
            let mut known_mcp = Vec::<String>::new();
            let mut known_builtin = std::collections::HashSet::<String>::new();
            for tool in cached {
                let incompatible = tool.compatibility_error.is_some();
                match tool.source {
                    CachedRuntimeToolSource::Builtin => {
                        known_builtin.insert(tool.definition.name);
                    }
                    // schema 不兼容的工具装配时会被跳过，不让它进拿取候选池。
                    CachedRuntimeToolSource::Mcp { .. } => {
                        if !incompatible {
                            known_mcp.push(tool.definition.name);
                        }
                    }
                }
            }
            // 权限与装配阶段同判据（agent_permission_allows_name 的 McpTool 分支）：
            // 无权使用的 MCP 不进可拿取池，点了名明确拒绝，不回「已启用」假装拿到了。
            // 拿不到当前人格就拒绝拿取，与装配的授权口径一致（fail-closed）。
            let agents = state_read_agents_cached(&app_state).unwrap_or_default();
            let mut current_agent = agents
                .iter()
                .find(|item| item.id.trim() == delegate_session_agent_id(&session_id).trim());
            if current_agent.is_none() {
                if let Ok(meta) =
                    conversation_service_v2().get_conversation_meta(&app_state, &conversation_id)
                {
                    current_agent = agents
                        .iter()
                        .find(|item| item.id.trim() == meta.agent_id.trim());
                }
            }
            let Some(current_agent) = current_agent else {
                return Ok(ProviderToolResult::error(
                    "无法确认当前人格权限，已取消拿取".to_string(),
                ));
            };
            let allowed_mcp: Vec<String> = known_mcp
                .iter()
                .filter(|name| {
                    agent_permission_allows_name(
                        Some(current_agent),
                        AgentPermissionCategory::McpTool,
                        name,
                    )
                })
                .cloned()
                .collect();
            let allowed_set: std::collections::HashSet<String> =
                allowed_mcp.iter().cloned().collect();
            let known_set: std::collections::HashSet<String> =
                known_mcp.iter().cloned().collect();
            let mut unknown = Vec::<String>::new();
            let mut denied = Vec::<String>::new();
            let mut unavailable_builtins = Vec::<String>::new();
            let mut to_record = Vec::<String>::new();
            for name in &requested {
                if self.available_builtins.contains(name) {
                    // 本轮确实挂载了该内置工具，无需记录。
                    continue;
                }
                if known_builtin.contains(name) {
                    let reason = self
                        .unavailable_builtin_reasons
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| "当前会话没有挂载该内置工具".to_string());
                    unavailable_builtins.push(format!("`{name}`（{reason}）"));
                    continue;
                }
                if allowed_set.contains(name) {
                    to_record.push(name.clone());
                } else if known_set.contains(name) {
                    denied.push(name.clone());
                } else {
                    unknown.push(name.clone());
                }
            }
            if !unavailable_builtins.is_empty() {
                return Ok(ProviderToolResult::error(format!(
                    "工具不可用：{}。内置工具能否使用由当前模型、人格权限与会话决定，get_tool 只能启用 MCP 工具，无法启用内置工具，请勿调用或重复尝试。",
                    unavailable_builtins.join("、")
                )));
            }
            if !denied.is_empty() {
                return Ok(ProviderToolResult::error(format!(
                    "拿取被拒绝：{} 不被权限允许。当前人格无权使用该 MCP 工具，不换人格或不开启对应权限就取不到，请勿重复尝试。",
                    denied.join("、")
                )));
            }
            if !unknown.is_empty() {
                let first = unknown[0].clone();
                let suggestions = suggest_similar_mcp_tool_names(&first, &allowed_mcp);
                let mut message = format!("没有匹配到工具：{first}");
                if !suggestions.is_empty() {
                    message.push_str(&format!("，你是否想要匹配{}？", suggestions.join("、")));
                }
                return Ok(ProviderToolResult::error(message));
            }
            if to_record.is_empty() {
                return Ok(ProviderToolResult::text(
                    "内置工具常驻已可用，无需拿取".to_string(),
                ));
            }
            let mut merged = state_read_conversation_metadata_cached(&app_state, &conversation_id)
                .map(|meta| meta.loaded_mcp_tools().to_vec())
                .unwrap_or_default();
            for name in to_record.iter() {
                if !merged.iter().any(|existing| existing == name) {
                    merged.push(name.clone());
                }
            }
            let patch_result = conversation_service_v2().apply_external_metadata_patch(
                &app_state,
                &conversation_id,
                "mcp_gettool_record_loaded_tools",
                ConversationExternalMetadataPatch {
                    loaded_mcp_tools: Some(merged.clone()),
                    ..Default::default()
                },
            );
            if let Err(err) = patch_result {
                return Ok(ProviderToolResult::error(format!("拿取失败，已取消：{err}")));
            }
            Ok(ProviderToolResult::text(format!(
                "已启用以下工具：{}。",
                to_record.join("、")
            )))
        })
    }
}

#[derive(Debug, Clone)]
struct BuiltinOperateTool {
    app_state: AppState,
    model_supports_image: bool,
    session_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinWindowsTool {
    app_state: AppState,
}

const ADVISE_TOOL_NAME: &str = "advise";

/// 护航委托专属工具：建议以结构化参数回来，不再从正文里解析标签。
fn advise_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        ADVISE_TOOL_NAME,
        "给出沟通建议并结束本次任务。一次只能发给一边：target 选 user 就只给用户，选 assistant 就只给助理。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "target": {
                    "type": "string",
                    "enum": ["user", "assistant"],
                    "description": "这次建议发给谁，只能选一个。user 只发给用户本人，助理看不到；assistant 只发给助理，会作为系统消息进入会话。"
                },
                "user_suggestion": {
                    "type": "object",
                    "description": "target 为 user 时填写。发给用户本人的私信，只有用户能看到，助理看不到，也不进入对话历史。",
                    "properties": {
                        "type": {
                            "type": "string",
                            "enum": ["suggest", "options"],
                            "description": "suggest 表示只给用户读的单条建议；options 表示用户会直接拿去发送的快捷短语。"
                        },
                        "text": {
                            "type": "string",
                            "description": "type 为 suggest 时的建议文本。"
                        },
                        "options": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "type 为 options 时的候选短语列表，必须是用户自己会说出口的话。"
                        }
                    },
                    "required": ["type"]
                },
                "assistant_guidance": {
                    "type": "string",
                    "description": "target 为 assistant 时填写。发给助理的话，会作为系统消息进入会话，助理下一轮能看到。"
                }
            },
            "required": ["target"]
        }),
    )
}

#[derive(Debug, Clone)]
struct BuiltinAdviseTool {}

impl RuntimeToolMetadata for BuiltinAdviseTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        advise_provider_tool_definition()
    }
}

impl RuntimeToolDyn for BuiltinAdviseTool {
    fn name(&self) -> String {
        ADVISE_TOOL_NAME.to_string()
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            // 建议内容由收尾步骤直接从本轮的工具调用参数里读，这里只回执。
            let args: Value = serde_json::from_str(&args_json).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[聊天] advise 工具已调用 用户建议={} 助理指引={}",
                args.get("user_suggestion").map_or(false, |value| !value.is_null()),
                args.get("assistant_guidance")
                    .and_then(Value::as_str)
                    .map_or(false, |value| !value.trim().is_empty())
            ));
            Ok(ProviderToolResult::text(
                serde_json::json!({
                    "ok": true,
                    "message": "建议已记录"
                })
                .to_string(),
            ))
        })
    }
}

/// 该工具会话是否属于护航委托。只有它会额外挂载 advise 工具。
fn wheelchair_delegate_tool_session(state: &AppState, tool_session_id: &str) -> bool {
    let Some(delegate_id) = delegate_session_conversation_id(tool_session_id) else {
        return false;
    };
    delegate_store_get_delegate(&state.data_path, &delegate_id)
        .map(|entry| entry.kind.trim() == "wheelchair")
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
struct BuiltinReadFileTool {
    app_state: AppState,
    session_id: String,
    api_config_id: String,
}

#[derive(Debug, Clone)]
struct BuiltinReadMediaTool {
    app_state: AppState,
    model_supports_image: bool,
}

impl RuntimeToolMetadata for BuiltinOperateTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        operate_provider_tool_definition()
    }
}

impl RuntimeValueTool for BuiltinOperateTool {
    const NAME: &'static str = OPERATE_TOOL_NAME;
    type Args = OperateRequest;
    type Error = ToolInvokeError;

    fn timeout_override(args_json: &str) -> Option<std::time::Duration> {
        Some(operate_tool_timeout_override(args_json))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        let model_supports_image = self.model_supports_image;
        let app_state = self.app_state.clone();
        // 截图按会话建目录：解析 session_id（agent_id::conversation_id）取 conversation_id，
        // 解析失败时用完整 session_id 兜底，保证不同会话目录天然隔离。
        let conversation_id = delegate_session_conversation_id(&self.session_id)
            .unwrap_or_else(|| self.session_id.clone());
        let screenshots_root = app_root_from_data_path(&self.app_state.data_path)
            .join("temp")
            .join("screenshots")
            .join(conversation_id);
        Box::pin(async move {
            // 电脑使用总开关兜底：装配后开关被关闭时，执行前再拦一次
            let operate_enabled = state_read_config_cached(&app_state)
                .map(|config| config.desktop_operate_enabled)
                .unwrap_or(true);
            if !operate_enabled {
                let err = ToolInvokeError::from("电脑使用已关闭，无法操作电脑".to_string());
                runtime_log_info(format!("[工具] operate 被电脑使用总开关拦截 错误={err}"));
                return Err(err);
            }
            // 截图始终可执行：驱动模型不支持图片时仍返回保存路径，
            // 是否携带 base64 由模型能力决定（不支持时跳过编码省 CPU）。
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=operate 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = run_operate_tool(args, &screenshots_root, model_supports_image)
                .await
                .map_err(|err| ToolInvokeError::from(err.message))
                .and_then(|output| {
                    serde_json::to_value(output)
                        .map_err(|err| ToolInvokeError::from(format!("Serialize operate output failed: {err}")))
                });
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=operate 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 operate 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinWindowsTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        windows_provider_tool_definition()
    }
}

impl RuntimeValueTool for BuiltinWindowsTool {
    const NAME: &'static str = WINDOWS_TOOL_NAME;
    type Args = WindowsRequest;
    type Error = ToolInvokeError;

    fn timeout_override(args_json: &str) -> Option<std::time::Duration> {
        Some(windows_tool_timeout_override(args_json))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        let app_state = self.app_state.clone();
        let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
        runtime_log_debug(format!(
            "[工具] 内置工具执行开始 工具=windows 参数={}",
            debug_value_snippet(&args_value, 240)
        ));
        Box::pin(async move {
            // 电脑使用总开关兜底：装配后开关被关闭时，执行前再拦一次
            let windows_enabled = state_read_config_cached(&app_state)
                .map(|config| config.desktop_operate_enabled)
                .unwrap_or(true);
            if !windows_enabled {
                let err = ToolInvokeError::from("电脑使用已关闭，无法使用窗口管理".to_string());
                runtime_log_info(format!("[工具] windows 被电脑使用总开关拦截 错误={err}"));
                return Err(err);
            }
            // windows 工具是同步阻塞调用（EnumWindows/UIA 遍历可能数百 ms），
            // 放到阻塞线程池执行，避免占用 Tokio 工作线程（与 operate 控件树扫描一致）。
            let result = tokio::task::spawn_blocking(move || run_windows_tool(args))
                .await
                .map_err(|err| ToolInvokeError::from(format!("windows 工具任务异常: {err}")))
                .and_then(|inner| inner.map_err(|err| ToolInvokeError::from(err.message)))
                .and_then(|output| {
                    serde_json::to_value(output)
                        .map_err(|err| ToolInvokeError::from(format!("Serialize windows output failed: {err}")))
                });
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=windows 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 windows 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinReadFileTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        read_provider_tool_definition()
    }
}

impl RuntimeValueTool for BuiltinReadFileTool {
    const NAME: &'static str = READ_TOOL_NAME;
    type Args = ReadFileRequest;
    type Error = ToolInvokeError;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(300))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=read 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_read_file(
                &self.app_state,
                &self.session_id,
                &self.api_config_id,
                args,
            )
            .await
            .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=read 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 read 执行失败 错误={err}")),
            }
            result
        })
    }
}

impl RuntimeToolMetadata for BuiltinReadMediaTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        read_media_provider_tool_definition()
    }
}

impl RuntimeValueTool for BuiltinReadMediaTool {
    const NAME: &'static str = READ_MEDIA_TOOL_NAME;
    type Args = ReadMediaToolArgs;
    type Error = ToolInvokeError;

    fn timeout_override(args_json: &str) -> Option<std::time::Duration> {
        Some(read_media_tool_timeout_override(args_json))
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        let app_state = self.app_state.clone();
        let model_supports_image = self.model_supports_image;
        Box::pin(async move {
            let args_value = serde_json::to_value(&args).unwrap_or(Value::Null);
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=read_media 参数={}",
                debug_value_snippet(&args_value, 240)
            ));
            let result = builtin_read_media(
                &app_state,
                ReadMediaRequest {
                    path: args.path,
                    description: args.description,
                },
                model_supports_image,
            )
            .await
            .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=read_media 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_error(format!("[工具] 内置工具 read_media 执行失败 错误={err}")),
            }
            result
        })
    }
}

#[cfg(test)]
mod tool_assembly_permission_tests {
    use super::*;

    fn test_definition(name: &str) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            name,
            format!("{name} test tool"),
            serde_json::json!({"type": "object", "properties": {}}),
        )
    }

    fn test_memory_context(recall_enabled: bool) -> MemoryAgentContext {
        MemoryAgentContext {
            owner_agent_id: None,
            effective_agent_id: "agent-a".to_string(),
            private_memory_enabled: false,
            recall_enabled,
        }
    }

    fn whitelist_agent(names: &[&str]) -> AgentProfile {
        let mut agent = default_agent();
        agent.id = "agent-a".to_string();
        agent.permission_control = AgentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: names.iter().map(|name| (*name).to_string()).collect(),
            skill_names: Vec::new(),
            mcp_tool_names: Vec::new(),
        };
        agent.child_agent_ids = vec!["child-agent".to_string()];
        agent
    }

    fn test_api() -> ApiConfig {
        let mut api = ApiConfig::default();
        api.id = "api-a".to_string();
        api.enable_tools = true;
        api
    }

    #[test]
    fn runtime_builtin_schema_registry_should_have_explicit_policy_entries() {
        let state = AppState::new().expect("create state for builtin policy coverage");
        let missing = build_global_tool_schema_cache(&state)
            .iter()
            .filter(|tool| matches!(tool.source, CachedRuntimeToolSource::Builtin))
            .map(|tool| tool.definition.name.clone())
            .filter(|tool_name| !builtin_tool_policy_is_explicit(tool_name))
            .collect::<Vec<_>>();

        assert!(
            missing.is_empty(),
            "runtime builtins must have explicit policy entries: {missing:?}"
        );
    }

    #[test]
    fn team_tools_should_be_registered_in_global_schema_cache() {
        let state = AppState::new().expect("create state for team schema coverage");
        let names = build_global_tool_schema_cache(&state)
            .into_iter()
            .map(|tool| tool.definition.name)
            .collect::<Vec<_>>();

        for name in [
            "team_info",
            "team_candidates",
            "team_recruit",
            "team_send",
            "team_read",
            "team_report",
            "team_model",
            "team_dismiss_member",
        ] {
            assert!(
                names.iter().any(|item| item == name),
                "队伍工具未进入全局工具 Schema 缓存，装配阶段将永远挂不上：{name}"
            );
            // 队伍工具靠会话身份（队长/队员）二次筛选，权限层不再单独控制。
            // 漏进策略表会被静默落成 PermissionControlled，白名单人格下直接不可执行。
            assert!(
                builtin_tool_is_fixed_system_from_policy(name),
                "队伍工具必须显式登记为 SystemExempt：{name}"
            );
        }
    }

    #[test]
    fn code_execution_tool_scope_should_follow_local_main_chat_only() {
        for (kind, should_attach) in [
            (CONVERSATION_KIND_CHAT, true),
            (CONVERSATION_KIND_SIDE_CHAT, false),
            (CONVERSATION_KIND_DELEGATE, false),
            (CONVERSATION_KIND_REMOTE_IM_CONTACT, false),
        ] {
            let conversation = test_conversation_with_kind(kind);
            let policy = RuntimeToolPolicy::from_conversation(Some(&conversation));
            let reason = policy.tool_unavailable_reason("code_execution");
            assert_eq!(
                reason.is_none(),
                should_attach,
                "kind={kind} 挂载结论错误，reason={reason:?}"
            );
        }
        let policy = RuntimeToolPolicy::from_conversation(None);
        assert!(policy.tool_unavailable_reason("code_execution").is_some());
    }

    #[test]
    fn code_execution_tool_should_be_registered_in_global_schema_cache() {
        let state = AppState::new().expect("create state for code_execution schema coverage");
        let names = build_global_tool_schema_cache(&state)
            .into_iter()
            .map(|tool| tool.definition.name)
            .collect::<Vec<_>>();
        assert!(
            names.iter().any(|item| item == "code_execution"),
            "code_execution 未进入全局工具 Schema 缓存，装配阶段将永远挂不上"
        );
    }

    #[test]
    fn question_tool_should_be_registered_in_global_schema_cache() {
        let state = AppState::new().expect("create state for question schema coverage");
        let names = build_global_tool_schema_cache(&state)
            .into_iter()
            .map(|tool| tool.definition.name)
            .collect::<Vec<_>>();
        assert!(
            names.iter().any(|item| item == "question"),
            "question 未进入全局工具 Schema 缓存，装配阶段将永远挂不上"
        );
    }

    #[test]
    fn question_tool_scope_should_follow_local_main_chat_only() {
        // 严判档位：chat 主会话放行，追问（side_chat）与队员会话必须拒绝。
        // 走真实判定链 conversation_kind → conversation_is_local_main_chat。
        let agent = whitelist_agent(&[]);
        let config = AppConfig::default();
        let tools = vec![CachedRuntimeToolSchema::builtin(test_definition(
            "question",
        ))];
        let memory = test_memory_context(true);
        for (kind, should_attach) in [
            (CONVERSATION_KIND_CHAT, true),
            (CONVERSATION_KIND_SIDE_CHAT, false),
            (CONVERSATION_KIND_DELEGATE, false),
            (CONVERSATION_KIND_REMOTE_IM_CONTACT, false),
            (CONVERSATION_KIND_SYSTEM_NOTIFICATION, false),
        ] {
            let conversation = test_conversation_with_kind(kind);
            let policy = RuntimeToolPolicy::from_conversation(Some(&conversation));

            let reason = policy.tool_unavailable_reason("question");
            assert_eq!(
                reason.is_none(),
                should_attach,
                "kind={kind} 挂载结论错误，reason={reason:?}"
            );

            let resolved = resolve_legal_runtime_tools(
                &config,
                &test_api(),
                &agent,
                &policy,
                Some(&memory),
                &tools,
            );
            let attached = resolved
                .attached
                .iter()
                .any(|tool| tool.definition.name == "question");
            assert_eq!(
                attached, should_attach,
                "kind={kind} resolver 挂载与策略判定不一致"
            );
        }

        let policy = RuntimeToolPolicy::from_conversation(None);
        assert!(policy.tool_unavailable_reason("question").is_some());
    }

    #[test]
    fn side_chat_must_be_rejected_by_question_tool() {
        // 最容易实现错的地方：拿 conversation_is_local_normal_chat 当判据会把 side_chat 一起放行。
        // 这条测试钉住两者差异，防止日后有人把严判函数改回去。
        let side_chat = test_conversation_with_kind(CONVERSATION_KIND_SIDE_CHAT);
        assert!(
            conversation_is_local_normal_chat(&side_chat),
            "前提：本地普通会话判据包含 side_chat"
        );
        assert!(
            !conversation_is_local_main_chat(&side_chat),
            "追问会话不得算作本地主会话"
        );
        let policy = RuntimeToolPolicy::from_conversation(Some(&side_chat));
        let reason = policy.tool_unavailable_reason("question");
        assert!(reason.is_some(), "追问会话必须被 question 工具拒绝");
    }

    #[test]
    fn qq_remote_guild_resolver_denies_mcp_even_with_identical_name() {
        let agent = default_agent();
        let config = AppConfig::default();
        let tools = [
            CachedRuntimeToolSchema::mcp(
                "other", "other", "qq_channel", None, test_definition("qq_channel"),
            ),
            CachedRuntimeToolSchema::builtin(test_definition("get_tool")),
            CachedRuntimeToolSchema::builtin(test_definition("update_todo")),
            CachedRuntimeToolSchema::builtin(test_definition("exec")),
            CachedRuntimeToolSchema::builtin(qq_remote_channel_definition()),
        ];
        let mut policy = RuntimeToolPolicy {
            remote_qq_guild: true,
            qq_tool: Some("qq_channel"),
            ..Default::default()
        };
        let resolve = |policy: &RuntimeToolPolicy| {
            resolve_legal_runtime_tools(&config, &test_api(), &agent, policy, None, &tools)
        };
        let allowed = resolve(&policy);
        assert_eq!(allowed.attached.len(), 1);
        assert_eq!(allowed.attached[0].source, CachedRuntimeToolSource::Builtin);
        assert_eq!(allowed.attached[0].definition, qq_remote_channel_definition());
        policy.qq_tool = None;
        assert!(resolve(&policy).attached.is_empty());
    }

    #[test]
    fn legal_tool_resolver_should_not_attach_unchecked_config_in_whitelist() {
        let agent = whitelist_agent(&["delegate"]);
        let config = AppConfig::default();
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("config")),
            CachedRuntimeToolSchema::builtin(test_definition("delegate")),
            CachedRuntimeToolSchema::builtin(test_definition("update_todo")),
        ];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["delegate", "update_todo"]);
        assert!(resolved.manifest.iter().any(|item| {
            item.get("name").and_then(Value::as_str) == Some("config")
                && item.get("attached").and_then(Value::as_bool) == Some(false)
        }));
    }

    #[test]
    fn legal_tool_resolver_should_apply_default_preset_agent_whitelists() {
        let mut config = AppConfig::default();
        config.vision_api_config_id = Some("vision-a".to_string());
        config.image_generation_model_id = Some("provider-a::model-a".to_string());
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("read")),
            CachedRuntimeToolSchema::builtin(test_definition("read_media")),
            CachedRuntimeToolSchema::builtin(test_definition("exec")),
            CachedRuntimeToolSchema::builtin(test_definition("fetch")),
            CachedRuntimeToolSchema::builtin(test_definition("websearch")),
            CachedRuntimeToolSchema::builtin(test_definition("write")),
            CachedRuntimeToolSchema::builtin(test_definition("update")),
            CachedRuntimeToolSchema::builtin(test_definition("delete")),
            CachedRuntimeToolSchema::builtin(test_definition("delegate")),
            CachedRuntimeToolSchema::builtin(test_definition("operate")),
            CachedRuntimeToolSchema::builtin(test_definition("meme")),
            CachedRuntimeToolSchema::builtin(test_definition("image_generate")),
            CachedRuntimeToolSchema::builtin(test_definition("image_edit")),
        ];
        let memory = test_memory_context(true);

        let explorer = default_deputy_agent();
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &explorer,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["read", "read_media", "exec", "fetch", "websearch"]);

        let reviewer = default_reviewer_agent();
        assert!(agent_permission_allows_name(
            Some(&reviewer),
            AgentPermissionCategory::Skill,
            "code-review",
        ));
        assert!(!agent_permission_allows_name(
            Some(&reviewer),
            AgentPermissionCategory::Skill,
            "assistant-space-guide",
        ));
        assert!(agent_permission_allows_name(
            Some(&reviewer),
            AgentPermissionCategory::Skill,
            "memory-generation",
        ));

        // saddler 已不再内置；这里按原来的权限白名单手工构造，保留「按白名单裁剪工具」这条路径的覆盖。
        let saddler = AgentProfile {
            id: SADDLER_AGENT_ID.to_string(),
            permission_control: whitelist_permission_control(
                &["read", "write", "update", "exec"],
                &[
                    "agents-md-setup",
                    "assistant-space-guide",
                    "memory-generation",
                ],
            ),
            ..default_agent()
        };
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &saddler,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["read", "exec", "write", "update"]);

        let support = default_support_agent();
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &support,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "read",
                "read_media",
                "fetch",
                "websearch",
                "meme",
                "image_generate",
                "image_edit",
            ]
        );
        assert!(agent_permission_allows_name(
            Some(&support),
            AgentPermissionCategory::Skill,
            "memory-generation",
        ));
    }

    #[test]
    fn legal_tool_resolver_should_degrade_missing_agent_without_stopping_fixed_tools() {
        let config = AppConfig::default();
        let agent = whitelist_agent(&[]);
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("config")),
            CachedRuntimeToolSchema::builtin(test_definition("update_todo")),
            CachedRuntimeToolSchema::mcp(
                "server-id",
                "server-name",
                "server-name_search",
                None,
                test_definition("search"),
            ),
        ];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["update_todo"]);
    }

    #[test]
    fn legal_tool_resolver_matches_mcp_permission_by_provider_tool_name_only() {
        let mut agent = whitelist_agent(&[]);
        // 带 server 前缀的旧写法不再被识别，名单里只剩这一条时工具不挂载。
        agent.permission_control.mcp_tool_names = vec!["server-id::search".to_string()];
        let config = AppConfig::default();
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![CachedRuntimeToolSchema::mcp(
            "server-id",
            "server-name",
            "server-name_search",
            None,
            test_definition("search"),
        )];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        assert!(resolved.attached.is_empty());

        // 模型实际调用名是唯一身份。
        agent.permission_control.mcp_tool_names = vec!["search".to_string()];
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        assert_eq!(resolved.attached.len(), 1);
    }

    #[test]
    fn legal_tool_resolver_skips_mcp_with_a_runtime_compatibility_error() {
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![CachedRuntimeToolSchema::mcp(
            "server-id",
            "server-name",
            "中文成员_search",
            Some("MCP 组成员名规范化后没有可用字符，工具无法挂载".to_string()),
            test_definition("search"),
        )];
        let resolved = resolve_legal_runtime_tools(
            &AppConfig::default(),
            &test_api(),
            &whitelist_agent(&[]),
            &policy,
            Some(&test_memory_context(true)),
            &tools,
        );

        assert!(resolved.attached.is_empty());
        assert_eq!(
            resolved.manifest[0].get("reason").and_then(Value::as_str),
            Some("MCP 组成员名规范化后没有可用字符，工具无法挂载")
        );
    }

    #[test]
    fn legal_tool_resolver_should_remove_memory_tools_when_agent_memory_is_disabled() {
        let agent = whitelist_agent(&[]);
        let config = AppConfig::default();
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("remember")),
            CachedRuntimeToolSchema::builtin(test_definition("recall")),
        ];
        let memory = test_memory_context(false);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert!(names.is_empty());
    }

    #[test]
    fn legal_tool_resolver_should_skip_media_tools_without_default_models() {
        let agent = whitelist_agent(&["image_generate", "image_edit", "read_media"]);
        let mut config = AppConfig::default();
        config.image_generation_model_id = None;
        config.vision_api_config_id = None;
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("image_generate")),
            CachedRuntimeToolSchema::builtin(test_definition("image_edit")),
            CachedRuntimeToolSchema::builtin(test_definition("read_media")),
        ];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        assert!(resolved.attached.is_empty());
        assert_eq!(resolved.manifest.len(), 3);

        config.image_generation_model_id = Some("provider-a::model-a".to_string());
        config.vision_api_config_id = Some("vision-a".to_string());
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["image_generate", "image_edit", "read_media"]);
    }

    #[test]
    fn legal_tool_resolver_should_gate_image_to_video_on_video_model() {
        let agent = whitelist_agent(&["image_to_video"]);
        let mut config = AppConfig::default();
        // 只配置生图模型时，图生视频不应挂载
        config.image_generation_model_id = Some("provider-a::model-a".to_string());
        config.image_to_video_model_id = None;
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![CachedRuntimeToolSchema::builtin(test_definition("image_to_video"))];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        assert!(resolved.attached.is_empty());

        config.image_to_video_model_id = Some("provider-a::video".to_string());
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["image_to_video"]);
    }

    #[test]
    fn legal_tool_resolver_should_attach_read_media_when_model_supports_image_without_vision() {
        // 对话模型本身支持图片输入时，即使未配置多模态分析模型也应挂载 read_media，
        // 图片走直返通道；音频/视频调用时再按配置报错。
        let agent = whitelist_agent(&["read_media"]);
        let mut config = AppConfig::default();
        config.vision_api_config_id = None;
        let mut api = test_api();
        api.enable_image = true;
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![CachedRuntimeToolSchema::builtin(test_definition("read_media"))];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &api,
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["read_media"]);
    }

    #[test]
    fn legal_tool_resolver_should_skip_read_media_when_no_image_support_and_no_vision() {
        // 对话模型不支持图片且未配置多模态分析模型时，read_media 无可用通道，不挂载。
        let agent = whitelist_agent(&["read_media"]);
        let mut config = AppConfig::default();
        config.vision_api_config_id = None;
        let mut api = test_api();
        api.enable_image = false;
        let policy = RuntimeToolPolicy {
            conversation_resolved: true,
            local_conversation: true,
            ..RuntimeToolPolicy::default()
        };
        let tools = vec![CachedRuntimeToolSchema::builtin(test_definition("read_media"))];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &api,
            &agent,
            &policy,
            Some(&memory),
            &tools,
        );
        assert!(resolved.attached.is_empty());
    }

    #[test]
    fn legal_tool_resolver_should_skip_context_sensitive_tools_when_conversation_read_fails() {
        let agent = whitelist_agent(&[]);
        let config = AppConfig::default();
        let tools = vec![
            CachedRuntimeToolSchema::builtin(test_definition("timer")),
            CachedRuntimeToolSchema::builtin(test_definition("plan")),
            CachedRuntimeToolSchema::builtin(test_definition("update_todo")),
        ];
        let memory = test_memory_context(true);
        let resolved = resolve_legal_runtime_tools(
            &config,
            &test_api(),
            &agent,
            &RuntimeToolPolicy::default(),
            Some(&memory),
            &tools,
        );
        let names = resolved
            .attached
            .iter()
            .map(|tool| tool.definition.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["update_todo"]);
    }
}
