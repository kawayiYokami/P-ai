// ==================== 外部智能体扫描 ====================
//
// 扫出本机装了哪些外部智能体，供前端「外部智能体」页展示。只读：不装、不写配置、
// 不持久化，每次调用现扫。
//
// # 为什么候选清单写死在后端
//
// 前端只需要知道「装了什么」，不需要知道「能装什么」。把清单放在这一层，加一个新
// 候选就是加一行常量，不用同时改前后端两处。
//
// # 进程树
//
// 这一轮**不启动任何候选进程**，只做 PATH 解析：一次点击要过 5 条候选，而它们大多是
// Node 程序（冷启动数秒到十几秒），绑在扫描链路上就是「点一下卡十几秒」。版本要真跑一次
// 才知道，不属于「本机装了什么」这个问题的答案。
//
// 收尸能力（`Reaped` / `kill_tree_after_timeout`）留在这里给真正起进程的地方用：
// 模型发现复用同一套作业对象，不另造。
//
// # 与既有 PATH 查找的关系
//
// `features/system/commands/desktop_tools.rs` 的 `command_exists_in_path` 与
// `features/system/tools/terminal/runtime.rs` 的 `path_lookup_first` 都在做同一件事，
// 但它们只回答「在不在」、且不解析 npm 垫片那一类 `.cmd`。这里需要「解析到绝对路径 +
// 按 `program_extensions` 的白名单展开扩展名」，所以自带一份。这是一个已知的重复点。

/// 一份外部智能体候选。
struct ExternalAgentCandidate {
    /// 对应的适配器：claude | codex | acp
    backend: &'static str,
    /// 展示名。
    display_name: &'static str,
    /// 可执行文件名。
    program: &'static str,
}

/// 候选清单。加一家就往这里加一行。
pub(crate) const EXTERNAL_AGENT_CANDIDATES: &[ExternalAgentCandidate] = &[
    ExternalAgentCandidate {
        backend: "claude",
        display_name: "Claude Code",
        program: "claude",
    },
    // CodeBuddy 是 Claude Code 的 fork：参数组与 stream-json 事件形状和 claude 同形，
    // 走的是同一个适配器（见 `external_turn.rs` 的 `external_cli_target`）。
    // 它没有 claude 的 `list_models` 控制请求（实测回
    // `Unknown control request subtype: list_models`），所以模型发现拿不到列表，
    // 会落到「unsupported」，模型行由用户自己填。
    ExternalAgentCandidate {
        backend: "codebuddy",
        display_name: "CodeBuddy",
        program: "codebuddy",
    },
    ExternalAgentCandidate {
        backend: "codex",
        display_name: "Codex CLI",
        program: "codex",
    },
    ExternalAgentCandidate {
        backend: "acp",
        display_name: "opencode",
        program: "opencode",
    },
    // Qoder CLI 用全局开关进 ACP 模式（`--yolo --acp`），不是 `acp` 子命令。
    // `--yolo` 是它 headless ACP 必须的：不带就会在每个工具调用上等权限确认，
    // 无人应答直接挂住。参数口径照 multica 的 qoder 适配器。
    ExternalAgentCandidate {
        backend: "qoder",
        display_name: "Qoder CLI",
        // 官方二进制名是 qoder（npm 包名才是 @qoder-ai/qodercli）；
        // 按旧名 qodercli 扫会漏掉脚本装的真身。
        program: "qoder",
    },
    // Antigravity CLI 走 `acp` 子命令：`agy acp` 启动 stdio 服务。
    ExternalAgentCandidate {
        backend: "agy",
        display_name: "Antigravity",
        program: "agy",
    },
    // pi 走 headless JSON 事件流，不是 ACP：`pi -p --mode json` 一次调用吐一串 JSONL
    // 然后退出。参数与事件口径见 `external-agent` crate 的 `pi.rs`。
    ExternalAgentCandidate {
        backend: "pi",
        display_name: "Pi",
        program: "pi",
    },
    // 下面五家都走 ACP 底座，差别只在可执行名与启动参数（口径见 `acp_launch`）。
    // 五家本机均未安装，参数按官方文档 + 参考实现双核对，装上后第一件事是各跑一轮验参数。
    ExternalAgentCandidate {
        backend: "kimi",
        display_name: "Kimi Code CLI",
        program: "kimi",
    },
    // Kiro CLI 的 `--trust-all-tools` 只被 2.x 接受；3.x 会拒绝该参数（官方 V3 迁移页）。
    ExternalAgentCandidate {
        backend: "kiro",
        display_name: "Kiro CLI",
        program: "kiro-cli",
    },
    ExternalAgentCandidate {
        backend: "traecli",
        display_name: "Trae CLI",
        program: "traecli",
    },
    ExternalAgentCandidate {
        backend: "grok",
        display_name: "Grok CLI",
        program: "grok",
    },
    ExternalAgentCandidate {
        backend: "devin",
        display_name: "Devin CLI",
        program: "devin",
    },
    // DeepSeek Harness：不是 ACP，也不是 claude 的 stream-json，走自己的 headless
    // NDJSON（`dsh --profile headless --json -`，任务从 stdin 读到 EOF 才开始）。
    // 首次运行会自动 scaffold `~/.dsh/profiles/headless/`，不需要用户预先装 profile。
    // 凭据在 dsh 自己的 `~/.dsh/.credentials.yaml` 里，缺 key 时它会回
    // `reason.kind = "error"` + `code = "AUTH"`。
    ExternalAgentCandidate {
        backend: "dsh",
        display_name: "DeepSeek Harness",
        program: "dsh",
    },
    // GitHub Copilot CLI：`--output-format json` 的 NDJSON 事件流，prompt 走 stdin。
    // Windows 上 npm 只装 `.cmd` 垫片，`%*` 展开会把带引号的多行 prompt 重新分词，
    // 适配器因此从 shim 反推包内原生 exe 直接起（见 `copilot.rs`）。
    ExternalAgentCandidate {
        backend: "copilot",
        display_name: "GitHub Copilot CLI",
        program: "copilot",
    },
    // Meta Muse Code：MSP 协议（JSON-RPC over stdio，`muse serve` 起进程），与 ACP
    // 同族不同词汇。审批是会话属性而非启动参数，`--disable-sandbox` 被适配器挡在
    // 配置之外（桌面机没有容器这层边界，沙箱是唯一那道门）。
    ExternalAgentCandidate {
        backend: "muse",
        display_name: "Muse Code",
        program: "muse",
    },
];

