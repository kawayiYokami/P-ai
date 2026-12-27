// 外部 CLI 的当前版本 / 最新版本探测与升级。
//
// 照喜鹊（magpie）`internal/agent/cliupdate.go` 的结构抄，不做第二套：
// 一份按程序主干查表的 spec（npm 包候选、brew 名、self-update 路径谓词、自家升级参数、
// 最新版本来源），先按真实安装路径判定安装方式，再按方式取最新版本，能升级才拼升级命令。
//
// # 失败口径
//
// 版本探测只是「检查模型」的顺带信息：拿不到当前版本、确认不了最新版本，一律降级成
// `can_update: false` 加一句人话原因，绝不抛错、绝不影响模型清单结果。认不出来源时，
// 已登记官方自升级命令的照常走版本比较并允许应用内升级，没有的才退回手动命令提示。
// 只有显式升级命令 `update_external_agent_cli` 会因为「程序不在白名单 / 已有升级在跑 /
// 外部命令失败」返回结构化错误；目标版本未知时它返回 `upgraded: false` 加原因，不报错。
//
// # 不许跑真升级
//
// 升级执行走注入的 `CliCommandExecutor`，测试必须注入假实现。本机不许真的升级/安装任何 CLI。

// std 的常用导入（Path/PathBuf/HashSet/Mutex/OnceLock/Duration）crate 根已在作用域内，
// 这里不重复引（include! 展平后重复导入是 E0252）。

/// 已装版本探测（跑一次 `--version`）的单次上限。node 系冷启动慢，给 discovery 同级的余量。
/// 注意：探测路径上它会被总预算钳制后传入（见 `clamped_inner_timeout`），
/// 20 秒只是它自己的天花板，不是探测实际能等的时长——总预算才是。
const CLI_VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(20);
/// 整次版本探测的总预算：`--version` 与取最新版本并发跑，但合起来不得超过 20 秒。
/// 单次上限只是其中一段的口径——registry 多候选串行重试、`brew info` 单次 30 秒，
/// 只看单次都算不出真实最坏时长，总预算才是界面要等的上限。超预算整单降级：
/// `latest_version` 留空、`can_update: false`，不拖住整个 refresh。
const CLI_PROBE_TOTAL_BUDGET: Duration = Duration::from_secs(20);
/// 收尸安全窗：剩余预算大于安全窗时，内层执行器超时必须比外层剩余预算至少小这么多，
/// 让 `run_discovery` 自己的超时分支（整树杀 + 轮询归零 + warn 日志，约 1 秒）
/// 先跑完，而不是被外层 `timeout` drop 掉只剩 `kill_on_drop` 杀直接子进程。
/// 取 2 秒：覆盖 `KILL_DEADLINE`（1 秒）的轮询上限再留一倍余量。
const CLI_PROBE_REAP_MARGIN: Duration = Duration::from_secs(2);

/// 内层执行器超时 = min(单次上限, 外层剩余预算 − 收尸安全窗)，且永不为 0
///（钳到 1ms 让执行器立刻走自己的超时分支，而不是起一个没时间跑的进程）。
/// 剩余预算大于安全窗时结果严格小于剩余预算（生产总预算恒为 20 秒，走这条）；
/// 剩余预算 ≤1ms 时 1ms 地板可能 ≥ 剩余预算，那条角落只保证不为 0、不保证严格小于
///（生产走不到：预算是常量，只有非探测调用方才可能传进这么小的剩余量）。
fn clamped_inner_timeout(single_limit: Duration, remaining_budget: Duration) -> Duration {
    let allowance = remaining_budget
        .checked_sub(CLI_PROBE_REAP_MARGIN)
        .unwrap_or(Duration::ZERO);
    single_limit
        .min(allowance)
        .max(Duration::from_millis(1))
}
/// 最新版本查询（npm registry / 指针文件）的单次上限。只是顺带信息，不许拖住检查模型。
const CLI_LATEST_FETCH_TIMEOUT: Duration = Duration::from_secs(8);
/// `brew info` 的单次上限。它大于总预算（20 秒），探测时实际传入的是钳制后的剩余预算
///（见 `clamped_inner_timeout`），30 秒只在预算外的调用方才用得满。
const CLI_BREW_INFO_TIMEOUT: Duration = Duration::from_secs(30);
/// 升级命令的单次上限。升级要下载整包，十分钟兜底。
const CLI_UPGRADE_TIMEOUT: Duration = Duration::from_secs(600);
/// npm registry 根。scoped 包形如 `@scope/pkg`，路径直拼即可，registry 会按原名解析。
const NPM_REGISTRY_ROOT: &str = "https://registry.npmjs.org";

/// 最新版本的来源种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliLatestKind {
    /// npm registry 的 `/<pkg>/latest`。
    Registry,
    /// 指针文件：GET 后取正文里第一个版本号（如 grok 的 stable 指针）。
    PointerFile(&'static str),
}

/// 一个程序的发布与升级规则。`program` 是可执行文件名主干（小写、去扩展名），与
/// `program_stem()` 的口径一致——判断「这是哪一家」只按它。
#[derive(Debug, Clone, Copy)]
struct CliSpec {
    /// 程序主干，如 `claude`、`opencode`。
    program: &'static str,
    /// npm 包候选，当前包在前。认包看 registry 的 desc/bin，不看包名是否 200（同名占位包多）。
    npm_packages: &'static [&'static str],
    /// Homebrew formula/cask 名单。Windows 上永远命不中路径谓词，只登记不使用。
    brew_names: &'static [&'static str],
    /// self-update 安装的路径片段（已小写、斜杠分隔）。真实路径命中任意一段即自家更新器。
    self_fragments: &'static [&'static str],
    /// 自家更新器参数（不含程序本身，那个用解析到的真实路径）。
    self_update_args: &'static [&'static str],
    /// 自家更新器要不要带目标版本号（仅 opencode 的 `upgrade <version>`）。
    target_with_version: bool,
    /// 自家更新器对 npm 装同样有效、比 npm 命令更稳时置真（如 claude 的
    /// `claude update`：npm 包与 native 装的是同一个原生二进制）。
    /// 置真后不管认出哪种安装方式（brew 除外，brew 有自己的法）都走自家更新器；
    /// 不置真的只在自家更新安装（SelfManaged）时走自家更新器。
    prefer_self_update: bool,
    /// 最新版本来源。
    latest: CliLatestKind,
    /// 非空即「无已确认发布源，不硬编命令」，如实登记不支持。
    unsupported_reason: &'static str,
}

/// 发布源表。新增一家 CLI 就是加一行；没有已确认发布源的必须填 `unsupported_reason`，
/// 不许猜一个 npm 包名蒙混（`agy` / `antigravity` / `kiro-cli` 在 registry 上都是占位包）。
const CLI_SPECS: &[CliSpec] = &[
    CliSpec {
        program: "claude",
        npm_packages: &["@anthropic-ai/claude-code"],
        brew_names: &["claude-code"],
        self_fragments: &["/.local/share/claude/versions/", "/.local/bin/claude.exe"],
        self_update_args: &["update"],
        target_with_version: false,
        prefer_self_update: true,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "codex",
        npm_packages: &["@openai/codex"],
        brew_names: &["codex"],
        self_fragments: &["/.codex/packages/standalone/"],
        // `codex update` 是官方自带子命令（v0.128.0 起，它自己按安装渠道分派），
        // 已核上游文档与源码；只对 standalone 自家安装走，npm/brew 各走各的。
        self_update_args: &["update"],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "codebuddy",
        npm_packages: &["@tencent-ai/codebuddy-code"],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "opencode",
        // 官方现行包是 @opencode/cli；旧的 opencode-ai 不再是主推。
        npm_packages: &["@opencode/cli"],
        brew_names: &["opencode"],
        self_fragments: &["/.opencode/bin/"],
        self_update_args: &["upgrade"],
        target_with_version: true,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "pi",
        npm_packages: &[
            "@earendil-works/pi-coding-agent",
            "@mariozechner/pi-coding-agent",
        ],
        brew_names: &["pi-coding-agent"],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "copilot",
        npm_packages: &["@github/copilot"],
        brew_names: &["copilot-cli"],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "dsh",
        npm_packages: &["@deepseek-ai/dsh"],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        // 官方二进制名是 qoder（脚本装后 PATH 里也是 qoder）；npm 包名才是 qodercli。
        // 脚本装的是原生独立二进制，npm 命令升的是另一份 JS bundle、真身纹丝不动，
        // 所以必须登记自家 `qoder update`（官方文档 installation 页，Auto-Upgrade
        // 默认开）：脚本装走 SelfManaged 时拼它，认不出来源时 official_display
        // 也优先给它而不是 npm 包名。不开 prefer_self_update——npm 装的仍走 npm。
        program: "qoder",
        npm_packages: &["@qoder-ai/qodercli"],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &["update"],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "kimi",
        npm_packages: &["@moonshot-ai/kimi-code"],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "devin",
        npm_packages: &["devin"],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "",
    },
    CliSpec {
        program: "grok",
        npm_packages: &[],
        brew_names: &["grok-build"],
        self_fragments: &["/.grok/bin/", "/.grok/downloads/"],
        self_update_args: &["update"],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::PointerFile("https://x.ai/cli/stable"),
        unsupported_reason: "",
    },
    // 下面四家没有已确认的发布源：registry 上的同名包经实测是占位包或无关包
    // （agy 0.0.0 空包、antigravity 占位、kiro-cli 0.0.1 占位且 bin 是 kirox、traecli 404），
    // muse 暂无公开记录。登记不支持，不硬编升级命令。
    CliSpec {
        program: "agy",
        npm_packages: &[],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        // agy 没有官方 npm 发布包（npm 上的 agy 与 antigravity 均为占位包），
        // 也不登记任何自动升级命令；界面只给这一句人话，不出升级按钮。
        unsupported_reason: "请打开 agy 右上角手动升级",
    },
    CliSpec {
        program: "kiro-cli",
        npm_packages: &[],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "kiro-cli 没有官方 npm 发布包（npm 上的 kiro-cli 为占位包），无法确认最新版本。",
    },
    CliSpec {
        program: "traecli",
        npm_packages: &[],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "traecli 没有官方 npm 发布包，无法确认最新版本。",
    },
    CliSpec {
        program: "muse",
        npm_packages: &[],
        brew_names: &[],
        self_fragments: &[],
        self_update_args: &[],
        target_with_version: false,
        prefer_self_update: false,
        latest: CliLatestKind::Registry,
        unsupported_reason: "muse 暂无已确认的发布源，无法确认最新版本。",
    },
];

/// 按程序主干查 spec。查不到返回 `None`，探测直接给空信息（不启动进程、不发请求）。
fn cli_spec_for(program_stem: &str) -> Option<&'static CliSpec> {
    // 存量配置里 qoder 的 program 还写着旧二进制名 qodercli，认下来别让它掉队。
    let stem = if program_stem == "qodercli" {
        "qoder"
    } else {
        program_stem
    };
    CLI_SPECS.iter().find(|spec| spec.program == stem)
}

/// 安装方式。按真实路径判定，不按包名猜：先 self 谓词，再 brew 的 Cellar/Caskroom 段，
/// 再 shim 文本 / `node_modules/<pkg>/` 段；volta 与 yarn 全局装的明确不支持（另一套管理器）。
#[derive(Debug, Clone, PartialEq, Eq)]
enum CliInstallKind {
    /// 程序自带更新器（路径命中 spec 的 self 谓词）。
    SelfManaged,
    /// Homebrew 安装，括号里是命中的 formula/cask 名。
    Brew(String),
    /// npm 全局安装，括号里是从 shim 或路径段认出的包名。
    Npm(String),
    /// bun 全局安装。
    Bun,
    /// pnpm 全局安装。
    Pnpm,
    /// volta 安装：请用 volta 自己升级，这里不碰。
    Volta,
    /// yarn 全局安装：同上。
    YarnGlobal,
    /// 认不出的安装方式。
    Unknown,
}

/// 一次版本探测的结构化结果，字段随 `ExternalAgentModels` 一起下发前端。
/// 拿不到的版本是空串，`can_update` 为假时 `unsupported_reason` 必须非空（说清为什么不能升级）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliUpdateInfo {
    /// 程序主干。
    pub program: String,
    /// 已装版本（解析自 `--version` 输出首个版本号），拿不到为空串。
    pub installed_version: String,
    /// 最新版本，拿不到为空串。
    pub latest_version: String,
    /// 最新版本是不是吃的落盘缓存（一天一查口径）。本次真查过为假，命中缓存为真。
    pub latest_from_cache: bool,
    /// 最新版本这次查询（或命中缓存条目写入）的时刻，毫秒时间戳；0 = 没查过。
    pub latest_checked_at_ms: i64,
    /// 人话一句的升级命令（供界面展示与复制到管理员终端），拼不出来为空串。
    pub update_command: String,
    /// 是否能在此升级：版本都拿到、有升级路径、最新大于已装、且不需要管理员权限。
    pub can_update: bool,
    /// 不能升级的原因（`can_update` 为真时为空）。
    pub unsupported_reason: String,
    /// 当前进程是否管理员权限（Windows token 提权态）。
    pub admin: bool,
    /// 安装方式，只在进程内用，不下发。
    #[serde(skip)]
    install_kind: CliInstallKind,
    /// 解析到的真实程序路径，只在进程内用，不下发。
    #[serde(skip)]
    resolved_path: String,
}

impl Default for CliUpdateInfo {
    fn default() -> Self {
        Self {
            program: String::new(),
            installed_version: String::new(),
            latest_version: String::new(),
            latest_from_cache: false,
            latest_checked_at_ms: 0,
            update_command: String::new(),
            can_update: false,
            unsupported_reason: String::new(),
            admin: false,
            install_kind: CliInstallKind::Unknown,
            resolved_path: String::new(),
        }
    }
}

/// 升级命令的回执。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliUpdateOutcome {
    /// 是否真的升上去了（升级后重读版本比对）。
    pub upgraded: bool,
    /// 人话一句：升到了什么、或为什么没升。
    pub message: String,
    /// 升级后（或未升级时）的探测信息。
    pub info: CliUpdateInfo,
}

// ── 最新版本落盘缓存（一天一查）──────────────────────────────────────────

/// 成功条目的有效期：24 小时。期间同一程序同一发布源不再外呼。
const LATEST_CACHE_SUCCESS_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// 失败条目的有效期：1 小时。发布源暂时不可达时别每次「检查模型」都去打一遍。
const LATEST_CACHE_FAILURE_TTL_MS: i64 = 60 * 60 * 1000;
/// 缓存目录名（应用数据根下，跟 `webview/` 同级，不进 `config/`）。
const LATEST_CACHE_DIR_NAME: &str = "cache";
/// 缓存文件名。
const LATEST_CACHE_FILE_NAME: &str = "external-agent-latest.json";

/// 一条最新版本缓存：`latest` 为 `None` 是失败条目（照样吃 1 小时 TTL，
/// 不让不可达的发布源每次检查都被重打）；`checked_at_ms` 是查询时刻。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct LatestCacheEntry {
    latest: Option<String>,
    checked_at_ms: i64,
}

type LatestCacheMap = std::collections::HashMap<String, LatestCacheEntry>;

fn latest_cache_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

/// 缓存键：至少含程序与发布源。registry 认出的包在前，认不出按登记的第一个候选；
/// brew 按公式名，指针文件按 URL。
fn latest_cache_key(spec: &CliSpec, install_kind: &CliInstallKind) -> String {
    let source = match install_kind {
        CliInstallKind::Brew(name) => format!("brew:{name}"),
        _ => match spec.latest {
            CliLatestKind::PointerFile(url) => format!("pointer:{url}"),
            CliLatestKind::Registry => {
                let pkg = match install_kind {
                    CliInstallKind::Npm(pkg) => pkg.as_str(),
                    _ => spec.npm_packages.first().copied().unwrap_or(spec.program),
                };
                format!("npm:{pkg}")
            }
        },
    };
    format!("{}|{}", spec.program, source)
}

/// 条目在 `now_ms` 时刻是否还新鲜（纯函数）。时钟回拨（年龄为负）按新鲜处理，
/// 免得时间被校正回去时反复外呼。
fn latest_cache_entry_fresh(entry: &LatestCacheEntry, now_ms: i64) -> bool {
    let age = now_ms - entry.checked_at_ms;
    if age < 0 {
        return true;
    }
    let ttl = if entry.latest.is_some() {
        LATEST_CACHE_SUCCESS_TTL_MS
    } else {
        LATEST_CACHE_FAILURE_TTL_MS
    };
    age < ttl
}

/// 读缓存文件。文件不存在或损坏都按无缓存处理（损坏只留一条 warn），不让缓存坏掉拖住探测。
fn load_latest_cache(path: &Path) -> LatestCacheMap {
    let Ok(raw) = std::fs::read(path) else {
        return LatestCacheMap::new();
    };
    match serde_json::from_slice::<LatestCacheMap>(&raw) {
        Ok(map) => map,
        Err(err) => {
            runtime_log_warn(format!(
                "[外部agent] 最新版本缓存损坏 按无缓存处理 文件={} 错误={err}",
                path.display()
            ));
            LatestCacheMap::new()
        }
    }
}

fn save_latest_cache(path: &Path, map: &LatestCacheMap) {
    if let Some(parent) = path.parent() {
        if let Err(err) = std::fs::create_dir_all(parent) {
            runtime_log_warn(format!(
                "[外部agent] 最新版本缓存目录创建失败 路径={} 错误={err}",
                parent.display()
            ));
            return;
        }
    }
    match serde_json::to_vec_pretty(map) {
        Ok(bytes) => {
            if let Err(err) = std::fs::write(path, bytes) {
                runtime_log_warn(format!(
                    "[外部agent] 最新版本缓存写入失败 路径={} 错误={err}",
                    path.display()
                ));
            }
        }
        Err(err) => runtime_log_warn(format!(
            "[外部agent] 最新版本缓存序列化失败 错误={err}"
        )),
    }
}

/// 写一条：整表读-改-写在进程内串行化，避免两个程序的探测同时写互相覆盖。
fn store_cached_latest(path: &Path, key: &str, latest: Option<String>, now_ms: i64) {
    let Ok(_guard) = latest_cache_lock().lock() else {
        return;
    };
    let mut map = load_latest_cache(path);
    map.insert(
        key.to_string(),
        LatestCacheEntry {
            latest,
            checked_at_ms: now_ms,
        },
    );
    save_latest_cache(path, &map);
}

/// 删一条（刚升级完立刻刷新口径）：条目没了下次探测必然重查，不吃 24 小时缓存。
fn invalidate_cached_latest(path: &Path, key: &str) {
    let Ok(_guard) = latest_cache_lock().lock() else {
        return;
    };
    let mut map = load_latest_cache(path);
    if map.remove(key).is_some() {
        save_latest_cache(path, &map);
    }
}

/// 当前时刻（毫秒）。取不到（系统时间早于纪元）回 0，缓存判定按「刚查过」走保守边。
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 生产缓存文件路径：`<app_root>/cache/external-agent-latest.json`。
/// 跟既有 `<app_root>/webview` 同级落在应用数据根下，不进用户 `config/` 目录。
fn latest_cache_path_for_state(state: &AppState) -> PathBuf {
    app_root_from_data_path(&state.data_path)
        .join(LATEST_CACHE_DIR_NAME)
        .join(LATEST_CACHE_FILE_NAME)
}

// ── 纯函数：版本解析 / 比较 / 安装方式判定 ─────────────────────────────

/// 从任意文本里扫出第一个版本号（`数字.数字[.数字][-预发布]`），剥 ANSI 转义，`v` 前缀自然跳过。
/// 扫不到返回空串。本 crate 没引 regex，手写扫描即可覆盖各家 `--version` 输出。
fn parse_version_text(text: &str) -> String {
    let cleaned = strip_ansi_escapes(text);
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        // 必须紧跟 `.数字` 才算版本号；单数字（版本号里的日期年、位数等）跳过继续扫。
        if i + 1 >= bytes.len() || bytes[i] != b'.' || !bytes[i + 1].is_ascii_digit() {
            continue;
        }
        let mut end = i + 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        // 可选的第三段 `.数字`。
        if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
            end += 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
        }
        // 可选的 `-预发布` 后缀（数字字母点连字符）。
        if end < bytes.len() && bytes[end] == b'-' {
            let mut k = end + 1;
            while k < bytes.len()
                && (bytes[k].is_ascii_alphanumeric() || bytes[k] == b'.' || bytes[k] == b'-')
            {
                k += 1;
            }
            if k > end + 1 {
                end = k;
            }
        }
        return cleaned[start..end].to_string();
    }
    String::new()
}

/// 去掉 ANSI 转义序列（ESC `[` … 最终字节）。各家 `--version` 可能带颜色码，不剥会扫出颜色参数里的数字。
fn strip_ansi_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c2 in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c2) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// 版本首段是否日期型（≥4 位数字，如构建号 `2026.10.01` 那种形态）。
fn cli_version_is_date_like(version: &str) -> bool {
    let first = version.split('.').next().unwrap_or_default();
    first.len() >= 4 && first.bytes().all(|byte| byte.is_ascii_digit())
}

/// 两边形态明显不一致：恰一边是日期型、另一边是常规 semver。
/// 日期型已装版本对 semver 发布版本比大小毫无意义（`2026 > 1` 恒成立），
/// 混型时必须降级「未能确认最新版本」，不许静默给出「已是最新」。
fn cli_version_shapes_mismatch(a: &str, b: &str) -> bool {
    cli_version_is_date_like(a) != cli_version_is_date_like(b)
}

/// `latest` 是否比 `installed` 新。预发布版比正式版旧（`1.0.87-0` < `1.0.87`），
/// 核心段缺失按 0 补（`1.0` 与 `1.0.0` 相等）。任一为空、或两边形态不一致，返回假。
/// 不叫 `is_newer_version`：应用更新器（`window_and_update.rs`）已有同名函数。
fn cli_version_is_newer(latest: &str, installed: &str) -> bool {
    if latest.is_empty() || installed.is_empty() {
        return false;
    }
    if cli_version_shapes_mismatch(latest, installed) {
        return false;
    }
    let (latest_core, latest_pre) = split_prerelease(latest);
    let (installed_core, installed_pre) = split_prerelease(installed);
    let ord = compare_core_versions(latest_core, installed_core);
    if ord != std::cmp::Ordering::Equal {
        return ord == std::cmp::Ordering::Greater;
    }
    match (latest_pre, installed_pre) {
        (None, None) => false,
        // 正式版比预发布版新。
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => prerelease_is_newer(a, b),
    }
}

fn split_prerelease(version: &str) -> (&str, Option<&str>) {
    match version.find('-') {
        Some(pos) => (&version[..pos], Some(&version[pos + 1..])),
        None => (version, None),
    }
}

fn compare_core_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let mut a_segs = a.split('.');
    let mut b_segs = b.split('.');
    loop {
        let a_seg = a_segs.next();
        let b_seg = b_segs.next();
        if a_seg.is_none() && b_seg.is_none() {
            return std::cmp::Ordering::Equal;
        }
        let a_num: u64 = a_seg.and_then(|s| s.parse().ok()).unwrap_or(0);
        let b_num: u64 = b_seg.and_then(|s| s.parse().ok()).unwrap_or(0);
        match a_num.cmp(&b_num) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
}

/// 两边都是预发布时谁更新：逐段比，纯数字段按整数比且排在字母段前面（semver 口径），
/// 前缀全等时段更多者更新。
fn prerelease_is_newer(a: &str, b: &str) -> bool {
    let mut a_segs = a.split('.');
    let mut b_segs = b.split('.');
    loop {
        match (a_segs.next(), b_segs.next()) {
            (None, None) => return false,
            (Some(_), None) => return true,
            (None, Some(_)) => return false,
            (Some(a_seg), Some(b_seg)) => {
                let a_num = a_seg.parse::<u64>().ok();
                let b_num = b_seg.parse::<u64>().ok();
                let ord = match (a_num, b_num) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a_seg.cmp(b_seg),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord == std::cmp::Ordering::Greater;
                }
            }
        }
    }
}