/// 收尸时的轮询间隔。
///
/// `TerminateJobObject` 只是「请求终止」，不同步等待；`ActiveProcesses` 在退出过程中
/// 递减。所以不能睡一觉就看一眼——那在带杀软或 CI 的机器上会偶发红。
const KILL_POLL: std::time::Duration = std::time::Duration::from_millis(20);

/// 收尸轮询的上限。超过这个时间还没归零就照实报数字，不假装干净。
#[cfg(windows)]
const KILL_DEADLINE: std::time::Duration = std::time::Duration::from_secs(1);

/// 扫到的一份外部智能体。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DetectedExternalAgent {
    /// 对应的适配器：claude | codex | acp
    backend: String,
    /// 展示名，例如 "Claude Code"
    display_name: String,
    /// 可执行文件名
    program: String,
    /// 解析到的绝对路径；本机没有这个程序时是空串。
    path: String,
    /// `--version` 的输出首行。扫描阶段恒为 None（不启动进程），留给后续的异步补全。
    version: Option<String>,
    /// 本机 PATH 里有没有这个程序。
    ///
    /// 候选表列的是「PAI 支持什么」，这份结果列的是「本机有什么」：没装的也要返回，
    /// 前端把它们放进「未检测到」那一组，以禁用态显示，而不是整条不出现。
    detected: bool,
    /// 这个外部智能体现在能不能用。扫描阶段等于 `detected`——只回答「路径解析到了没有」。
    ///
    /// 「装了但跑不起来」需要真跑一次才知道，那是版本探测那条慢速通道的结论，
    /// 不在一次点击的路径上。
    available: bool,
    /// 如果本机已经有一个人格启用成这个外部智能体，给它的人格 id；没有就是 None。
    enabled_agent_id: Option<String>,
    /// 已启用时那份人格上绑定的模型，给模型行的初始值用；没启用或没绑就是 None。
    model: Option<String>,
    /// 已启用时那份人格上绑定的思考档位；`None` 表示不覆盖，由外部智能体自己的配置决定。
    thinking_level: Option<String>,
}

/// 扫一遍本机的外部智能体。
///
/// 返回**候选表里的全部条目**，本机没有的也在里面（`detected = false`、`path` 为空）。
/// 这个页面既要回答「本机有什么」，也要让人看见「PAI 还支持什么、缺哪一家」——
/// 未安装的以禁用态分在单独一组，不跟已就绪的混在一起。
///
/// 整轮只做 LookPath，不启动任何候选进程：一轮是几条 PATH 查找与 `is_file` 检查，
/// 毫秒级。版本要真跑一次才知道，不在点一下的路径上。
#[tauri::command]
async fn scan_external_agents(app: AppHandle) -> Vec<DetectedExternalAgent> {
    // 命中=fs::read_dir/read_to_string 经=resolve_program_path：每个候选都要把 PATH 逐目录
    // read_dir 找可执行文件，再读人格配置比对，是成串磁盘遍历。
    let found = offload_blocking("scan_external_agents", move || {
        let state = app.state::<AppState>();
        Ok(scan_external_agents_inner(&state))
    })
    .await;
    found.unwrap_or_else(|err| {
        runtime_log_error(format!("[外部agent] 失败 任务=扫描外部智能体 异常={err}"));
        Vec::new()
    })
}