/// 路径归一：小写 + 斜杠分隔。所有谓词都按这个口径写，Windows 反斜杠、macOS 大小写都不用另判。
fn normalize_path_for_match(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

/// 按真实路径判定安装方式（先认来源再选命令，不拿包名猜）。
/// `shim_text` 是 Windows `.cmd`/`.ps1` 垫片的前 4 KiB，非垫片传 `None`。
/// 垫片本身不当证据：pnpm/yarn/bun 全局安装同样生成 `.cmd`，必须顺着垫片
/// 落到 `node_modules\<scope>\<包>` 才算 npm 装（见 `install_kind_from_shim_text`）。
fn detect_install_kind(path: &Path, shim_text: Option<&str>, spec: &CliSpec) -> CliInstallKind {
    let normalized = normalize_path_for_match(path);
    if spec
        .self_fragments
        .iter()
        .any(|fragment| normalized.contains(fragment))
    {
        return CliInstallKind::SelfManaged;
    }
    for brew_name in spec.brew_names {
        if normalized.contains(&format!("/cellar/{brew_name}/"))
            || normalized.contains(&format!("/caskroom/{brew_name}/"))
        {
            return CliInstallKind::Brew((*brew_name).to_string());
        }
    }
    if normalized.contains("/volta/") {
        return CliInstallKind::Volta;
    }
    if normalized.contains("/.yarn/") || normalized.contains("/yarn/global/") {
        return CliInstallKind::YarnGlobal;
    }
    if normalized.contains("/.bun/install/cache/")
        || (normalized.contains("/.bun/") && normalized.contains("/install/global/"))
    {
        return CliInstallKind::Bun;
    }
    if normalized.contains("/pnpm/") && normalized.contains("/global/") {
        return CliInstallKind::Pnpm;
    }
    if let Some(shim) = shim_text {
        let kind = install_kind_from_shim_text(shim, spec);
        if kind != CliInstallKind::Unknown {
            return kind;
        }
    }
    for pkg in spec.npm_packages {
        if normalized.contains(&format!("/node_modules/{pkg}/"))
            || normalized.contains(&format!("/node_modules/{pkg}"))
        {
            return CliInstallKind::Npm((*pkg).to_string());
        }
    }
    CliInstallKind::Unknown
}

/// 从垫片文本认来源。顺序钉死：
/// 1. 文本里出现 `/.pnpm/` 段 → pnpm 装（pnpm 的 `.cmd` 垫片长得和 npm 一样，
///    只靠扩展名必然误判）；
/// 2. 顺着垫片落点取最后一个 `node_modules/` 的下一段（scoped 包两段）→ npm 装；
/// 3. 落点认不出才按 spec 候选在文本里命中兜底。
/// 垫片里既无落点也无候选命中就回 Unknown——光有个 `.cmd` 不算 npm 证据。
fn install_kind_from_shim_text(text: &str, spec: &CliSpec) -> CliInstallKind {
    let joined = text.replace('\\', "/").to_ascii_lowercase();
    if joined.contains("/.pnpm/") {
        return CliInstallKind::Pnpm;
    }
    if let Some(pkg) = npm_package_from_shim_landing(&joined) {
        return CliInstallKind::Npm(pkg);
    }
    for pkg in spec.npm_packages {
        if joined.contains(&pkg.to_ascii_lowercase()) {
            return CliInstallKind::Npm((*pkg).to_string());
        }
    }
    CliInstallKind::Unknown
}

/// 垫片落点解析：取文本里最后一个 `node_modules/` 后的包名段（scoped 两段）。
/// 段以 `.` 开头（`.bin`、`.pnpm` 之类中间层）不是落点，跳过继续往前找；
/// 全找不到回 `None`。
fn npm_package_from_shim_landing(joined: &str) -> Option<String> {
    let mut search_end = joined.len();
    while let Some(pos) = joined[..search_end].rfind("node_modules/") {
        let rest = &joined[pos + "node_modules/".len()..];
        let mut segments = rest.split('/');
        let first = segments.next().filter(|s| !s.is_empty());
        match first {
            Some(segment) if !segment.starts_with('.') => {
                if let Some(scoped_name) = segment.strip_prefix('@') {
                    let second = segments.next().filter(|s| !s.is_empty())?;
                    return Some(format!("@{scoped_name}/{second}"));
                }
                return Some(segment.to_string());
            }
            _ => search_end = pos,
        }
    }
    None
}

/// brew info --json=v2 的输出里取 stable 版本：formulae[0].versions.stable 或 casks[0].version。
fn brew_latest_from_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if let Some(stable) = value
        .get("formulae")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|f| f.get("versions"))
        .and_then(|v| v.get("stable"))
        .and_then(|v| v.as_str())
    {
        let stable = stable.trim();
        return (!stable.is_empty()).then(|| stable.to_string());
    }
    if let Some(version) = value
        .get("casks")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("version"))
        .and_then(|v| v.as_str())
    {
        let version = version.trim();
        return (!version.is_empty()).then(|| version.to_string());
    }
    None
}

/// 自家更新器 argv：程序名（执行时传真实路径，展示时传登记名）+ 登记参数，
/// 要带目标版本时再拼版本号。登记参数为空返回空数组，不拼光秃秃的程序名充数。
fn self_update_argv(spec: &CliSpec, info: &CliUpdateInfo, program: &str) -> Vec<String> {
    if spec.self_update_args.is_empty() {
        return Vec::new();
    }
    let mut argv = vec![program.to_string()];
    argv.extend(spec.self_update_args.iter().map(|s| (*s).to_string()));
    if spec.target_with_version && !info.latest_version.is_empty() {
        argv.push(info.latest_version.clone());
    }
    argv
}

/// 按 spec + 安装方式拼升级命令的 argv。拼不出来返回空数组（`can_update` 届时必为假）。
fn build_upgrade_argv(spec: &CliSpec, info: &CliUpdateInfo) -> Vec<String> {
    // prefer_self_update 的（如 claude）：自家更新器对 npm 装同样有效、比 npm
    // 命令更稳，不管认出哪种装法都走它。brew 除外——brew 装的要走 brew 升级，
    // 两条路混用会装出两份对不上的版本。
    if spec.prefer_self_update
        && !spec.self_update_args.is_empty()
        && !matches!(info.install_kind, CliInstallKind::Brew(_))
    {
        return self_update_argv(spec, info, &info.resolved_path.clone());
    }
    match &info.install_kind {
        CliInstallKind::SelfManaged => {
            self_update_argv(spec, info, &info.resolved_path.clone())
        }
        CliInstallKind::Brew(name) => vec!["brew".to_string(), "upgrade".to_string(), name.clone()],
        CliInstallKind::Npm(pkg) => vec![
            "npm".to_string(),
            "install".to_string(),
            "-g".to_string(),
            format!("{pkg}@latest"),
        ],
        CliInstallKind::Bun => match spec.npm_packages.first() {
            Some(pkg) => vec![
                "bun".to_string(),
                "add".to_string(),
                "-g".to_string(),
                format!("{pkg}@latest"),
            ],
            None => Vec::new(),
        },
        CliInstallKind::Pnpm => match spec.npm_packages.first() {
            Some(pkg) => vec![
                "pnpm".to_string(),
                "add".to_string(),
                "-g".to_string(),
                format!("{pkg}@latest"),
            ],
            None => Vec::new(),
        },
        CliInstallKind::Volta | CliInstallKind::YarnGlobal => Vec::new(),
        // 认不出来源但登记了官方自升级命令的（qoder 等）：直接用登记命令，
        // 不能退回 npm（那会升错对象）。没有登记命令的仍留空，只给手动提示。
        CliInstallKind::Unknown => self_update_argv(spec, info, spec.program),
    }
}

/// 认不出来源时给用户手动执行的官方命令（按程序名查登记表）：
/// 登记了自家更新器就用自家命令（claude/codex 的 `update`、opencode 的
/// `upgrade`），没有就用第一个 npm 包或 brew 名。拼不出来返回空数组。
/// 只作展示与复制；Unknown 分支里已登记自家更新器的会由 `build_upgrade_argv`
/// 直接给出可执行命令，不再走这里的手动兜底。
fn official_display_argv(spec: &CliSpec, info: &CliUpdateInfo) -> Vec<String> {
    let self_argv = self_update_argv(spec, info, spec.program);
    if !self_argv.is_empty() {
        return self_argv;
    }
    if let Some(pkg) = spec.npm_packages.first() {
        return vec![
            "npm".to_string(),
            "install".to_string(),
            "-g".to_string(),
            format!("{pkg}@latest"),
        ];
    }
    if let Some(brew_name) = spec.brew_names.first() {
        return vec![
            "brew".to_string(),
            "upgrade".to_string(),
            (*brew_name).to_string(),
        ];
    }
    Vec::new()
}

/// argv 转人话一句：首项只显示文件名（真实路径太长），含空格的参数加双引号。
fn human_command(argv: &[String]) -> String {
    argv.iter()
        .enumerate()
        .map(|(index, arg)| {
            let shown = if index == 0 {
                Path::new(arg)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(arg.as_str())
                    .to_string()
            } else {
                arg.clone()
            };
            if shown.contains(' ') || shown.contains('"') {
                format!("\"{}\"", shown.replace('"', "\\\""))
            } else {
                shown
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 安装在 Program Files 下且当前进程不是管理员：覆盖不了，回管理员终端窗口。
fn needs_admin_for_path(normalized_path: &str, admin: bool) -> bool {
    !admin && normalized_path.contains("/program files/")
}

/// 探测结果组装（纯函数）：版本、安装方式、管理员态齐了就判能不能升。
/// 优先级写死：spec 不支持 > 安装方式不支持（Volta/Yarn，或认不出来源且没有登记自升级命令）
/// > 探测超时 > 读不到当前版本 > 确认不了最新版本 > 版本形态不一致 > 需要管理员 > 已是最新。
/// `can_update` 为假时原因必非空。
fn assemble_update_info(
    spec: &CliSpec,
    install_kind: CliInstallKind,
    installed_version: String,
    latest_version: Option<String>,
    resolved_path: Option<&Path>,
    admin: bool,
    probe_timed_out: bool,
    latest_from_cache: bool,
    latest_checked_at_ms: i64,
) -> CliUpdateInfo {
    let resolved_path_string = resolved_path
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut info = CliUpdateInfo {
        program: spec.program.to_string(),
        installed_version,
        latest_version: latest_version.clone().unwrap_or_default(),
        latest_from_cache,
        latest_checked_at_ms,
        update_command: String::new(),
        can_update: false,
        unsupported_reason: String::new(),
        admin,
        install_kind,
        resolved_path: resolved_path_string,
    };
    let argv = build_upgrade_argv(spec, &info);
    if !argv.is_empty() {
        info.update_command = human_command(&argv);
    }

    let normalized = resolved_path.map(normalize_path_for_match).unwrap_or_default();
    let reason: String = if !spec.unsupported_reason.is_empty() {
        spec.unsupported_reason.to_string()
    } else {
        match &info.install_kind {
            CliInstallKind::Volta => {
                "volta 安装的版本请用 volta 自己升级，无法在此升级。".to_string()
            }
            CliInstallKind::YarnGlobal => {
                "yarn 全局安装的版本请用 yarn 自己升级，无法在此升级。".to_string()
            }
            CliInstallKind::Unknown if argv.is_empty() => {
                // 认不出来源且没有登记官方自升级命令：明说「认不出来源」，
                // 并给出这家登记的官方命令让人自己运行（不在应用内执行）。
                let official = official_display_argv(spec, &info);
                if official.is_empty() {
                    "认不出来源，无法在此升级。".to_string()
                } else {
                    info.update_command = human_command(&official);
                    format!(
                        "认不出来源，无法在此自动升级；官方命令可手动运行：{}",
                        info.update_command
                    )
                }
            }
            CliInstallKind::SelfManaged if argv.is_empty() => {
                // 来源认出来了但没有可用的自动升级命令（登记无自家更新器时）：
                // 同样把官方命令递到用户手里，不在应用内执行。
                let official = official_display_argv(spec, &info);
                if official.is_empty() {
                    "无法在此自动升级。".to_string()
                } else {
                    info.update_command = human_command(&official);
                    format!(
                        "无法在此自动升级；官方命令可手动运行：{}",
                        info.update_command
                    )
                }
            }
            _ if probe_timed_out => {
                "未能确认最新版本（探测超过总预算，已降级）。".to_string()
            }
            _ if info.installed_version.is_empty() => "未能读取当前版本。".to_string(),
            _ if latest_version.is_none() => "未能确认最新版本（发布源不可达或未登记）。".to_string(),
            _ if !info.installed_version.is_empty()
                && !info.latest_version.is_empty()
                && cli_version_shapes_mismatch(&info.latest_version, &info.installed_version) =>
            {
                format!(
                    "未能确认最新版本：当前版本 {} 与发布的 {} 不是同一版本形态（疑似日期型构建号），无法判断是否更新。",
                    info.installed_version, info.latest_version
                )
            }
            _ if needs_admin_for_path(&normalized, admin) => {
                format!(
                    "需要管理员权限，请以管理员身份在终端运行：{}",
                    info.update_command
                )
            }
            _ if !cli_version_is_newer(&info.latest_version, &info.installed_version) => {
                "已是最新版本。".to_string()
            }
            _ => String::new(),
        }
    };
    info.can_update = reason.is_empty();
    info.unsupported_reason = reason;
    info
}

// ── 执行器与最新版本来源（注入，测试用假实现）──────────────────────────

/// 外部命令执行器：跑一条 argv（可带 stdin），回完整 `DiscoveryOutcome`。
/// 模型发现（claude / codex / opencode / agy）与版本探测、升级共用这一条注入缝：
/// 生产实现复用同一个 `run_discovery` 收尸底座，测试注入假实现数调用、喂假输出。
/// ACP 握手是双向会话、没有「跑完拿全文」的形状，不走这里。
trait CliCommandExecutor: Send + Sync {
    fn run(
        &self,
        argv: Vec<String>,
        stdin_payload: Option<String>,
        timeout: Duration,
        label: &str,
    ) -> impl std::future::Future<Output = DiscoveryOutcome> + Send;
}

/// 一次执行失败给调用方的人话：超时与退出码非 0 分开说，正文带输出尾部。
fn cli_run_failure_message(outcome: &DiscoveryOutcome, timeout: Duration) -> String {
    let combined = format!("{}{}", outcome.stdout, outcome.stderr);
    let tail: String = combined
        .chars()
        .rev()
        .take(2_000)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if outcome.timed_out {
        format!("命令超时（{} 秒）：{tail}", timeout.as_secs())
    } else {
        format!("命令退出码非 0：{tail}")
    }
}

/// 一次 `--version` 运行里取已装版本：只认退出码 0 的结果，输出为空时看 stderr。
fn cli_version_from_outcome(outcome: &DiscoveryOutcome) -> String {
    if !outcome.exit_ok {
        return String::new();
    }
    let text = if outcome.stdout.trim().is_empty() {
        &outcome.stderr
    } else {
        &outcome.stdout
    };
    parse_version_text(text)
}

/// 最新版本来源的 HTTP 部分（registry 与指针文件）。brew info 走执行器，不在这里。
trait CliLatestSource: Send + Sync {
    fn npm_latest(
        &self,
        package: String,
    ) -> impl std::future::Future<Output = Option<String>> + Send;
    fn pointer_latest(
        &self,
        url: String,
    ) -> impl std::future::Future<Output = Option<String>> + Send;
}

/// 生产执行器：argv 首项按 `resolve_program_path` 解析，经 `cli_command` 起进程
///（`.cmd` 垫片走 cmd.exe，与发现同一条起进程口径），收尸复用 `run_discovery`。
struct DiscoveryCliExecutor;

impl CliCommandExecutor for DiscoveryCliExecutor {
    async fn run(
        &self,
        argv: Vec<String>,
        stdin_payload: Option<String>,
        timeout: Duration,
        label: &str,
    ) -> DiscoveryOutcome {
        let Some((program, rest)) = argv.split_first() else {
            runtime_log_warn("[外部agent] 外部命令为空，未启动任何进程".to_string());
            return DiscoveryOutcome {
                stdout: String::new(),
                stderr: "命令为空。".to_string(),
                exit_ok: false,
                timed_out: false,
                attached: false,
                leftover: None,
            };
        };
        let resolved = resolve_program_path(program).unwrap_or_else(|| PathBuf::from(program));
        let rest_refs: Vec<&str> = rest.iter().map(String::as_str).collect();
        let command = cli_command(&resolved, &rest_refs);
        run_discovery(command, stdin_payload, timeout, label).await
    }
}

/// 生产最新版本来源：reqwest 直连 registry / 指针文件，单次 8 秒超时，失败一律 `None`。
struct HttpLatestSource;

fn latest_http_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(CLI_LATEST_FETCH_TIMEOUT)
        .build()
        .ok()
}

impl CliLatestSource for HttpLatestSource {
    async fn npm_latest(&self, package: String) -> Option<String> {
        let client = latest_http_client()?;
        let url = format!("{NPM_REGISTRY_ROOT}/{package}/latest");
        let response = client.get(&url).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        let value: serde_json::Value = response.json().await.ok()?;
        let version = value.get("version")?.as_str()?.trim();
        (!version.is_empty()).then(|| version.to_string())
    }

    async fn pointer_latest(&self, url: String) -> Option<String> {
        let client = latest_http_client()?;
        let response = client.get(&url).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        let text = response.text().await.ok()?;
        let version = parse_version_text(&text);
        (!version.is_empty()).then_some(version)
    }
}

/// 取最新版本（带一天一查缓存）。回 `(latest, 是否命中缓存, 查询时刻ms)`：
/// 命中新鲜条目直接回条目里的版本（失败条目回 `None`）且零外呼；
/// 未命中/已过期才真查，查完按结果落盘（成功 24h、失败 1h）。
/// `cache_path` 为 `None` 时不缓存（测试口径），行为与无缓存时一致。
/// 已装版本不走这里，每次探测照跑 `--version`。
async fn fetch_latest_version<E, L>(
    executor: &E,
    latest_source: &L,
    spec: &'static CliSpec,
    install_kind: &CliInstallKind,
    deadline: std::time::Instant,
    cache_path: Option<&Path>,
    now_ms: i64,
) -> (Option<String>, bool, i64)
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    if !spec.unsupported_reason.is_empty() {
        return (None, false, 0);
    }
    let key = latest_cache_key(spec, install_kind);
    if let Some(path) = cache_path {
        let map = load_latest_cache(path);
        if let Some(entry) = map.get(&key) {
            if latest_cache_entry_fresh(entry, now_ms) {
                return (entry.latest.clone(), true, entry.checked_at_ms);
            }
        }
    }
    let latest = fetch_latest_version_uncached(
        executor,
        latest_source,
        spec,
        install_kind,
        deadline,
    )
    .await;
    if let Some(path) = cache_path {
        store_cached_latest(path, &key, latest.clone(), now_ms);
    }
    (latest, false, now_ms)
}

/// 按 spec 与安装方式取最新版本。brew 安装走 `brew info`（经执行器），指针文件走 HTTP，
/// 其余走 registry（认出的包在前，其余候选依次试到第一个有版本的为止）。
/// `deadline` 是整次探测的外层截止时刻：`brew info` 这条执行器腿的超时按
/// `deadline − now − 收尸安全窗` 钳制（见 `clamped_inner_timeout`），
/// 不能让它自己的 30 秒单次上限越过总预算、逼外层 timeout 来 drop 它。
async fn fetch_latest_version_uncached<E, L>(
    executor: &E,
    latest_source: &L,
    spec: &'static CliSpec,
    install_kind: &CliInstallKind,
    deadline: std::time::Instant,
) -> Option<String>
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    if !spec.unsupported_reason.is_empty() {
        return None;
    }
    if let CliInstallKind::Brew(name) = install_kind {
        let outcome = executor
            .run(
                vec![
                    "brew".to_string(),
                    "info".to_string(),
                    "--json=v2".to_string(),
                    name.clone(),
                ],
                None,
                clamped_inner_timeout(
                    CLI_BREW_INFO_TIMEOUT,
                    deadline.saturating_duration_since(std::time::Instant::now()),
                ),
                "brew info",
            )
            .await;
        if !outcome.exit_ok {
            return None;
        }
        let output = if outcome.stdout.trim().is_empty() {
            outcome.stderr
        } else {
            outcome.stdout
        };
        return brew_latest_from_json(&output);
    }
    if let CliLatestKind::PointerFile(url) = spec.latest {
        return latest_source.pointer_latest((*url).to_string()).await;
    }
    let mut candidates: Vec<String> = Vec::new();
    if let CliInstallKind::Npm(pkg) = install_kind {
        candidates.push(pkg.clone());
    }
    for pkg in spec.npm_packages {
        if !candidates.iter().any(|c| c == pkg) {
            candidates.push((*pkg).to_string());
        }
    }
    for pkg in candidates {
        if let Some(version) = latest_source.npm_latest(pkg).await {
            return Some(version);
        }
    }
    None
}

/// 读垫片前 4 KiB（Windows `.cmd`/`.ps1` 垫片据此认 npm 包）。读不到返回 `None`，只影响安装方式判定。
async fn read_shim_head(path: &Path) -> Option<String> {
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut buf = vec![0u8; 4096];
    let read = file.read(&mut buf).await.ok()?;
    Some(String::from_utf8_lossy(&buf[..read]).into_owned())
}

fn is_shim_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let ext = ext.to_ascii_lowercase();
            ext == "cmd" || ext == "ps1" || ext == "bat"
        })
        .unwrap_or(false)
}

/// 当前进程是否管理员（Windows token 提权态）。拿不到一律按非管理员（`false`）。
fn current_process_is_admin() -> bool {
    #[cfg(windows)]
    {
        windows_current_process_is_admin()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn windows_current_process_is_admin() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    // windows-sys 0.61 里 OpenProcessToken 在 Threading 模块下，不在 Security。
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: windows_sys::Win32::Foundation::HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut std::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

// ── 探测组装与升级 ─────────────────────────────────────────────────────

/// 一次完整版本探测：解析路径 → 认安装方式 → 并发跑 `--version` 与取最新版本 → 组装。
/// `resolved` 由调用方解析（生产走 `resolve_program_path`，测试传假路径保持确定性）。
/// spec 查不到或程序不在 PATH 时直接给空信息加原因，不启动进程。
/// `budget` 是整次探测的总预算：`--version`（单次 20 秒）与取最新版本
///（brew 单次 30 秒、registry 多候选串行重试）并发跑，但合起来不得超过它；
/// 超预算整单降级成「未能确认最新版本」，不拖住整个 refresh。
async fn probe_cli_update_info<E, L>(
    executor: &E,
    latest_source: &L,
    program: &str,
    resolved: Option<PathBuf>,
    budget: Duration,
    cache_path: Option<&Path>,
    now_ms: i64,
) -> CliUpdateInfo
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    let stem = program_stem(program);
    let admin = current_process_is_admin();
    let Some(spec) = cli_spec_for(&stem) else {
        return CliUpdateInfo {
            program: stem,
            admin,
            ..CliUpdateInfo::default()
        };
    };
    let Some(path) = resolved else {
        return CliUpdateInfo {
            program: spec.program.to_string(),
            unsupported_reason: "未在 PATH 中找到该程序。".to_string(),
            admin,
            ..CliUpdateInfo::default()
        };
    };
    let shim_text = if is_shim_path(&path) {
        read_shim_head(&path).await
    } else {
        None
    };
    let install_kind = detect_install_kind(&path, shim_text.as_deref(), spec);
    let version_argv = vec![
        path.to_string_lossy().into_owned(),
        "--version".to_string(),
    ];
    // 内层执行器超时钳到「总预算 − 收尸安全窗」：两个单次上限（--version 20 秒、
    // brew info 30 秒）都不得越过外层剩余预算，否则外层 timeout 到期时只能 drop
    // 内层 future、只剩 kill_on_drop 杀直接子进程，run_discovery 的整树收尸分支
    // （TerminateJobObject + 轮询归零 + warn 日志）根本跑不到，孙进程成孤儿还没日志。
    // 钳制后内层超时分支先触发并自己回 outcome，外层 timeout 只剩 HTTP 腿的兜底。
    let started = std::time::Instant::now();
    let deadline = started + budget;
    let inner_budget = clamped_inner_timeout(CLI_VERSION_PROBE_TIMEOUT, budget);
    let version_run = executor.run(
        version_argv,
        None,
        inner_budget,
        "外部CLI版本探测",
    );
    let latest_run = fetch_latest_version(
        executor,
        latest_source,
        spec,
        &install_kind,
        deadline,
        cache_path,
        now_ms,
    );
    let probe = async { tokio::join!(version_run, latest_run) };
    match tokio::time::timeout(budget, probe).await {
        Ok((version_outcome, (latest_version, latest_from_cache, latest_checked_at_ms))) => {
            if version_outcome.timed_out {
                // 内层已走自己的收尸分支（整树杀 + 轮询归零在那条路径里），这里只记
                // 「版本腿超时降级」这一笔，孙进程是否收干净看底层收尸那条 warn 的结论。
                runtime_log_warn(format!(
                    "[外部agent] 版本探测超时降级 program={} 阶段=已装版本 内层已收尸 挂上作业={} 残留={:?}",
                    spec.program, version_outcome.attached, version_outcome.leftover
                ));
            }
            let installed_version = cli_version_from_outcome(&version_outcome);
            assemble_update_info(
                spec,
                install_kind,
                installed_version,
                latest_version,
                Some(&path),
                admin,
                false,
                latest_from_cache,
                latest_checked_at_ms,
            )
        }
        Err(_) => {
            // 走到这里说明连钳制后的内层收尸时间窗都耗尽了（HTTP 腿兜底或调度异常）：
            // 内层 future 被 drop、只剩 kill_on_drop 杀了直接子进程，孙进程可能成孤儿。
            // 必须留痕：哪个程序、哪个阶段、预算多少，免得将来只能靠猜。
            runtime_log_warn(format!(
                "[外部agent] 版本探测超过总预算被外层截断，可能残留孙进程 program={} 阶段=版本探测 预算ms={}",
                spec.program,
                budget.as_millis()
            ));
            assemble_update_info(
                spec,
                install_kind,
                String::new(),
                None,
                Some(&path),
                admin,
                true,
                false,
                0,
            )
        }
    }
}

/// 把版本信息挂到模型清单上（执行器、来源与已解析路径可注入，计数测试用假实现）。
/// 只被 `refresh` 路径调用；`list` 不走这里，六个版本字段留空。失败只降级版本字段，
/// 模型清单原样不动。
async fn attach_cli_update_info_with<E, L>(
    models: &mut ExternalAgentModels,
    program: &str,
    resolved: Option<PathBuf>,
    executor: &E,
    latest_source: &L,
    cache_path: Option<&Path>,
    now_ms: i64,
) where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    let info = probe_cli_update_info(
        executor,
        latest_source,
        program,
        resolved,
        CLI_PROBE_TOTAL_BUDGET,
        cache_path,
        now_ms,
    )
    .await;
    models.installed_version = info.installed_version;
    models.latest_version = info.latest_version;
    models.latest_from_cache = info.latest_from_cache;
    models.latest_checked_at_ms = info.latest_checked_at_ms;
    models.update_command = info.update_command;
    models.can_update = info.can_update;
    models.unsupported_reason = info.unsupported_reason;
    models.admin = info.admin;
}