/// 命令体：桌面端命令与 Web 端 JSON-RPC 共用这一份。
fn scan_external_agents_inner(state: &AppState) -> Vec<DetectedExternalAgent> {
    let started = std::time::Instant::now();
    let data_path = state.data_path.clone();

    let mut found: Vec<DetectedExternalAgent> = EXTERNAL_AGENT_CANDIDATES
        .iter()
        .map(probe_candidate)
        .collect();

    runtime_log_info(format!(
        "[外部agent] 外部智能体扫描完成 候选数={} 命中数={} 耗时={}ms",
        EXTERNAL_AGENT_CANDIDATES.len(),
        found.iter().filter(|item| item.detected).count(),
        started.elapsed().as_millis()
    ));

    // 人格列表只读一次：每条候选都要判「是不是已经启用过」，逐条读目录是白费 IO。
    let agents = match read_agents_dir_outcome(&data_path) {
        Ok(agents) => agents,
        Err(err) => {
            runtime_log_warn(format!(
                "[外部agent] 读取人格列表失败，enabledAgentId 一律留空: {err}"
            ));
            Vec::new()
        }
    };
    apply_enabled_agent_values(&mut found, &agents);
    found
}

/// 把「本机已启用的那份人格」上的值回填到扫描结果里。
///
/// 前端靠这三样初始化开关与模型行：`enabledAgentId` 决定开关默认打开，
/// `model` / `thinkingLevel` 决定模型行与档位下拉的初始值。只读一次人格列表，
/// 不逐条读目录。
fn apply_enabled_agent_values(detected: &mut [DetectedExternalAgent], agents: &[AgentProfile]) {
    for item in detected {
        let enabled = find_enabled_external_agent_id(agents, &item.backend, &item.program)
            .and_then(|id| agents.iter().find(|agent| agent.id == id));
        item.enabled_agent_id = enabled.map(|agent| agent.id.clone());
        // 模型与档位直接从已启用那份人格上取，不另存一份副本。
        let spec = enabled.and_then(|agent| agent.external.as_ref());
        item.model = spec.and_then(|spec| spec.model.clone());
        item.thinking_level = spec.and_then(|spec| spec.thinking_level.clone());
    }
}

/// 探测一份候选。**只做 LookPath**，不启动对方的进程。
///
/// 这里刻意不跑 `--version`：点一次「重新扫描」要过一遍候选，而它们大多是 Node 程序，
/// 冷启动动辄数秒（本机实测 opencode 2489ms、codex 734ms），绑在扫描链路上就是
/// 「点一下卡十几秒」。发现轮只回答「装了没有」，版本是另一条慢速通道的事。
///
/// 路径解析不到＝没装，照样返回一条，`detected = false`、`path` 为空：前端把它放进
/// 「未检测到」那一组，以禁用态显示。
fn probe_candidate(candidate: &ExternalAgentCandidate) -> DetectedExternalAgent {
    let path = resolve_program_path(candidate.program);
    let detected = path.is_some();
    DetectedExternalAgent {
        backend: candidate.backend.to_string(),
        display_name: candidate.display_name.to_string(),
        program: candidate.program.to_string(),
        path: path
            .map(|resolved| resolved.to_string_lossy().to_string())
            .unwrap_or_default(),
        // 扫描阶段不探测版本；字段保留给后续的异步补全。
        version: None,
        detected,
        // 解析到路径就算装上了。跑不跑得起来要真跑一次才知道，不该挂在一次点击上。
        available: detected,
        enabled_agent_id: None,
        model: None,
        thinking_level: None,
    }
}

/// 按 PATH 解析可执行文件的绝对路径。
fn resolve_program_path(program: &str) -> Option<std::path::PathBuf> {
    let path_value = std::env::var_os("PATH")?;
    let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path_value).collect();
    resolve_program_in(program, &dirs, &program_extensions())
}