/// 同一程序同时只许一个升级在跑。进程内集合 + 作用域守卫，升级结束（成败都算）自动摘除。
struct CliUpgradeGuard(String);

impl Drop for CliUpgradeGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = cli_upgrades_in_progress().lock() {
            set.remove(&self.0);
        }
    }
}

fn cli_upgrades_in_progress() -> &'static Mutex<HashSet<String>> {
    static IN_PROGRESS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    IN_PROGRESS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn try_begin_cli_upgrade(program_stem: &str) -> Option<CliUpgradeGuard> {
    let mut set = cli_upgrades_in_progress().lock().ok()?;
    if !set.insert(program_stem.to_string()) {
        return None;
    }
    Some(CliUpgradeGuard(program_stem.to_string()))
}

/// 升级命令体：命令只认程序标识，具体命令从白名单 spec 现拼（不接受前端传 argv）。
/// 不在表里 / 无发布源 → `CliUpdateUnsupported`；同程序已有升级在跑 → `CliUpdateBusy`；
/// 外部命令失败 → `CliUpdateFailed`（带输出尾部）；不能升但非错误 → `Ok(upgraded: false)` 加原因。
async fn update_cli_inner<E, L>(
    executor: &E,
    latest_source: &L,
    program: &str,
    resolved: Option<PathBuf>,
    cache_path: Option<&Path>,
    now_ms: i64,
) -> Result<CliUpdateOutcome, ExternalAgentModelError>
where
    E: CliCommandExecutor,
    L: CliLatestSource,
{
    let stem = program_stem(program);
    let Some(spec) = cli_spec_for(&stem) else {
        return Err(ExternalAgentModelError::CliUpdateUnsupported {
            program: stem,
            reason: "暂不支持该程序的版本升级。".to_string(),
        });
    };
    if !spec.unsupported_reason.is_empty() {
        return Err(ExternalAgentModelError::CliUpdateUnsupported {
            program: stem,
            reason: spec.unsupported_reason.to_string(),
        });
    }
    let Some(_guard) = try_begin_cli_upgrade(&stem) else {
        return Err(ExternalAgentModelError::CliUpdateBusy { program: stem });
    };

    let mut info = probe_cli_update_info(
        executor,
        latest_source,
        program,
        resolved,
        CLI_PROBE_TOTAL_BUDGET,
        cache_path,
        now_ms,
    )
    .await;
    if !info.can_update {
        let message = if info.unsupported_reason.is_empty() {
            "没有可升级的版本。".to_string()
        } else {
            info.unsupported_reason.clone()
        };
        return Ok(CliUpdateOutcome {
            upgraded: false,
            message,
            info,
        });
    }
    let argv = build_upgrade_argv(spec, &info);
    if argv.is_empty() {
        return Err(ExternalAgentModelError::CliUpdateFailed {
            message: "无法组装升级命令。".to_string(),
        });
    }
    let upgrade_outcome = executor
        .run(argv, None, CLI_UPGRADE_TIMEOUT, "外部CLI升级")
        .await;
    if !upgrade_outcome.exit_ok {
        return Err(ExternalAgentModelError::CliUpdateFailed {
            message: cli_run_failure_message(&upgrade_outcome, CLI_UPGRADE_TIMEOUT),
        });
    }
    // 升级命令跑过了：立刻作废该程序的最新版本缓存，下次探测必然重查，
    // 不许拿升级前那条 24 小时缓存继续显示「还能升」。
    if let Some(path) = cache_path {
        invalidate_cached_latest(path, &latest_cache_key(spec, &info.install_kind));
    }

    // 升级完重读版本比对：命令跑成不算升成，版本号真的变了才算。
    let before = info.installed_version.clone();
    let reread_outcome = executor
        .run(
            vec![
                info.resolved_path.clone(),
                "--version".to_string(),
            ],
            None,
            CLI_VERSION_PROBE_TIMEOUT,
            "外部CLI版本探测",
        )
        .await;
    let now = cli_version_from_outcome(&reread_outcome);
    if !now.is_empty() {
        info.installed_version = now;
    }
    info.can_update = cli_version_is_newer(&info.latest_version, &info.installed_version);
    let upgraded = !info.installed_version.is_empty() && info.installed_version != before;
    let message = if upgraded {
        format!("已升级到 {}。", info.installed_version)
    } else {
        "升级命令已执行，但版本号未变化。".to_string()
    };
    Ok(CliUpdateOutcome {
        upgraded,
        message,
        info,
    })
}

/// 升级一个外部 CLI（只认程序标识，命令来自后端白名单 spec）。
///
/// 不用 `pub`：与 `list_external_agent_models` 同理，`include!` 展平后 `pub` 会与
/// `#[tauri::command]` 宏生成的根模块再导出撞车（E0255）。
#[tauri::command]
async fn update_external_agent_cli(
    program: String,
    state: State<'_, AppState>,
) -> Result<CliUpdateOutcome, ExternalAgentModelError> {
    let resolved = resolve_program_path(&program);
    let cache_path = latest_cache_path_for_state(&state);
    update_cli_inner(
        &DiscoveryCliExecutor,
        &HttpLatestSource,
        &program,
        resolved,
        Some(&cache_path),
        now_ms(),
    )
    .await
}

#[cfg(test)]
mod external_agent_update_tests {
    use super::*;
    use std::collections::HashMap;

    /// 假执行器：按 argv 分发预置输出并记录调用。`--version` 依次吐队列表里的版本，
    /// 用来模拟「升级后重读变新」。
    struct FakeCliExecutor {
        version_outputs: Mutex<std::collections::VecDeque<String>>,
        upgrade_result: Result<String, String>,
        brew_info: String,
        codex_models_json: String,
        /// `--version` 腿非零时睡这么久再按超时收尸回 outcome（慢版本腿测试用）。
        version_delay: Duration,
        /// `brew info` 腿非零时睡这么久再按超时收尸回 outcome（慢 brew 腿测试用）。
        brew_delay: Duration,
        calls: Mutex<Vec<Vec<String>>>,
        /// 每次 run 实际收到的 timeout 参数，钳制行为测试靠它直接断言传入值。
        run_timeouts: Mutex<Vec<Duration>>,
    }

    impl FakeCliExecutor {
        fn new(version_outputs: &[&str], upgrade_result: Result<String, String>) -> Self {
            Self {
                version_outputs: Mutex::new(
                    version_outputs.iter().map(|s| (*s).to_string()).collect(),
                ),
                upgrade_result,
                brew_info: String::new(),
                codex_models_json: "{\"models\":[{\"slug\":\"gpt-test\",\
                     \"display_name\":\"GPT Test\",\
                     \"supported_reasoning_levels\":[{\"effort\":\"low\"}]}]}"
                    .to_string(),
                version_delay: Duration::ZERO,
                brew_delay: Duration::ZERO,
                calls: Mutex::new(Vec::new()),
                run_timeouts: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }

        fn timeouts(&self) -> Vec<Duration> {
            self.run_timeouts.lock().unwrap().clone()
        }
    }

    impl CliCommandExecutor for FakeCliExecutor {
        async fn run(
            &self,
            argv: Vec<String>,
            _stdin_payload: Option<String>,
            timeout: Duration,
            _label: &str,
        ) -> DiscoveryOutcome {
            self.calls.lock().unwrap().push(argv.clone());
            self.run_timeouts.lock().unwrap().push(timeout);
            // 按腿分派延迟：慢腿测试只拖一条腿，另一条腿必须照常快速返回，
            // 否则「哪条腿被钳制」会被另一条腿的降级原因盖住。
            let effective_delay = if argv.first().map(|s| s.as_str()) == Some("brew") {
                self.brew_delay
            } else if argv.iter().any(|arg| arg == "--version") {
                self.version_delay
            } else {
                Duration::ZERO
            };
            // 模拟真实执行器对 timeout 的服从：睡满 timeout 就按超时收尸回 outcome，
            // 没等到 delay 就先完成。钳制测试靠这个断言「内层先于外层收尸回来」。
            let sleep_for = if effective_delay.is_zero() {
                Duration::ZERO
            } else {
                effective_delay.min(timeout)
            };
            if !sleep_for.is_zero() {
                tokio::time::sleep(sleep_for).await;
            }
            if !effective_delay.is_zero() && effective_delay >= timeout {
                return DiscoveryOutcome {
                    stdout: String::new(),
                    stderr: String::new(),
                    exit_ok: false,
                    timed_out: true,
                    attached: true,
                    leftover: Some(0),
                };
            }
            let outcome = |stdout: String, stderr: String, exit_ok: bool| DiscoveryOutcome {
                stdout,
                stderr,
                exit_ok,
                timed_out: false,
                attached: false,
                leftover: None,
            };
            if argv.iter().any(|arg| arg == "--version") {
                let mut queue = self.version_outputs.lock().unwrap();
                let out = if queue.len() > 1 {
                    queue.pop_front().unwrap()
                } else {
                    queue.front().cloned().unwrap_or_default()
                };
                return outcome(out, String::new(), true);
            }
            if argv.iter().any(|arg| arg == "debug") && argv.iter().any(|arg| arg == "models") {
                return outcome(self.codex_models_json.clone(), String::new(), true);
            }
            if argv.first().map(|s| s.as_str()) == Some("brew") {
                return outcome(self.brew_info.clone(), String::new(), true);
            }
            match &self.upgrade_result {
                Ok(text) => outcome(text.clone(), String::new(), true),
                Err(message) => outcome(String::new(), message.clone(), false),
            }
        }
    }

    /// 假最新版本来源：registry 与指针文件都查表，查不到就是没有。调用次数可数，
    /// 计数测试靠它断言走 list 时连 registry 都没碰。
    struct FakeLatestSource {
        registry: HashMap<String, String>,
        pointer: Option<String>,
        npm_calls: Mutex<Vec<String>>,
    }

    impl FakeLatestSource {
        fn with_registry(entries: &[(&str, &str)]) -> Self {
            Self {
                registry: entries
                    .iter()
                    .map(|(pkg, ver)| ((*pkg).to_string(), (*ver).to_string()))
                    .collect(),
                pointer: None,
                npm_calls: Mutex::new(Vec::new()),
            }
        }

        fn npm_call_count(&self) -> usize {
            self.npm_calls.lock().unwrap().len()
        }
    }

    impl CliLatestSource for FakeLatestSource {
        async fn npm_latest(&self, package: String) -> Option<String> {
            self.npm_calls.lock().unwrap().push(package.clone());
            self.registry.get(&package).cloned()
        }

        async fn pointer_latest(&self, _url: String) -> Option<String> {
            self.pointer.clone()
        }
    }

    #[test]
    fn parse_version_text_should_extract_first_version() {
        assert_eq!(parse_version_text("2.1.87 (Claude Code)"), "2.1.87");
        assert_eq!(parse_version_text("opencode 1.14.25"), "1.14.25");
        assert_eq!(parse_version_text("v0.122.0"), "0.122.0");
        assert_eq!(parse_version_text("codex-cli 0.41.0\n"), "0.41.0");
        assert_eq!(parse_version_text("1.2.3-beta.4"), "1.2.3-beta.4");
        assert_eq!(parse_version_text("1.0.87-0"), "1.0.87-0");
        assert_eq!(
            parse_version_text("\u{1b}[32m1.2.3\u{1b}[0m ready"),
            "1.2.3",
            "ANSI 转义里的数字不能误扫成版本"
        );
        assert_eq!(parse_version_text("no digits here"), "");
        assert_eq!(
            parse_version_text("built 2026-01-01"),
            "",
            "日期不是版本号"
        );
        assert_eq!(
            parse_version_text("build 2026.10.01-e373342"),
            "2026.10.01-e373342",
            "日期型构建号会被扫成版本号——混型拦截放在比较层，不在解析层猜"
        );
    }

    #[test]
    fn cli_version_is_newer_should_compare_core_and_prerelease() {
        assert!(cli_version_is_newer("2.0.0", "1.9.9"));
        assert!(!cli_version_is_newer("1.9.9", "2.0.0"));
        assert!(!cli_version_is_newer("1.0.87", "1.0.87"));
        assert!(!cli_version_is_newer("1.0", "1.0.0"), "缺段补 0，两边相等不算新");
        assert!(
            cli_version_is_newer("1.0.87", "1.0.87-0"),
            "正式版比预发布版新（opencode 1.0.87-0 即此形）"
        );
        assert!(!cli_version_is_newer("1.0.87-0", "1.0.87"));
        assert!(cli_version_is_newer("1.0.0-alpha.1", "1.0.0-alpha"));
        assert!(!cli_version_is_newer("1.0.0-alpha", "1.0.0-alpha.1"));
        assert!(!cli_version_is_newer("", "1.0.0"));
        assert!(!cli_version_is_newer("1.0.0", ""));
        assert!(
            !cli_version_is_newer("1.2.3", "2026.10.01"),
            "日期型对 semver 混型不比大小（2026>1 会误判已最新）"
        );
        assert!(!cli_version_is_newer("2026.10.01", "1.2.3"));
        assert!(
            cli_version_is_newer("2026.11.01", "2026.10.01"),
            "两边都是日期型照常比"
        );
    }

    #[test]
    fn cli_specs_should_cover_every_candidate_program() {
        let candidate_stems: Vec<&str> = EXTERNAL_AGENT_CANDIDATES
            .iter()
            .map(|c| c.program)
            .collect();
        assert_eq!(candidate_stems.len(), 15);
        for stem in &candidate_stems {
            let spec = cli_spec_for(stem)
                .unwrap_or_else(|| panic!("候选程序 {stem} 必须有 spec"));
            assert_eq!(spec.program, *stem);
            if spec.unsupported_reason.is_empty() {
                let supported_somehow = !spec.npm_packages.is_empty()
                    || !spec.brew_names.is_empty()
                    || !spec.self_update_args.is_empty();
                assert!(
                    supported_somehow,
                    "{stem} 没有登记不支持原因时必须至少有一种升级路径"
                );
            }
        }
        for unsupported in ["agy", "kiro-cli", "traecli", "muse"] {
            let spec = cli_spec_for(unsupported).unwrap();
            assert!(
                !spec.unsupported_reason.is_empty(),
                "{unsupported} 必须明示不支持原因，不硬编命令"
            );
            assert!(spec.npm_packages.is_empty(), "{unsupported} 不许猜包名");
        }
        // grok 无 npm 包，最新版本走指针文件。
        let grok = cli_spec_for("grok").unwrap();
        assert!(matches!(grok.latest, CliLatestKind::PointerFile(_)));
        // opencode 的自家升级要带版本号。
        assert!(cli_spec_for("opencode").unwrap().target_with_version);
    }

    #[test]
    fn detect_install_kind_should_classify_by_real_path() {
        let claude_spec = cli_spec_for("claude").unwrap();
        assert_eq!(
            detect_install_kind(
                Path::new("C:/Users/t/.local/share/claude/versions/2.1.0/claude.exe"),
                None,
                claude_spec,
            ),
            CliInstallKind::SelfManaged
        );
        assert_eq!(
            detect_install_kind(
                Path::new("C:\\Users\\t\\AppData\\Roaming\\npm\\claude.cmd"),
                Some("%dp0%\\..\\lib\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"),
                claude_spec,
            ),
            CliInstallKind::Npm("@anthropic-ai/claude-code".to_string()),
            "Windows npm 垫片靠 shim 文本认包"
        );

        let codex_spec = cli_spec_for("codex").unwrap();
        assert_eq!(
            detect_install_kind(
                Path::new("/opt/homebrew/Cellar/codex/0.44.0/libexec/codex"),
                None,
                codex_spec,
            ),
            CliInstallKind::Brew("codex".to_string())
        );
        assert_eq!(
            detect_install_kind(
                Path::new("C:/Users/t/.codex/packages/standalone/codex.exe"),
                None,
                codex_spec,
            ),
            CliInstallKind::SelfManaged
        );
        assert_eq!(
            detect_install_kind(
                Path::new("C:/Users/t/AppData/Local/Volta/bin/codex.exe"),
                None,
                codex_spec,
            ),
            CliInstallKind::Volta
        );

        let pi_spec = cli_spec_for("pi").unwrap();
        assert_eq!(
            detect_install_kind(
                Path::new("C:/Users/t/.bun/install/cache/pi"),
                None,
                pi_spec,
            ),
            CliInstallKind::Bun
        );
        assert_eq!(
            detect_install_kind(Path::new("C:/tools/pi.exe"), None, pi_spec),
            CliInstallKind::Unknown
        );
    }

    #[test]
    fn assemble_update_info_should_degrade_with_reason_not_error() {
        let codex_spec = cli_spec_for("codex").unwrap();
        let resolved = Path::new("C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd");

        let upgradable = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "0.41.0".to_string(),
            Some("0.42.0".to_string()),
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(upgradable.can_update);
        assert_eq!(
            upgradable.update_command,
            "npm install -g @openai/codex@latest"
        );
        assert!(upgradable.unsupported_reason.is_empty());

        let latest_missing = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "0.41.0".to_string(),
            None,
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(!latest_missing.can_update);
        assert!(
            latest_missing.unsupported_reason.contains("未能确认最新版本"),
            "原样：{}",
            latest_missing.unsupported_reason
        );

        let installed_missing = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            String::new(),
            Some("0.42.0".to_string()),
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(!installed_missing.can_update);
        assert!(installed_missing
            .unsupported_reason
            .contains("未能读取当前版本"));

        let up_to_date = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "0.42.0".to_string(),
            Some("0.42.0".to_string()),
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(!up_to_date.can_update);
        assert!(up_to_date.unsupported_reason.contains("已是最新版本"));

        let program_files = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "0.41.0".to_string(),
            Some("0.42.0".to_string()),
            Some(Path::new("C:/Program Files/Codex/codex.cmd")),
            false,
            false,
            false,
            0,
        );
        assert!(!program_files.can_update);
        assert!(
            program_files
                .unsupported_reason
                .contains("管理员"),
            "原样：{}",
            program_files.unsupported_reason
        );
        assert!(
            program_files.update_command.contains("npm install -g"),
            "拒绝在应用内升时仍给出可复制的管理员命令"
        );

        // 日期型已装版本对 semver 发布版本：形态不一致降级，不许误判「已是最新」。
        let shape_mismatch = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "2026.10.01".to_string(),
            Some("1.2.3".to_string()),
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(!shape_mismatch.can_update);
        assert!(
            shape_mismatch.unsupported_reason.contains("未能确认最新版本"),
            "原样：{}",
            shape_mismatch.unsupported_reason
        );
        assert!(
            shape_mismatch.unsupported_reason.contains("形态"),
            "原样：{}",
            shape_mismatch.unsupported_reason
        );

        // 两边都是日期型时照常比较，可以升级。
        let both_date_like = assemble_update_info(
            codex_spec,
            CliInstallKind::Npm("@openai/codex".to_string()),
            "2026.10.01".to_string(),
            Some("2026.11.01".to_string()),
            Some(resolved),
            false,
            false,
            false,
            0,
        );
        assert!(both_date_like.can_update, "两边同为日期型必须可正常判断");

        // opencode 自家升级：只显示文件名 + upgrade + 目标版本。
        let opencode_spec = cli_spec_for("opencode").unwrap();
        let self_managed = assemble_update_info(
            opencode_spec,
            CliInstallKind::SelfManaged,
            "1.0.87-0".to_string(),
            Some("1.0.87".to_string()),
            Some(Path::new("C:/Users/t/.opencode/bin/opencode.exe")),
            false,
            false,
            false,
            0,
        );
        assert!(self_managed.can_update, "1.0.87 比 1.0.87-0 新，必须可升");
        assert_eq!(self_managed.update_command, "opencode.exe upgrade 1.0.87");
    }

    #[test]
    fn brew_latest_from_json_should_read_stable_and_cask_version() {
        let formula = r#"{"formulae":[{"name":"codex","versions":{"stable":"0.44.0","head":"HEAD"}}]}"#;
        assert_eq!(brew_latest_from_json(formula).as_deref(), Some("0.44.0"));
        let cask = r#"{"casks":[{"token":"grok-build","version":"0.2.0"}]}"#;
        assert_eq!(brew_latest_from_json(cask).as_deref(), Some("0.2.0"));
        assert_eq!(brew_latest_from_json("{}"), None);
        assert_eq!(brew_latest_from_json("not json"), None);
    }

    #[tokio::test]
    async fn update_cli_inner_happy_path_should_run_npm_upgrade_and_reprobe() {
        let executor = FakeCliExecutor::new(
            &["codex 0.41.0", "codex 0.42.0"],
            Ok("added 1 package".to_string()),
        );
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let outcome = update_cli_inner(&executor, &latest, "codex", Some(resolved), None, 0)
            .await
            .expect("happy path 不报错");
        assert!(outcome.upgraded, "重读版本变了才算升级成功");
        assert_eq!(outcome.message, "已升级到 0.42.0。");
        assert_eq!(outcome.info.installed_version, "0.42.0");
        let calls = executor.calls();
        assert!(
            calls.iter().any(|argv| argv == &vec![
                "npm".to_string(),
                "install".to_string(),
                "-g".to_string(),
                "@openai/codex@latest".to_string(),
            ]),
            "升级 argv 必须来自 spec：{calls:?}"
        );
    }

    #[tokio::test]
    async fn update_cli_inner_without_latest_should_not_run_anything() {
        // 用 pi 而不是 codex：并发守卫按程序互斥，两条升级用例并行跑时不能撞同一程序。
        let executor = FakeCliExecutor::new(&["pi 0.1.0"], Ok("should not run".to_string()));
        let latest = FakeLatestSource::with_registry(&[]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@earendil-works/pi-coding-agent/bin/pi.cmd",
        );
        let outcome = update_cli_inner(&executor, &latest, "pi", Some(resolved), None, 0)
            .await
            .expect("取不到最新版本是降级不是错误");
        assert!(!outcome.upgraded);
        assert!(
            outcome.info.unsupported_reason.contains("未能确认最新版本"),
            "原样：{}",
            outcome.info.unsupported_reason
        );
        let calls = executor.calls();
        assert!(
            !calls.iter().any(|argv| argv.first().map(|s| s.as_str()) == Some("npm")),
            "确认不了最新版本时不许执行升级命令：{calls:?}"
        );
    }

    #[tokio::test]
    async fn update_cli_inner_for_unsupported_program_should_return_structured_error() {
        let executor = FakeCliExecutor::new(&["agy 1.0.0"], Ok(String::new()));
        let latest = FakeLatestSource::with_registry(&[]);
        let err = update_cli_inner(
            &executor,
            &latest,
            "agy",
            Some(PathBuf::from("C:/tools/agy.exe")),
            None,
            0,
        )
        .await;
        match err {
            Err(ExternalAgentModelError::CliUpdateUnsupported { program, reason }) => {
                assert_eq!(program, "agy");
                assert_eq!(
                    reason, "请打开 agy 右上角手动升级",
                    "agy 的不支持文案就是这一句原话，不许改写"
                );
            }
            other => panic!("agy 升级必须是结构化不支持错误，实际：{other:?}"),
        }

        let err = update_cli_inner(
            &executor,
            &latest,
            "not-a-real-cli",
            Some(PathBuf::from("C:/tools/x.exe")),
            None,
            0,
        )
        .await;
        assert!(
            matches!(
                err,
                Err(ExternalAgentModelError::CliUpdateUnsupported { .. })
            ),
            "不在白名单的程序同样结构化拒绝"
        );
    }