/// 候选文件名里要试的扩展名。
///
/// Windows：先读 `PATHEXT`（用户可能改过），再补齐白名单里缺的那几项——`PATHEXT` 默认
/// 不含 `.PS1`，而这里也刻意不收它。其它平台没有扩展名这一说。
///
/// **为什么不收 `.ps1`**：扫描能解析出一个 `.ps1` 不等于跑得起来。真跑一轮走的是
/// `external_agent_process::runner` 的 `resolve_program_from_env`（按 `PATHEXT` 找）
/// 加 `Command::new`，两者都不认识 `.ps1`。收进来的后果是「界面显示可用、点发送必失败」，
/// 而这种失败没有任何指向性——用户无从判断是没装好还是产品不支持。
/// 要支持 `.ps1`，得先让运行期也包一层 `powershell -File`，两处一起改才算数。
///
/// `PATHEXT` 里还有 `.VBS` / `.JS` / `.WSF` 这些，我们同样起不来（运行期直接 spawn），
/// 同名 `.vbs` 排在 `.cmd` 前面时会先命中一个起不来的文件，所以这里按白名单过滤，
/// 不是照抄 `PATHEXT`。
fn program_extensions() -> Vec<String> {
    #[cfg(windows)]
    {
        /// 我们真能起的扩展名，也是尝试顺序。
        const SUPPORTED: [&str; 3] = [".cmd", ".bat", ".exe"];

        let mut extensions: Vec<String> = Vec::new();
        if let Some(pathext) = std::env::var_os("PATHEXT") {
            for part in pathext.to_string_lossy().split(';') {
                let ext = part.trim().to_ascii_lowercase();
                if !ext.is_empty() && SUPPORTED.contains(&ext.as_str()) && !extensions.contains(&ext) {
                    extensions.push(ext);
                }
            }
        }
        for ext in SUPPORTED {
            let ext = ext.to_string();
            if !extensions.contains(&ext) {
                extensions.push(ext);
            }
        }
        extensions
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// 在一组目录里找 `program`。
///
/// 顺序：**扩展名优先、裸名垫底**。Windows 上同名的无扩展名文件几乎都是 npm 放的 sh
/// 脚本，直接 spawn 会报「不是有效的 Win32 应用」，所以必须让 `.cmd` / `.exe` 先命中。
/// Unix 的 `extensions` 为空，等价于只试原名。
///
/// 带路径分隔符的输入当作显式路径，直接判存在。
fn resolve_program_in(
    program: &str,
    dirs: &[std::path::PathBuf],
    extensions: &[String],
) -> Option<std::path::PathBuf> {
    let program_path = std::path::Path::new(program);
    let has_separator = program_path.components().count() > 1;
    if program_path.is_absolute() || has_separator {
        return program_path.is_file().then(|| program_path.to_path_buf());
    }

    let mut names = Vec::with_capacity(extensions.len() + 1);
    if program_path.extension().is_none() {
        for ext in extensions {
            names.push(format!("{program}{ext}"));
        }
    }
    names.push(program.to_string());

    for dir in dirs {
        for name in &names {
            let full = dir.join(name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// 跑 `<path> --version` 探针已随「扫描只做 LookPath」一并移除：
/// 版本不再挂在一次点击上，需要它时再按平台起独立的一轮。
///
/// 收尸能力保留在下方（`Reaped` / `kill_tree_after_timeout`），模型发现复用同一套。

/// 收尸的结果。
struct Reaped {
    /// 作业对象是否真的挂上了。为假时这次只杀掉了直接子进程。
    attached: bool,
    /// 仍存活的进程数；`None` 表示查不出来或不适用。
    leftover: Option<u32>,
}

/// 超时之后的收尸。
///
/// `TerminateJobObject` 只是请求终止，不同步等待，作业里的进程数在退出过程中递减，
/// 所以这里轮询到归零或到上限，而不是睡一觉看一眼。
async fn kill_tree_after_timeout(job: JobMarker, pid: u32, label: &str) -> Reaped {
    #[cfg(windows)]
    {
        let _ = pid;
        match job {
            JobMarker::Attached(job) => {
                // TerminateJobObject 立刻打掉作业里所有进程，比等 Drop 关句柄确定。
                job.terminate();
                let deadline = std::time::Instant::now() + KILL_DEADLINE;
                loop {
                    match job.active_processes() {
                        Some(0) => {
                            return Reaped {
                                attached: true,
                                leftover: Some(0),
                            }
                        }
                        // 查不出来就别假装干净：如实报 None，调用方按「没收干净」处理。
                        None => {
                            runtime_log_warn(format!(
                                "[外部agent] 收尸后查不出作业里的进程数 label={label} pid={pid}"
                            ));
                            return Reaped {
                                attached: true,
                                leftover: None,
                            };
                        }
                        Some(_) => {
                            if std::time::Instant::now() >= deadline {
                                break;
                            }
                            tokio::time::sleep(KILL_POLL).await;
                        }
                    }
                }
                let left = job.active_processes();
                runtime_log_warn(format!(
                    "[外部agent] 收尸到上限仍未归零 label={label} pid={pid} 剩余={left:?}"
                ));
                Reaped {
                    attached: true,
                    leftover: left,
                }
            }
            JobMarker::Absent => {
                // 作业对象没挂上，超时只能杀掉直接子进程，孙进程会留成孤儿。
                // 这是个必须报出来的降级，不能静默。
                runtime_log_warn(format!(
                    "[外部agent] 作业对象未挂上，本次超时只能杀直接子进程 label={label} pid={pid}"
                ));
                Reaped {
                    attached: false,
                    leftover: None,
                }
            }
        }
    }
    #[cfg(unix)]
    {
        let _ = job;
        let _ = label;
        if pid != 0 {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        tokio::time::sleep(KILL_POLL).await;
        // Unix 侧没有作业对象可查，交给进程组信号；查不出数字就报 None，不报 0。
        Reaped {
            attached: true,
            leftover: None,
        }
    }
}

/// 作业句柄的平台别名：Windows 下是真正的 Job，其它平台只是个占位。
#[cfg(windows)]
enum JobMarker {
    Attached(external_agent::runner::job::Job),
    Absent,
}

#[cfg(windows)]
impl JobMarker {
    /// 作业对象是否真的挂上了。为假时超时只能杀直接子进程。
    fn is_attached(&self) -> bool {
        matches!(self, JobMarker::Attached(_))
    }
}

#[cfg(not(windows))]
struct JobMarker;

#[cfg(not(windows))]
impl JobMarker {
    /// Unix 靠进程组信号收尸，没有「挂不上」这种状态。
    fn is_attached(&self) -> bool {
        true
    }
}

/// 平台无关地拿一个作业标记出来。
#[cfg(windows)]
fn job_marker(pid: u32) -> JobMarker {
    match external_agent::runner::job::Job::attach(pid) {
        Some(job) => JobMarker::Attached(job),
        None => JobMarker::Absent,
    }
}

#[cfg(not(windows))]
fn job_marker(_pid: u32) -> JobMarker {
    JobMarker
}

/// 某个路径对应的 `--version` 命令。
/// 拼 `.cmd` / `.bat` 的 `cmd /C` 命令行。
///
/// 抽成纯函数是为了能直接断言产出的字符串：这里一旦退回 `command.arg(path)`，含空格或
/// `&` 的路径就会被 cmd 拆成多条命令，而「跑得通」的用例抓不到这种退化。
///
/// 路径与每个参数都自己加引号，不走 std 的 quoting——它只在含空格/制表时才加引号，
/// `C:\a&b\codex.cmd` 这种会被当成两条命令。
///
/// 已知残留：路径里的 `%NAME%` 仍会被 cmd 展开。要不要支持含 `%` 的安装路径不在这个
/// 函数的能力范围内，写在这里是为了不让下一个人以为已经处理过。
#[cfg(windows)]
fn cmd_c_line(path: &std::path::Path, args: &[&str]) -> String {
    let mut line = format!("\"{}\"", path.display());
    for arg in args {
        line.push(' ');
        line.push_str(&quote_cmd_arg(arg));
    }
    format!("/C \"{line}\"")
}

/// 给单个参数加引号，只在不加就会被 cmd 拆开时才加。
///
/// 注意 `%` 不在这个集合里：引号挡不住 cmd 的 `%NAME%` 展开，加进来只会让人误以为
/// 已经处理了。
#[cfg(windows)]
fn quote_cmd_arg(arg: &str) -> String {
    let needs_quotes = arg.is_empty()
        || arg
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '&' | '|' | '<' | '>' | '^' | '"'));
    if needs_quotes {
        // cmd 里引号内转义是双写。
        format!("\"{}\"", arg.replace('"', "\"\""))
    } else {
        arg.to_string()
    }
}

/// 构造「用这个可执行文件跑这些参数」的命令。
///
/// Windows 上只有 `.exe` 能直接 spawn。`.cmd` / `.bat` 要走 `cmd /S /C`——npm 分发的
/// 程序大多落在这两类上，直接 spawn 会报「不是有效的 Win32 应用」。模型发现走的是
/// 同一套可执行文件，所以共用这一处。
#[cfg(windows)]
fn cli_command(path: &std::path::Path, args: &[&str]) -> tokio::process::Command {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "cmd" | "bat" => {
            let mut command = tokio::process::Command::new("cmd");
            command.arg("/S");
            command.raw_arg(cmd_c_line(path, args));
            command
        }
        _ => {
            let mut command = tokio::process::Command::new(path);
            for arg in args {
                command.arg(arg);
            }
            command
        }
    }
}

#[cfg(not(windows))]
fn cli_command(path: &std::path::Path, args: &[&str]) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(path);
    for arg in args {
        command.arg(arg);
    }
    command
}

// ==================== 测试 ====================

#[cfg(test)]
mod external_agent_scan_tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pai-external-agent-scan-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    fn touch(path: &std::path::Path) {
        std::fs::write(path, b"").expect("造文件");
    }

    #[test]
    fn finds_bare_name_and_every_extension_in_order() {
        let dir = temp_dir("exts");
        let exts = vec![".cmd".to_string(), ".bat".to_string(), ".exe".to_string()];

        // 只有 .cmd：npm 垫片那种形状。
        touch(&dir.join("claude.cmd"));
        assert_eq!(
            resolve_program_in("claude", &[dir.clone()], &exts),
            Some(dir.join("claude.cmd"))
        );

        // 只有 .bat：老式批处理分发。
        touch(&dir.join("codebuddy.bat"));
        assert_eq!(
            resolve_program_in("codebuddy", &[dir.clone()], &exts),
            Some(dir.join("codebuddy.bat"))
        );

        // 只有无扩展名的脚本。
        touch(&dir.join("opencode"));
        assert_eq!(
            resolve_program_in("opencode", &[dir.clone()], &exts),
            Some(dir.join("opencode"))
        );

        // 已带扩展名的输入不再二次拼扩展名。
        assert_eq!(
            resolve_program_in("claude.cmd", &[dir.clone()], &exts),
            Some(dir.join("claude.cmd"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 同名的无扩展名脚本（npm 的 sh 垫片）与 `.cmd` 并存时，必须选中能执行的 `.cmd`。
    #[test]
    fn prefers_executable_extension_over_bare_script() {
        let dir = temp_dir("prefer-cmd");
        let exts = vec![".cmd".to_string(), ".bat".to_string(), ".exe".to_string()];
        touch(&dir.join("codex"));
        touch(&dir.join("codex.cmd"));
        assert_eq!(
            resolve_program_in("codex", &[dir.clone()], &exts),
            Some(dir.join("codex.cmd")),
            "裸名是 npm 的 sh 脚本，spawn 不起来；必须优先能执行的 .cmd"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn returns_none_when_program_is_absent() {
        let dir = temp_dir("absent");
        let exts = vec![".cmd".to_string(), ".exe".to_string()];
        assert_eq!(resolve_program_in("does-not-exist", &[dir.clone()], &exts), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_path_is_checked_directly() {
        let dir = temp_dir("explicit");
        let file = dir.join("claude.cmd");
        touch(&file);
        assert_eq!(
            resolve_program_in(&file.to_string_lossy(), &[], &[]),
            Some(file.clone())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn candidate_list_covers_the_required_programs() {
        let programs: Vec<&str> = EXTERNAL_AGENT_CANDIDATES
            .iter()
            .map(|candidate| candidate.program)
            .collect();
        for required in [
            "claude",
            "codebuddy",
            "codex",
            "opencode",
            "qoder",
            "agy",
            "pi",
            "kimi",
            "kiro-cli",
            "traecli",
            "grok",
            "devin",
            "dsh",
            "copilot",
            "muse",
        ] {
            assert!(
                programs.contains(&required),
                "候选清单必须覆盖 {required}，实际 {programs:?}"
            );
        }
        // backend 取值就是启动方式：每家在 `external_turn.rs` 的分派里给全自己的启动参数。
        for candidate in EXTERNAL_AGENT_CANDIDATES {
            assert!(
                matches!(
                    candidate.backend,
                    "claude"
                        | "codebuddy"
                        | "codex"
                        | "acp"
                        | "qoder"
                        | "agy"
                        | "pi"
                        | "kimi"
                        | "kiro"
                        | "traecli"
                        | "grok"
                        | "devin"
                        | "dsh"
                        | "copilot"
                        | "muse"
                ),
                "未知 backend={}",
                candidate.backend
            );
        }
    }

    /// 走 ACP 的候选，`acp_launch` 就必须认得它——否则扫描能扫到、启用后却起不来。
    ///
    /// 范围只覆盖走 ACP 的那几家：`claude` / `codebuddy` / `codex` / `dsh` / `pi` 各有
    /// 专用适配器，启动参数由各自模块的守卫负责，不在这里判。
    ///
    /// 候选表里的每一家都必须能被 `external_cli_target` 解析出通道。
    ///
    /// 断言的是**不填 program 时解析出的缺省程序名**，不是「带上自己名字能不能解析出东西」。
    /// 后者恒真：`external_cli_target` 的 `explicit.unwrap_or(default_program)` 让显式值永远
    /// 胜出，所以无论 backend 上挂的是谁的程序，它都会原样返回那个名字——这正是 gemini
    /// 当初漏过去的原因（backend 标成 `acp`，拿到 opencode 的缺省程序名，两条守卫都认为没问题）。
    ///
    /// 这条防的是「扫描能扫到、启用后却起不来」：候选表加了人、分派那边没加分支时，
    /// 它会落进 `acp_launch` 的兜底，查不到就返回 `None`；或者 backend 复用了别家的值，
    /// 缺省程序名就不再是它自己——两种情况都在这里红。
    #[test]
    fn every_candidate_resolves_to_a_cli_target() {
        for candidate in EXTERNAL_AGENT_CANDIDATES {
            let (_, default_program) = external_cli_target(candidate.backend, None)
                .unwrap_or_else(|| {
                    panic!(
                        "候选 {} 的 backend={} 在 external_cli_target 里查不到通道，装上也起不来",
                        candidate.program, candidate.backend
                    )
                });
            assert!(
                !default_program.is_empty(),
                "候选 {} 的缺省程序名不能为空",
                candidate.program
            );
            assert_eq!(
                default_program, candidate.program,
                "候选 {} 在没填 program 时会去起 {}：backend={} 上挂着别家的程序",
                candidate.program, default_program, candidate.backend
            );
        }
    }

    #[test]
    fn every_acp_candidate_resolves_to_launch_args() {
        for candidate in EXTERNAL_AGENT_CANDIDATES {
            // 不走 ACP 的那几家：各自有专用适配器，启动参数不由 `acp_launch` 决定。
            // 漏一家这里就会 panic——候选表加人时先想清楚它走哪条通道。
            if matches!(
                candidate.backend,
                "claude" | "codebuddy" | "codex" | "dsh" | "pi" | "copilot" | "muse"
            ) {
                continue;
            }
            let (program, args) = external_agent::acp::acp_launch(candidate.backend)
                .unwrap_or_else(|| {
                    panic!(
                        "候选 {} 的 backend={} 在 acp_launch 里查不到启动参数，装上也起不来",
                        candidate.program, candidate.backend
                    )
                });
            assert!(
                !args.is_empty(),
                "候选 {} 的启动参数不能为空，空参数会让外部智能体退回交互模式",
                candidate.program
            );
            // 每一家都要比，不再给 `acp` 豁免：缺省程序名与候选表的 program 是同一个东西，
            // 豁免掉它等于让「backend 名 ≠ 可执行体名」的那种错配永远不被发现。
            assert_eq!(
                program, candidate.program,
                "候选 {} 的可执行名与 acp_launch 的默认程序名不一致",
                candidate.backend
            );
        }
    }

    /// `cmd /C` 命令行必须自己给路径加引号，否则含空格或 `&` 的安装路径会被拆开。
    ///
    /// 断言的是产出的字符串，不是「跑不跑得通」——退回 `command.arg(path)` 时，
    /// 路径里没有特殊字符的情形照样跑得通，只有看字符串才发现引号没了。
    #[cfg(windows)]
    #[test]
    fn cmd_c_line_quotes_the_path_and_keeps_args_separate() {
        assert_eq!(
            cmd_c_line(
                std::path::Path::new(r"C:\a&b\codex.cmd"),
                &["--version"]
            ),
            r#"/C ""C:\a&b\codex.cmd" --version""#,
            "含 & 的路径必须整个进出引号，否则 cmd 会当成两条命令"
        );
        assert_eq!(
            cmd_c_line(
                std::path::Path::new(r"C:\Program Files\nodejs\codex.cmd"),
                &["--version"]
            ),
            r#"/C ""C:\Program Files\nodejs\codex.cmd" --version""#,
            "含空格的路径同样必须加引号"
        );
        // 参数里带空格时不能糊在一起。
        assert_eq!(
            cmd_c_line(std::path::Path::new(r"C:\x\claude.cmd"), &["--flag", "a b"]),
            r#"/C ""C:\x\claude.cmd" --flag "a b"""#,
            "每个参数各自成词，值里有空格要自己加引号"
        );
    }

    /// 只认真能起的扩展名：`PATHEXT` 里的 `.vbs` / `.js` 起不来，不能排在前面先命中。
    ///
    /// `.ps1` 也在这张"不收"的清单里——不是它永远不能跑，而是运行期没有对应的启动方式
    /// （见 `program_extensions` 的注释）。哪天运行期补上了 `powershell -File`，这条测试
    /// 会和扫描行为一起变红，提醒把两处一起放开。
    #[cfg(windows)]
    #[test]
    fn program_extensions_ignores_ones_we_cannot_start() {
        let extensions = program_extensions();
        for ext in ["cmd", "exe", "bat"] {
            assert!(
                extensions.iter().any(|item| item == &format!(".{ext}")),
                "扩展名清单必须含 .{ext}，实际 {extensions:?}"
            );
        }
        for unusable in [
            ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".msc", ".com",
        ] {
            assert!(
                !extensions.iter().any(|item| item == unusable),
                "{unusable} 我们起不来（cli_command 只处理 cmd/bat/exe），不能留在清单里：{extensions:?}"
            );
        }
    }

    /// 造一份带 `external` 的人格。
    ///
    /// 走 serde 而不是逐字段摆：`AgentProfile` 每个字段都带 `default`，只有这里在乎的
    /// 三项需要给值，其余缺失会被补成合法空值。
    fn agent_with_external(id: &str, backend: &str, program: Option<&str>) -> AgentProfile {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": id,
            "external": { "backend": backend, "program": program, "cwd": null },
        }))
        .expect("构造带 external 的人格")
    }

    /// 认人口径：`backend` 忽略大小写、`program` 比文件名主干。
    ///
    /// 这是扫描回填、启用、停用共用的唯一判据。任一条退化成原样比较，前端开关的初始
    /// 状态就会错成「没启用」——人格里存的是裸名、扫描给的是绝对路径，恰好永远不等。
    #[test]
    fn identity_matching_ignores_backend_case_and_compares_program_stem() {
        let agents = vec![agent_with_external(
            "a1",
            "ACP",
            Some(r"C:\Users\x\AppData\Roaming\npm\codex.cmd"),
        )];
        assert_eq!(
            find_enabled_external_agent_id(&agents, "acp", "codex"),
            Some("a1".to_string()),
            "backend 大小写不同、program 一边绝对路径一边裸名，仍是同一个外部智能体"
        );

        assert_eq!(
            find_enabled_external_agent_id(&agents, "claude", "codex"),
            None,
            "backend 不同就不是同一条"
        );

        // program 为 None 表示用该 backend 的默认名。
        let default_named = vec![agent_with_external("a2", "acp", None)];
        assert_eq!(
            find_enabled_external_agent_id(&default_named, "ACP", "acp"),
            Some("a2".to_string()),
            "没写 program 时按 backend 默认名认"
        );

        // 用户手工建了两条同 backend+program：取第一份，不报错。
        let duplicated = vec![
            agent_with_external("d1", "acp", Some("codex")),
            agent_with_external("d2", "acp", Some("codex.cmd")),
        ];
        assert_eq!(
            find_enabled_external_agent_id(&duplicated, "acp", "codex"),
            Some("d1".to_string()),
            "重复配置取第一份"
        );
    }

    /// 路径解析不到的候选照样返回一条，但标记成「未检测到」。
    ///
    /// 前端靠 `detected` 把它放进「未检测到」那一组、以禁用态显示：整条不返回的话，
    /// 用户就看不到「PAI 支持这一家，只是本机没装」。
    #[test]
    fn candidates_without_path_are_marked_undetected() {
        let candidate = ExternalAgentCandidate {
            backend: "acp",
            display_name: "不存在的外部智能体",
            program: "pai-definitely-not-a-real-binary-xyz",
        };
        let found = probe_candidate(&candidate);
        assert!(!found.detected, "解析不到路径必须标记成未检测到");
        assert!(!found.available, "未检测到的外部智能体不可用");
        assert!(found.path.is_empty(), "未检测到时不带路径");
        assert_eq!(found.program, candidate.program, "程序名照旧给出来");
        assert_eq!(found.display_name, candidate.display_name, "展示名照旧给出来");
    }

    /// 扫描阶段不许启动候选进程，只做 LookPath。
    ///
    /// 桩脚本一旦被执行就会写出 marker 文件。扫完 marker 不存在，说明扫描没有把候选
    /// 跑起来——这正是「点一次重新扫描不该等 5 个 Node 程序冷启动」的那条线。
    #[cfg(windows)]
    #[test]
    fn scan_never_spawns_the_candidate_process() {
        let dir = temp_dir("no-spawn");
        let marker = dir.join("spawned.txt");
        let script = dir.join("claude.cmd");
        std::fs::write(
            &script,
            format!(
                "@echo off\r\necho spawned > \"{}\"\r\n",
                marker.display()
            ),
        )
        .expect("造桩脚本");

        let program: &'static str =
            Box::leak(script.to_string_lossy().into_owned().into_boxed_str());
        let candidate = ExternalAgentCandidate {
            backend: "claude",
            display_name: "桩程序",
            program,
        };

        let found = probe_candidate(&candidate);
        assert!(found.detected, "路径解析到就该标成已检测到");

        // 真被起过的话写文件是毫秒级的；留一点窗口免得时序上放过。
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(
            !marker.exists(),
            "扫描不许启动候选进程：marker 出现说明它真的被跑起来了"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