    #[tokio::test]
    async fn version_probe_should_run_on_refresh_but_never_on_list() {
        // 真实 backend 名（codex）+ 落盘存在的假程序：发现真走一遍 `debug models`
        //（经注入的假执行器），它返回什么清单就用什么。版本探测只该在 refresh 出现。
        // 路径摆在 node_modules/@openai/codex 下，安装方式能认出 npm 包。
        let dir = std::env::temp_dir().join(format!(
            "pai-version-probe-count-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let stub = dir
            .join("node_modules")
            .join("@openai")
            .join("codex")
            .join("bin")
            .join("codex.cmd");
        std::fs::create_dir_all(stub.parent().expect("stub 父目录")).expect("建 stub 目录");
        std::fs::write(&stub, "@echo off\r\n").expect("造假程序文件");
        let program = stub.display().to_string();

        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let version_calls = |executor: &FakeCliExecutor| {
            executor
                .calls()
                .iter()
                .filter(|argv| argv.iter().any(|arg| arg == "--version"))
                .count()
        };
        let discovery_calls = |executor: &FakeCliExecutor| {
            executor
                .calls()
                .iter()
                .filter(|argv| {
                    argv.iter().any(|arg| arg == "debug") && argv.iter().any(|arg| arg == "models")
                })
                .count()
        };

        let listed = list_external_agent_models_inner(
            "codex".to_string(),
            program.clone(),
            &executor,
            &latest,
        )
        .await;
        assert_eq!(
            discovery_calls(&executor),
            1,
            "list 必须真走一遍发现流程（debug models 经执行器）：{:?}",
            executor.calls()
        );
        assert!(listed.supported, "假执行器喂的清单必须被解析出来");
        assert_eq!(listed.models.len(), 1);
        assert_eq!(listed.models[0].id, "gpt-test");
        assert_eq!(
            version_calls(&executor),
            0,
            "走 list 时版本探测执行器被调用了 {} 次：{:?}",
            version_calls(&executor),
            executor.calls()
        );
        assert_eq!(
            latest.npm_call_count(),
            0,
            "走 list 时不许碰 registry（版本探测的第二条腿）"
        );
        assert!(
            listed.installed_version.is_empty() && !listed.can_update,
            "list 的六个版本字段留空，由前端当「未检查」处理（计数断言才是锁，字段只是结果）"
        );

        let refreshed = refresh_external_agent_models_inner_with(
            None,
            "codex",
            &program,
            Some(stub.clone()),
            &executor,
            &latest,
            None,
            0,
        )
        .await;
        assert_eq!(
            version_calls(&executor),
            1,
            "走 refresh 时必须跑一次版本探测：{:?}",
            executor.calls()
        );
        assert_eq!(refreshed.installed_version, "0.41.0");
        assert_eq!(refreshed.latest_version, "0.42.0");
        assert!(refreshed.can_update);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// registry 腿慢（每次查询睡 300ms）且只有 50ms 预算：HTTP 腿没有内层收尸可走，
    /// 只能被外层 timeout 兜底截断，整单降级「未能确认最新版本（探测超过总预算）」。
    /// 这条测试锁的是外层兜底本身还在、且原因写明是总预算截断。
    struct SlowLatestSource;

    impl CliLatestSource for SlowLatestSource {
        async fn npm_latest(&self, _package: String) -> Option<String> {
            tokio::time::sleep(Duration::from_millis(300)).await;
            Some("9.9.9".to_string())
        }

        async fn pointer_latest(&self, _url: String) -> Option<String> {
            None
        }
    }

    #[tokio::test]
    async fn probe_over_budget_should_degrade_to_unconfirmed_latest() {
        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        let latest = SlowLatestSource;
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );

        let started = std::time::Instant::now();
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_millis(50),
            None,
            0,
        )
        .await;
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "探测必须被总预算刹住，实际 {:?}",
            started.elapsed()
        );
        assert!(!info.can_update);
        assert!(
            info.latest_version.is_empty(),
            "超预算时 latest_version 留空，原样：{}",
            info.latest_version
        );
        assert!(
            info.unsupported_reason.contains("未能确认最新版本"),
            "原样：{}",
            info.unsupported_reason
        );
        assert!(
            info.unsupported_reason.contains("总预算"),
            "原因要说清是被总预算降级的，原样：{}",
            info.unsupported_reason
        );
    }

    #[test]
    fn clamped_inner_timeout_should_stay_below_remaining_budget() {
        // 正常预算：单次上限被安全窗钳到剩余预算以内，严格小于外层剩余。
        let clamped = clamped_inner_timeout(Duration::from_secs(20), Duration::from_secs(20));
        assert_eq!(clamped, Duration::from_secs(18));
        assert!(clamped < Duration::from_secs(20));

        // brew 的 30 秒单次上限不得越过总预算。
        let brew = clamped_inner_timeout(CLI_BREW_INFO_TIMEOUT, CLI_PROBE_TOTAL_BUDGET);
        assert_eq!(brew, Duration::from_secs(18));
        assert!(brew < CLI_PROBE_TOTAL_BUDGET);

        // 单次上限本来就小时原样放行（不被安全窗误伤）。
        assert_eq!(
            clamped_inner_timeout(Duration::from_secs(5), Duration::from_secs(20)),
            Duration::from_secs(5)
        );

        // 剩余预算耗尽时钳到 1ms 地板：让内层收尸路径有机会触发自己回 outcome，
        // 而不是 0 秒（0 秒会让真实执行器起一个没时间跑的进程）。
        assert_eq!(
            clamped_inner_timeout(Duration::from_secs(20), Duration::ZERO),
            Duration::from_millis(1)
        );
        assert_eq!(
            clamped_inner_timeout(Duration::from_secs(20), Duration::from_secs(1)),
            Duration::from_millis(1),
            "安全窗占满剩余预算时也走地板，不为负"
        );

        // 生产口径的硬关系：两条执行器腿的钳制值都严格小于总预算。
        for single in [CLI_VERSION_PROBE_TIMEOUT, CLI_BREW_INFO_TIMEOUT] {
            assert!(
                clamped_inner_timeout(single, CLI_PROBE_TOTAL_BUDGET) < CLI_PROBE_TOTAL_BUDGET,
                "内层超时必须严格小于外层剩余预算，留出收尸与日志的时间窗"
            );
        }
    }

    #[tokio::test]
    async fn probe_with_slow_version_leg_should_degrade_without_outer_cutoff() {
        // 小预算同判别力：总预算 4 秒 → 内层钳到 2 秒（安全窗）。`--version` 腿慢到
        // 10 秒，假执行器在传入的 2 秒 timeout 处收尸回 outcome；registry 腿照常
        // 快速拿到 0.42.0。耗时约 2 秒而不是真实口径的 18 秒，整组不必为它等一个量级。
        let mut executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        executor.version_delay = Duration::from_secs(10);
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );

        let started = std::time::Instant::now();
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(4),
            None,
            0,
        )
        .await;
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "探测应在外层预算内由内层收尸返回，实际 {:?}",
            started.elapsed()
        );
        assert!(!info.can_update, "版本腿超时了，本次探测还是不能升");
        assert!(info.installed_version.is_empty(), "超时收尸回来的 outcome 没有版本");
        assert_eq!(info.latest_version, "0.42.0", "另一条腿照常拿到最新版本");
        assert!(
            info.unsupported_reason.contains("未能读取当前版本"),
            "原样：{}",
            info.unsupported_reason
        );
        assert!(
            !info.unsupported_reason.contains("总预算"),
            "内层收尸先行时不该走外层截断降级，原样：{}",
            info.unsupported_reason
        );
        // 传入执行器的 timeout 必须是钳制值 2 秒（4 − 安全窗 2），不是单次上限 20 秒：
        // 钳制被删回去时这条先红，不靠时序竞态猜。
        assert!(
            executor
                .timeouts()
                .iter()
                .all(|timeout| *timeout == Duration::from_secs(2)),
            "内层 timeout 必须钳到 2 秒，实际收到：{:?}",
            executor.timeouts()
        );
    }

    #[tokio::test]
    async fn probe_with_slow_brew_leg_should_degrade_without_outer_cutoff() {
        // 小预算同判别力：总预算 4 秒 → brew 腿内层钳到 2 秒。`brew info` 腿慢到
        // 10 秒，假执行器在传入的 2 秒 timeout 处收尸回 outcome；`--version` 腿照常
        // 快速返回 0.41.0。哪天把 brew 钳制删回 30 秒单次上限，这条必须红：
        // 传入 timeout 会变 30 秒、且外层 4 秒先截断成「总预算」降级。
        let mut executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        executor.brew_delay = Duration::from_secs(10);
        // brew_info 本来能给出最新版本，但慢腿在 timeout 处收尸、根本读不到它。
        executor.brew_info =
            r#"{"formulae":[{"name":"codex","versions":{"stable":"0.42.0"}}]}"#.to_string();
        let latest = FakeLatestSource::with_registry(&[]);
        let resolved = PathBuf::from("/opt/homebrew/Cellar/codex/0.44.0/libexec/codex");

        let started = std::time::Instant::now();
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(4),
            None,
            0,
        )
        .await;
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "探测应在外层预算内由内层收尸返回，实际 {:?}",
            started.elapsed()
        );
        assert!(
            executor.calls().iter().any(|argv| argv == &vec![
                "brew".to_string(),
                "info".to_string(),
                "--json=v2".to_string(),
                "codex".to_string(),
            ]),
            "brew 腿必须真走 brew info：{:?}",
            executor.calls()
        );
        // brew 腿按剩余预算钳制（deadline − now − 安全窗），传入值会比 2 秒略小，
        // 故断言区间而非等值：≤2 秒拦住删回 30 秒单次上限，>1 秒拦住钳成地板值。
        assert!(
            executor
                .timeouts()
                .iter()
                .all(|timeout| *timeout <= Duration::from_secs(2)
                    && *timeout > Duration::from_secs(1)),
            "brew 腿 timeout 必须钳在 (1s, 2s]（4 − 安全窗 2 后按剩余量算），不是 30 秒单次上限，实际收到：{:?}",
            executor.timeouts()
        );
        assert!(!info.can_update, "brew 腿超时收尸，本次探测确认不了最新版本");
        assert_eq!(info.installed_version, "0.41.0", "--version 腿照常快速拿到已装版本");
        assert!(info.latest_version.is_empty(), "brew 腿超时回来的 outcome 没有最新版本");
        assert!(
            info.unsupported_reason.contains("未能确认最新版本"),
            "原样：{}",
            info.unsupported_reason
        );
        assert!(
            !info.unsupported_reason.contains("总预算"),
            "内层收尸先行时不该走外层截断降级，原样：{}",
            info.unsupported_reason
        );
        assert_eq!(latest.npm_call_count(), 0, "brew 安装不走 registry");
    }

    #[test]
    fn cli_upgrade_guard_should_reject_concurrent_same_program() {
        let first = try_begin_cli_upgrade("devin").expect("第一个守卫必须拿到");
        assert!(
            try_begin_cli_upgrade("devin").is_none(),
            "同程序第二个升级必须被拒"
        );
        drop(first);
        assert!(
            try_begin_cli_upgrade("devin").is_some(),
            "守卫释放后同程序可再次升级"
        );
    }

    #[test]
    fn latest_cache_entry_fresh_should_expire_success_after_24h_failure_after_1h() {
        let base = 1_800_000_000_000i64;
        let success = LatestCacheEntry {
            latest: Some("1.2.3".to_string()),
            checked_at_ms: base,
        };
        assert!(latest_cache_entry_fresh(&success, base));
        assert!(
            latest_cache_entry_fresh(&success, base + LATEST_CACHE_SUCCESS_TTL_MS - 1),
            "成功条目 24 小时内新鲜"
        );
        assert!(
            !latest_cache_entry_fresh(&success, base + LATEST_CACHE_SUCCESS_TTL_MS),
            "成功条目满 24 小时过期"
        );
        let failure = LatestCacheEntry {
            latest: None,
            checked_at_ms: base,
        };
        assert!(
            latest_cache_entry_fresh(&failure, base + LATEST_CACHE_FAILURE_TTL_MS - 1),
            "失败条目 1 小时内新鲜（不许每次检查都重打不可达的发布源）"
        );
        assert!(
            !latest_cache_entry_fresh(&failure, base + LATEST_CACHE_FAILURE_TTL_MS),
            "失败条目满 1 小时过期重查"
        );
        assert!(
            latest_cache_entry_fresh(&success, base - 1),
            "时钟回拨按新鲜处理，免得反复外呼"
        );
    }

    /// 在临时目录里种一份最新版本缓存文件，回缓存文件路径。目录按调用方标签 +
    /// 进程号隔离，测试互不干扰；调用方负责删。
    fn seed_latest_cache(
        tag: &str,
        entries: &[(&str, Option<&str>, i64)],
    ) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "pai-latest-cache-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建缓存种子目录");
        let mut map = LatestCacheMap::new();
        for (key, latest, checked_at_ms) in entries {
            map.insert(
                (*key).to_string(),
                LatestCacheEntry {
                    latest: latest.map(str::to_string),
                    checked_at_ms: *checked_at_ms,
                },
            );
        }
        let path = dir.join(LATEST_CACHE_FILE_NAME);
        std::fs::write(&path, serde_json::to_vec(&map).expect("序列化缓存种子"))
            .expect("写缓存种子");
        (dir, path)
    }

    fn codex_cache_key() -> String {
        latest_cache_key(
            cli_spec_for("codex").unwrap(),
            &CliInstallKind::Npm("@openai/codex".to_string()),
        )
    }

    #[tokio::test]
    async fn probe_should_hit_fresh_latest_cache_without_network() {
        let now_ms = 1_800_000_000_000i64;
        let checked_at = now_ms - 3_600_000;
        let (dir, cache_path) = seed_latest_cache(
            "hit",
            &[(&codex_cache_key(), Some("0.42.0"), checked_at)],
        );
        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        // registry 里放一个不一样的版本：_probe 只要外呼就会拿到 9.9.9，
        // 拿到 0.42.0 就证明吃的是缓存而不是现查。
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "9.9.9")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(20),
            Some(&cache_path),
            now_ms,
        )
        .await;
        assert_eq!(
            latest.npm_call_count(),
            0,
            "缓存新鲜时不许打 registry，一次都不行"
        );
        assert_eq!(info.latest_version, "0.42.0", "吃的是缓存里那个版本");
        assert!(info.latest_from_cache, "回包要标明来自缓存");
        assert_eq!(info.latest_checked_at_ms, checked_at, "回缓存条目的查询时刻");
        assert_eq!(info.installed_version, "0.41.0", "已装版本不跟缓存，照跑 --version");
        assert!(info.can_update, "{}", info.unsupported_reason);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn probe_should_refetch_after_latest_cache_expires() {
        let now_ms = 1_800_000_000_000i64;
        let (dir, cache_path) = seed_latest_cache(
            "expired",
            &[(
                &codex_cache_key(),
                Some("0.42.0"),
                now_ms - LATEST_CACHE_SUCCESS_TTL_MS - 1,
            )],
        );
        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.43.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(20),
            Some(&cache_path),
            now_ms,
        )
        .await;
        assert!(
            latest.npm_call_count() > 0,
            "缓存过期必须真查，registry 计数：{}",
            latest.npm_call_count()
        );
        assert_eq!(info.latest_version, "0.43.0", "过期重查拿到新版本");
        assert!(!info.latest_from_cache);
        assert_eq!(info.latest_checked_at_ms, now_ms);
        // 新结果要落盘顶掉旧条目，下次检查吃新条目。
        let map = load_latest_cache(&cache_path);
        let entry = map
            .get(&codex_cache_key())
            .expect("重查后缓存条目必须在");
        assert_eq!(entry.latest.as_deref(), Some("0.43.0"));
        assert_eq!(entry.checked_at_ms, now_ms);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn probe_should_serve_fresh_failure_cache_without_network() {
        let now_ms = 1_800_000_000_000i64;
        let checked_at = now_ms - 1_800_000; // 30 分钟前失败，1 小时 TTL 内
        let (dir, cache_path) =
            seed_latest_cache("failure", &[(&codex_cache_key(), None, checked_at)]);
        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(20),
            Some(&cache_path),
            now_ms,
        )
        .await;
        assert_eq!(
            latest.npm_call_count(),
            0,
            "失败条目新鲜时不许重打发布源"
        );
        assert!(info.latest_version.is_empty(), "失败条目就是没有最新版本");
        assert!(info.latest_from_cache, "失败也要标明来自缓存（带查询时刻）");
        assert_eq!(info.latest_checked_at_ms, checked_at);
        assert_eq!(
            info.installed_version, "0.41.0",
            "已装版本不跟缓存：失败缓存期间仍照跑 --version"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn probe_should_treat_corrupt_cache_file_as_no_cache() {
        let now_ms = 1_800_000_000_000i64;
        let dir = std::env::temp_dir().join(format!(
            "pai-latest-cache-corrupt-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建损坏缓存目录");
        let cache_path = dir.join(LATEST_CACHE_FILE_NAME);
        std::fs::write(&cache_path, "not json {{{").expect("写损坏缓存文件");

        let executor = FakeCliExecutor::new(&["codex 0.41.0"], Ok(String::new()));
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let info = probe_cli_update_info(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Duration::from_secs(20),
            Some(&cache_path),
            now_ms,
        )
        .await;
        // 损坏降级：不报错、不假装命中，正常重查并把文件写回可用状态。
        assert_eq!(info.latest_version, "0.42.0", "损坏文件当无缓存重查");
        assert!(!info.latest_from_cache);
        assert!(
            latest.npm_call_count() > 0,
            "损坏降级后必须真查过：{}",
            latest.npm_call_count()
        );
        let map = load_latest_cache(&cache_path);
        assert_eq!(
            map.get(&codex_cache_key())
                .and_then(|entry| entry.latest.as_deref()),
            Some("0.42.0"),
            "重查后文件应被写回成可读缓存（自愈）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn upgrade_should_invalidate_latest_cache_entry() {
        let now_ms = 1_800_000_000_000i64;
        let (dir, cache_path) = seed_latest_cache(
            "invalidate",
            &[(&codex_cache_key(), Some("0.42.0"), now_ms - 3_600_000)],
        );
        let executor = FakeCliExecutor::new(
            &["codex 0.41.0", "codex 0.42.0"],
            Ok("added 1 package".to_string()),
        );
        let latest = FakeLatestSource::with_registry(&[("@openai/codex", "0.42.0")]);
        let resolved = PathBuf::from(
            "C:/Users/t/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.cmd",
        );
        let outcome = update_cli_inner(
            &executor,
            &latest,
            "codex",
            Some(resolved),
            Some(&cache_path),
            now_ms,
        )
        .await
        .expect("升级 happy path 不报错");
        assert!(outcome.upgraded, "重读版本变了才算升级成功");
        assert!(
            load_latest_cache(&cache_path)
                .get(&codex_cache_key())
                .is_none(),
            "刚升级完必须立刻作废缓存条目，下次探测重查"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detect_install_kind_should_follow_shim_landing_not_shim_existence() {
        let codex_spec = cli_spec_for("codex").unwrap();
        // .cmd 垫片在 npm 全局目录下，但文本里顺不到 node_modules 落点：
        // 光有垫片不算 npm 证据（pnpm/yarn/bun 同样生成 .cmd）。
        assert_eq!(
            detect_install_kind(
                Path::new("C:\\Users\\t\\AppData\\Roaming\\npm\\codex.cmd"),
                Some("@ECHO off\r\n\"%dp0%\\codex-real.exe\" %*\r\n"),
                codex_spec,
            ),
            CliInstallKind::Unknown,
            "垫片顺不到落点就不能认 npm"
        );
        // 垫片文本里先出现的候选名不算数，顺着落点认的包才算。
        let pi_spec = cli_spec_for("pi").unwrap();
        let shim = "REM old install was @mariozechner/pi-coding-agent\r\n\
                    \"%~dp0%\\..\\lib\\node_modules\\@earendil-works\\pi-coding-agent\\bin\\pi.exe\" %*";
        assert_eq!(
            detect_install_kind(
                Path::new("C:\\Users\\t\\AppData\\Roaming\\npm\\pi.cmd"),
                Some(shim),
                pi_spec,
            ),
            CliInstallKind::Npm("@earendil-works/pi-coding-agent".to_string()),
            "认落点里的包，不认文本里先出现的候选名"
        );
        // pnpm 垫片：文本里有 .pnpm 段就是 pnpm 装，哪怕是 .cmd 扩展名。
        let pnpm_shim = "\"%~dp0%\\..\\node_modules\\.pnpm\\@openai+codex@0.42.0\\node_modules\\@openai\\codex\\bin\\codex.exe\" %*";
        assert_eq!(
            detect_install_kind(
                Path::new("C:\\Users\\t\\AppData\\Local\\pnpm\\codex.cmd"),
                Some(pnpm_shim),
                codex_spec,
            ),
            CliInstallKind::Pnpm,
            "pnpm 全局同样生成 .cmd，靠 .pnpm 段区分"
        );
    }

    #[test]
    fn assemble_should_show_official_command_when_source_unknown() {
        let pi_spec = cli_spec_for("pi").unwrap();
        let info = assemble_update_info(
            pi_spec,
            CliInstallKind::Unknown,
            "0.1.0".to_string(),
            Some("0.2.0".to_string()),
            Some(Path::new("C:/tools/pi.exe")),
            false,
            false,
            false,
            0,
        );
        assert!(!info.can_update, "认不出来源时不能在应用内升级");
        assert!(
            info.unsupported_reason.contains("认不出来源"),
            "原因要明说认不出来源，原样：{}",
            info.unsupported_reason
        );
        assert_eq!(
            info.update_command,
            "npm install -g @earendil-works/pi-coding-agent@latest",
            "给登记的官方命令让人手动执行"
        );
        assert!(
            info.unsupported_reason.contains(&info.update_command),
            "原因里要带出官方命令本身：{}",
            info.unsupported_reason
        );

        // 有自家更新器的直接走应用内升级：claude 认不出来源也能一键升级。
        let claude_spec = cli_spec_for("claude").unwrap();
        let claude_info = assemble_update_info(
            claude_spec,
            CliInstallKind::Unknown,
            "2.1.0".to_string(),
            Some("2.2.0".to_string()),
            Some(Path::new("C:/tools/claude.exe")),
            false,
            false,
            false,
            0,
        );
        assert!(claude_info.can_update, "原样：{}", claude_info.unsupported_reason);
        assert_eq!(claude_info.update_command, "claude.exe update");
        assert!(claude_info.unsupported_reason.is_empty());
    }

    #[test]
    fn assemble_claude_should_prefer_self_update_for_npm_install() {
        let claude_spec = cli_spec_for("claude").unwrap();
        let info = assemble_update_info(
            claude_spec,
            CliInstallKind::Npm("@anthropic-ai/claude-code".to_string()),
            "2.1.0".to_string(),
            Some("2.2.0".to_string()),
            Some(Path::new(
                "C:/Users/t/AppData/Roaming/npm/node_modules/@anthropic-ai/claude-code/bin/claude.exe",
            )),
            false,
            false,
            false,
            0,
        );
        assert!(info.can_update, "原样：{}", info.unsupported_reason);
        assert_eq!(
            info.update_command, "claude.exe update",
            "claude 走自家 update（对 npm 装同样有效），不走 npm install"
        );
    }

    #[test]
    fn assemble_qoder_should_offer_self_update_not_npm_command() {
        // qoder 脚本装是原生独立二进制：npm 命令升的是另一份 JS bundle，
        // 给用户 npm 命令等于让他升错对象。三个口径都要锁死：
        // SelfManaged 与 Unknown 都走 qoder update 并可应用内升级；
        // npm 装仍走 npm（不开 prefer_self_update）：包才是它的升级路。
        let qoder_spec = cli_spec_for("qoder").unwrap();
        assert_eq!(qoder_spec.self_update_args, ["update"]);

        let self_managed = assemble_update_info(
            qoder_spec,
            CliInstallKind::SelfManaged,
            "1.0.0".to_string(),
            Some("1.1.0".to_string()),
            Some(Path::new("C:/Users/t/.qoder/bin/qoder")),
            false,
            false,
            false,
            0,
        );
        assert!(self_managed.can_update, "原样：{}", self_managed.unsupported_reason);
        assert_eq!(self_managed.update_command, "qoder update");
        assert!(
            !self_managed.update_command.contains("npm"),
            "脚本装绝不能给 npm 命令：{}",
            self_managed.update_command
        );

        let unknown = assemble_update_info(
            qoder_spec,
            CliInstallKind::Unknown,
            "1.0.0".to_string(),
            Some("1.1.0".to_string()),
            Some(Path::new("C:/tools/qoder.exe")),
            false,
            false,
            false,
            0,
        );
        assert!(unknown.can_update, "原样：{}", unknown.unsupported_reason);
        assert!(unknown.unsupported_reason.is_empty());
        assert_eq!(
            unknown.update_command, "qoder update",
            "认不出来源也用自家官方命令，不许给 @qoder-ai/qodercli 的 npm 命令"
        );
        assert!(
            !unknown.update_command.contains("npm")
                && !unknown.update_command.contains("qodercli"),
            "给错对象比不给更糟：{}",
            unknown.update_command
        );

        // npm 装的仍走 npm（不开 prefer_self_update）：包就是它的升级路。
        let npm_installed = assemble_update_info(
            qoder_spec,
            CliInstallKind::Npm("@qoder-ai/qodercli".to_string()),
            "1.0.0".to_string(),
            Some("1.1.0".to_string()),
            Some(Path::new(
                "C:/Users/t/AppData/Roaming/npm/node_modules/@qoder-ai/qodercli/cli.js",
            )),
            false,
            false,
            false,
            0,
        );
        assert!(npm_installed.can_update, "原样：{}", npm_installed.unsupported_reason);
        assert_eq!(
            npm_installed.update_command,
            "npm install -g @qoder-ai/qodercli@latest"
        );
    }

    #[test]
    fn cli_specs_should_register_official_upgrade_routes() {
        // opencode 官方现行 npm 包是 @opencode/cli，不是旧的 opencode-ai。
        let opencode = cli_spec_for("opencode").unwrap();
        assert_eq!(opencode.npm_packages.len(), 1);
        assert_eq!(opencode.npm_packages[0], "@opencode/cli");
        // claude 的自家更新器优先于 npm 命令。
        assert!(cli_spec_for("claude").unwrap().prefer_self_update);
        // qoder 官方二进制名是 qoder；存量配置里的旧名 qodercli 也要认得。
        // 自家更新命令必须在表里（脚本装升错对象那次教训），删了即红。
        assert_eq!(cli_spec_for("qoder").unwrap().program, "qoder");
        assert_eq!(cli_spec_for("qoder").unwrap().self_update_args, ["update"]);
        assert!(
            cli_spec_for("qodercli").is_some(),
            "存量 program=qodercli 的配置要能查到 spec"
        );
        // agy 不登记升级命令、不出按钮，原因就是手动升级那句原话。
        let agy = cli_spec_for("agy").unwrap();
        assert_eq!(agy.unsupported_reason, "请打开 agy 右上角手动升级");
        assert!(agy.self_update_args.is_empty() && agy.npm_packages.is_empty());
    }
}
