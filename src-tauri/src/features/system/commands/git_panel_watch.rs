// ==================== Git 面板仓库监视 ====================
// notify 递归监听 GitPanel 当前选中的仓库，让外部变化（编辑器保存、终端 git 操作、
// 外部工具）能自动刷新面板。架构复刻参考项目 gitron 的 watcher 裁剪版：
// - native watcher 优先（200ms 防抖），注册失败（含 Linux inotify 上限）回退 PollWatcher
// - 事件按路径分类：.git/HEAD→head、.git/index→workdir、其他 .git 内部→refs、非 .git→workdir
// - 100ms 合并窗口把一批事件折叠为最多三个布尔信号，一次 emit
// - refs 信号带指纹去重（HEAD + 全部 ref 的文件系统指纹），指纹未真变即丢弃，
//   避免 .git 内部噪音（index/index.lock/logs 等）触发无谓刷新；指纹不走 git 命令读缓存，
//   直接读文件元数据
// - 回调层 gitignore 过滤：第一版只解析仓库根 .gitignore，父目录命中即整棵子树丢弃
// 自适应降级状态机（用户策略）：status 单次耗时 >200ms → 停止监听进入降级；
// 降级中任意一次 status 调用（focus 刷新/手动刷新/操作收尾/tab 补载）<200ms → 恢复监听。
// 无专门探测定时器：计时与状态机收敛在 git_panel_status 命令内，恢复即重启监听。
//
// 注意：本文件由 include! 并入 main.rs 根作用域，不得顶层 use 与既有模块重名的类型，
// 一律使用完整路径。

// ---------- 常量 ----------

const GIT_PANEL_WATCH_DEBOUNCE_MS: u64 = 200;
const GIT_PANEL_WATCH_MERGE_WINDOW_MS: u64 = 100;
const GIT_PANEL_WATCH_POLL_INTERVAL_MS: u64 = 2000;
/// status 单次耗时降级阈值：超过则停监听，低于则恢复（用户策略）。
const GIT_PANEL_WATCH_DEGRADE_MS: u128 = 200;
const GIT_PANEL_WATCH_EVENT: &str = "easy-call:git-panel-changed";

// ---------- 信号与事件载荷 ----------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct GitPanelWatchSignals {
    workdir_changed: bool,
    head_changed: bool,
    refs_changed: bool,
}

impl GitPanelWatchSignals {
    fn is_empty(&self) -> bool {
        !self.workdir_changed && !self.head_changed && !self.refs_changed
    }

    fn merge(&mut self, other: GitPanelWatchSignals) {
        self.workdir_changed |= other.workdir_changed;
        self.head_changed |= other.head_changed;
        self.refs_changed |= other.refs_changed;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GitPanelWatchEventPayload {
    workspace_path: String,
    /// 这次事件属于哪个会话（订阅时登记的 session key）。前端按它过滤，
    /// 对不上的会话一律不处理——仓库状态是每会话一份，串过去就是一处场景的切换把另一处改掉。
    session_key: String,
    workdir_changed: bool,
    head_changed: bool,
    refs_changed: bool,
}

/// 把变更路径分类为面板刷新信号。
/// 路径按组件边界匹配 ".git"：`my.gitrepo/x` 不算 git 目录，`.gitignore` 属于工作区文件。
/// 扫描路径中全部 ".git" 出现位置，取第一个通过组件边界检查的匹配
/// （如 `E:/dotfiles.git/.git/HEAD` 应命中后者，识别为 head_changed）。
fn git_panel_watch_classify_path(path: &str) -> GitPanelWatchSignals {
    let normalized = path.replace('\\', "/");
    let mut search_from = 0;
    let mut matched_after: Option<&str> = None;
    while let Some(pos) = normalized[search_from..].find(".git") {
        let abs_pos = search_from + pos;
        let before_ok = abs_pos == 0 || normalized.as_bytes()[abs_pos - 1] == b'/';
        let after = &normalized[abs_pos + 4..];
        let after_ok = after.is_empty() || after.starts_with('/');
        if before_ok && after_ok {
            matched_after = Some(after);
            break;
        }
        search_from = abs_pos + 4;
    }
    let Some(after) = matched_after else {
        return GitPanelWatchSignals { workdir_changed: true, ..Default::default() };
    };
    match after {
        // .git 目录自身变化或 HEAD 变化都意味着分支/检出状态可能变了
        "" | "/HEAD" => GitPanelWatchSignals { head_changed: true, ..Default::default() },
        // 暂存区索引变化等价于工作区状态变化（外部 git add/reset 等）
        "/index" => GitPanelWatchSignals { workdir_changed: true, ..Default::default() },
        // 其他 .git 内部（index.lock/logs/objects 等）不是工作区改动：按 refs 处理，
        // 由指纹去重挡掉没有真实引用变化的噪音。
        // 注意：本应用自己的 status 查询一律带 --no-optional-locks，不写索引，
        // 否则这条链会自我触发
        _ => GitPanelWatchSignals { refs_changed: true, ..Default::default() },
    }
}

// ---------- gitignore 回调层过滤 ----------

struct GitPanelIgnoreFilter {
    search: gix_ignore::Search,
    repo_root: std::path::PathBuf,
}

impl GitPanelIgnoreFilter {
    /// 第一版边界：只解析仓库根 .gitignore（嵌套 ignore 文件与 info/exclude 后续补）。
    fn load(repo_root: &std::path::Path) -> Self {
        let mut search = gix_ignore::Search::default();
        let ignore_file = repo_root.join(".gitignore");
        if let Ok(bytes) = std::fs::read(&ignore_file) {
            // gix-ignore 0.24 起 add_patterns_buffer 返回 Result：解析失败不能静默吞掉，
            // 否则「忽略规则没生效」将无法从日志判断。
            if let Err(err) = search.add_patterns_buffer(
                &bytes,
                std::path::PathBuf::from(".gitignore"),
                None,
                gix_ignore::search::Ignore::default(),
            ) {
                runtime_log_warn(format!(
                    "[系统] 失败 任务=解析仓库根忽略规则 文件={} 原因={}",
                    ignore_file.display(),
                    err
                ));
            }
        } else {
            runtime_log_debug(format!(
                "[系统] 仓库根无 .gitignore，跳过忽略规则解析 文件={}",
                ignore_file.display()
            ));
        }
        Self {
            search,
            repo_root: repo_root.to_path_buf(),
        }
    }

    /// 逐级匹配相对路径的每一级祖先目录：任一级命中非 negation 规则即整棵子树丢弃。
    /// 与 git「被忽略目录内的文件无法 re-include」语义一致的第一版近似。
    fn is_ignored(&self, path: &std::path::Path) -> bool {
        let Ok(relative) = path.strip_prefix(&self.repo_root) else {
            return false;
        };
        let mut prefix = std::path::PathBuf::new();
        for component in relative.components() {
            prefix.push(component);
            let full = self.repo_root.join(&prefix);
            // 目录规则（target/）带 MUST_BE_DIR，必须明确 is_dir 才能命中；
            // 事件路径仍存在时按文件系统元数据判断，删除事件拿不到元数据按非目录
            let is_dir = std::fs::metadata(&full)
                .ok()
                .map(|metadata| metadata.is_dir());
            if self.matches_relative(&prefix, is_dir) {
                return true;
            }
        }
        false
    }

    fn matches_relative(&self, relative: &std::path::Path, is_dir: Option<bool>) -> bool {
        let normalized = relative.to_string_lossy().replace('\\', "/");
        // Windows 上 git 默认 core.ignorecase=true，路径大小写折叠匹配；其余平台敏感
        let case = if cfg!(windows) {
            gix_ignore::glob::pattern::Case::Fold
        } else {
            gix_ignore::glob::pattern::Case::Sensitive
        };
        let rel_bytes: &bstr::BStr = normalized.as_bytes().into();
        match self
            .search
            .pattern_matching_relative_path(rel_bytes, is_dir, case)
        {
            Some(m) => !m.pattern.is_negative(),
            None => false,
        }
    }
}

// ---------- watcher 持柄 ----------

/// watcher 持柄：inner 的 drop 会停止监视线程，必须与 state 同生命周期。
struct GitPanelWatcherHandle {
    /// 监视模式标签（原生/轮询），用于降级与启动日志
    mode: &'static str,
    #[expect(dead_code)] // 仅持柄：存活即监听，drop 即停止
    inner: Box<dyn std::any::Any + Send>,
}

/// 一个订阅归属登记：桌面窗口（`window:<label>`）或桥接客户端（`bridge:<client_id>`）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct GitPanelWatchSubscriber {
    owner: String,
    /// 本次 start 的订阅令牌：同一归属重新 start 会换新令牌，旧令牌的迟到 stop 不生效。
    token: String,
    session_key: String,
}

/// 订阅归属表：同一归属重复 start 只覆盖登记（去重），停监听只在表空时发生。
#[derive(Debug, Clone, Default)]
struct GitPanelWatchSubscriptions {
    entries: Vec<GitPanelWatchSubscriber>,
}

impl GitPanelWatchSubscriptions {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    /// 需要投递的会话键：按非空去重，保持最近登记的顺序。
    /// 同一窗口同键只推一次；不同窗口看同一仓库的不同会话时各送一次。
    fn distinct_session_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for subscriber in self.entries.iter().rev() {
            let key = subscriber.session_key.trim();
            if key.is_empty() || keys.iter().any(|existing| existing == key) {
                continue;
            }
            keys.push(key.to_string());
        }
        keys
    }

    /// 当前对外推送的会话键：取最近一次登记的非空会话键（与改造前「新会话接管」一致）。
    fn active_session_key(&self) -> String {
        self.distinct_session_keys().into_iter().next().unwrap_or_default()
    }

    /// 登记订阅：同一归属覆盖旧登记（刷新/会话切换/重复 start 都不会累加计数）。
    fn upsert(&mut self, owner: &str, token: &str, session_key: &str) {
        let entry = GitPanelWatchSubscriber {
            owner: owner.to_string(),
            token: token.to_string(),
            session_key: session_key.to_string(),
        };
        match self.entries.iter_mut().find(|subscriber| subscriber.owner == owner) {
            Some(existing) => *existing = entry,
            None => self.entries.push(entry),
        }
    }

    /// 退订：只有归属对得上才生效。
    /// - 带令牌时按令牌比对：刷新后新订阅换了令牌，旧 stop 不摘新订阅；
    /// - 旧客户端没令牌时退回会话键比对：旧会话的迟到 stop 不摘新会话订阅。
    fn remove(&mut self, owner: &str, token: &str, session_key: &str) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|subscriber| subscriber.owner == owner)
        else {
            return false;
        };
        let subscriber = &self.entries[index];
        if !token.is_empty() {
            // 带令牌的 stop 必须与当前登记令牌完全一致：当前登记没令牌也算对不上，
            // 旧令牌的迟到 stop 不得摘掉不带令牌的新登记。
            if subscriber.token != token {
                return false;
            }
        } else if !session_key.is_empty()
            && !subscriber.session_key.is_empty()
            && subscriber.session_key != session_key
        {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// 无条件摘掉某归属（页面刷新 / 窗口销毁 / 桥接断开时旧文档已无法再发 stop）。
    fn remove_owner(&mut self, owner: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|subscriber| subscriber.owner != owner);
        self.entries.len() != before
    }
}

struct GitPanelWatchState {
    repo_root: String,
    handle: Option<GitPanelWatcherHandle>,
    degraded: bool,
    /// 当前仓库的订阅归属表：全局单例同时只监听一个仓库，实例切仓库时由命令层重置。
    subscriptions: GitPanelWatchSubscriptions,
}

impl GitPanelWatchState {
    fn active_session_key(&self) -> String {
        self.subscriptions.active_session_key()
    }
}

static GIT_PANEL_WATCH_STATE: std::sync::OnceLock<parking_lot::Mutex<Option<GitPanelWatchState>>> =
    std::sync::OnceLock::new();
/// 最近一次 refs 指纹：用于把「.git 内部噪音写入但引用未真变」的事件折叠为 workdir。
static GIT_PANEL_LAST_REFS_FINGERPRINT: parking_lot::Mutex<u64> = parking_lot::Mutex::new(0);
/// start/stop 的异步入口串行化：resolve_root 有 await，不串行会让并发的 start/stop 乱序覆盖状态。
static GIT_PANEL_WATCH_OP_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// 在途 start 的失效标记：页面刷新 / 窗口销毁 / 桥接断开时由 release_owner
/// 从映射里移除并置失效；在途 start 最终提交时比对存活标记，失效就放弃登记。
/// 映射只保存在途 start 条目（start 结束时由 Drop 清掉），不会永久积累 bridge client_id。
struct GitPanelWatchOwnerTicketState {
    alive: std::sync::atomic::AtomicBool,
}

type GitPanelWatchOwnerTicket = std::sync::Arc<GitPanelWatchOwnerTicketState>;

static GIT_PANEL_WATCH_OWNER_TICKETS: std::sync::OnceLock<
    parking_lot::Mutex<std::collections::HashMap<String, GitPanelWatchOwnerTicket>>,
> = std::sync::OnceLock::new();

fn git_panel_watch_owner_tickets(
) -> &'static parking_lot::Mutex<std::collections::HashMap<String, GitPanelWatchOwnerTicket>> {
    GIT_PANEL_WATCH_OWNER_TICKETS.get_or_init(|| parking_lot::Mutex::new(std::collections::HashMap::new()))
}

fn git_panel_watch_ticket_alive(ticket: &GitPanelWatchOwnerTicket) -> bool {
    ticket.alive.load(std::sync::atomic::Ordering::SeqCst)
}

/// 吊销某归属的在途 start：移除映射条目并置失效。
/// 之后的 release_owner 再调不会对旧条目重复生效。
fn git_panel_watch_invalidate_owner_ticket(owner: &str) {
    let removed = {
        let mut tickets = git_panel_watch_owner_tickets().lock();
        tickets.remove(owner)
    };
    if let Some(ticket) = removed {
        ticket.alive.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// 一次 start 的在途凭证。同一归属的并发 start 共用同一份存活标记（同一 Arc），
/// 全部在途 start 结束后由 Drop 清理映射，避免 bridge client_id 的条目永久残留。
struct GitPanelWatchOwnerTicketGuard {
    owner: String,
    ticket: GitPanelWatchOwnerTicket,
}

impl GitPanelWatchOwnerTicketGuard {
    fn acquire(owner: &str) -> Self {
        let mut tickets = git_panel_watch_owner_tickets().lock();
        let ticket = match tickets.get(owner) {
            Some(existing) => existing.clone(),
            None => {
                let ticket = std::sync::Arc::new(GitPanelWatchOwnerTicketState {
                    alive: std::sync::atomic::AtomicBool::new(true),
                });
                tickets.insert(owner.to_string(), ticket.clone());
                ticket
            }
        };
        Self {
            owner: owner.to_string(),
            ticket,
        }
    }

    fn is_alive(&self) -> bool {
        git_panel_watch_ticket_alive(&self.ticket)
    }

    fn ticket(&self) -> GitPanelWatchOwnerTicket {
        self.ticket.clone()
    }
}

impl Drop for GitPanelWatchOwnerTicketGuard {
    fn drop(&mut self) {
        let mut tickets = git_panel_watch_owner_tickets().lock();
        let Some(current) = tickets.get(&self.owner) else {
            return;
        };
        // 期间若已释放/重建出新的标记，不能误删新条目；仅剩本凭证与映射两份引用时收尾
        if std::sync::Arc::ptr_eq(current, &self.ticket)
            && std::sync::Arc::strong_count(&self.ticket) <= 2
        {
            tickets.remove(&self.owner);
        }
    }
}

type GitPanelWatchTx = tokio::sync::mpsc::Sender<GitPanelWatchSignals>;

fn git_panel_watch_state_cell(
) -> &'static parking_lot::Mutex<Option<GitPanelWatchState>> {
    GIT_PANEL_WATCH_STATE.get_or_init(|| parking_lot::Mutex::new(None))
}

// ---------- 事件转发与消费 ----------

fn git_panel_watch_forward_events(
    events: Vec<notify_debouncer_mini::DebouncedEvent>,
    filter: &GitPanelIgnoreFilter,
    tx: &GitPanelWatchTx,
) {
    let mut merged = GitPanelWatchSignals::default();
    for event in events {
        let path_str = event.path.to_string_lossy().to_string();
        let signal = git_panel_watch_classify_path(&path_str);
        // 纯工作区路径走 gitignore 过滤；.git 内部路径保留给分类逻辑
        if signal.workdir_changed && !signal.head_changed && !signal.refs_changed
            && filter.is_ignored(&event.path)
        {
            continue;
        }
        merged.merge(signal);
    }
    if !merged.is_empty() {
        tx.try_send(merged).ok();
    }
}

/// 后端报告事件可能已丢失（notify 的 Rescan）：三条信号全置脏并清掉仓库读缓存，
/// 让下一次面板读取走全量刷新，而不是基于可能残缺的增量事件做局部更新。
fn git_panel_watch_forward_rescan(repo_root: &str, tx: &GitPanelWatchTx) {
    runtime_log_info(format!(
        "[系统] 监视器要求重扫 工作区={} 处置=全部置脏",
        repo_root
    ));
    git_executor().invalidate(repo_root);
    tx.try_send(GitPanelWatchSignals {
        workdir_changed: true,
        head_changed: true,
        refs_changed: true,
    })
    .ok();
}

/// debouncer 回调的统一入口：把 0.8 的批次类型拆成「一批具体事件」与「要求重扫」两条路。
fn git_panel_watch_dispatch_batch(
    result: notify_debouncer_mini::DebounceEventResult,
    repo_root: &str,
    filter: &GitPanelIgnoreFilter,
    tx: &GitPanelWatchTx,
) {
    match result {
        Ok(notify_debouncer_mini::DebouncedEventBatch::Events(events)) => {
            git_panel_watch_forward_events(events, filter, tx);
        }
        Ok(notify_debouncer_mini::DebouncedEventBatch::Rescan) => {
            git_panel_watch_forward_rescan(repo_root, tx);
        }
        // DebouncedEventBatch 是 non_exhaustive：未来新增批次语义一律按「要求重扫」保守处理。
        Ok(_) => git_panel_watch_forward_rescan(repo_root, tx),
        Err(err) => {
            runtime_log_warn(format!(
                "[系统] 监视器事件通道异常 工作区={} 原因={}",
                repo_root, err
            ));
        }
    }
}

/// 取当前监听状态里属于指定仓库的订阅会话键。
/// 旧仓库的 consumer 合并等待期间若已切到新仓库，不能套用新仓库的会话键推送旧仓库路径。
fn git_panel_watch_session_keys_for_repo(repo_root: &str) -> Vec<String> {
    let cell = git_panel_watch_state_cell();
    let guard = cell.lock();
    guard
        .as_ref()
        .filter(|state| state.repo_root == repo_root)
        .map(|state| state.subscriptions.distinct_session_keys())
        .unwrap_or_default()
}

async fn git_panel_watch_consumer(
    mut rx: tokio::sync::mpsc::Receiver<GitPanelWatchSignals>,
    repo_root: String,
    app: tauri::AppHandle,
) {
    loop {
        let Some(mut signals) = rx.recv().await else {
            break;
        };
        // 合并窗口：短暂等待后排空队列，把连续触发折叠为一轮刷新
        tokio::time::sleep(std::time::Duration::from_millis(GIT_PANEL_WATCH_MERGE_WINDOW_MS)).await;
        while let Ok(extra) = rx.try_recv() {
            signals.merge(extra);
        }
        if signals.head_changed || signals.refs_changed {
            let fingerprint = git_panel_watch_compute_refs_fingerprint(&repo_root);
            let mut last = GIT_PANEL_LAST_REFS_FINGERPRINT.lock();
            if *last == fingerprint {
                // 引用未真变：是 .git 内部噪音（index/index.lock/logs 等），丢弃不推送
                signals.head_changed = false;
                signals.refs_changed = false;
            } else {
                *last = fingerprint;
            }
        }
        if signals.is_empty() {
            continue;
        }
        // 事件 = 缓存可能过期信号：清掉该仓库读缓存（TTL 2s），否则前端收到事件后
        // loadStatus 会命中旧缓存，自动刷新失效
        git_executor().invalidate(&repo_root);
        runtime_log_debug(format!(
            "[系统] 推送变化信号 工作区={} 工作目录={} 提交={} 引用={}",
            repo_root, signals.workdir_changed, signals.head_changed, signals.refs_changed
        ));
        // 去重后的非空订阅会话键：每个键推一次（单会话仍是一条，同键双窗不重复），
        // 不同窗口看同一仓库的不同会话时各收到属于自己的那条事件。
        // 只取属于本 consumer 仓库的订阅：旧仓库残留事件不能套用新仓库的会话键。
        let session_keys = git_panel_watch_session_keys_for_repo(&repo_root);
        if session_keys.is_empty() {
            // 没有会话登记订阅（已被 stop 掉）：不再广播，避免影响其他会话的状态
            continue;
        }
        // 广播范围记录：原生事件覆盖全部窗口，桥接客户端逐个列举，排障时据此判断
        // 「后端发了」与「某个消费者没收到」之间的断点。
        let client_ids = ide_context_chat_client_ids();
        for session_key in session_keys {
            let payload = GitPanelWatchEventPayload {
                workspace_path: repo_root.clone(),
                session_key: session_key.clone(),
                workdir_changed: signals.workdir_changed,
                head_changed: signals.head_changed,
                refs_changed: signals.refs_changed,
            };
            runtime_log_debug(format!(
                "[系统] 广播变化信号 工作区={} 会话={} 原生事件={} 桥接客户端={}",
                repo_root,
                payload.session_key,
                GIT_PANEL_WATCH_EVENT,
                client_ids.len()
            ));
            // 对话页内嵌阅读器与独立阅读窗共用这份订阅
            window_event_routing::emit_to_audience(&app, GIT_PANEL_WATCH_EVENT, payload.clone());
            // Web/VS Code 客户端经 WS bridge 收不到 Tauri 原生事件，必须主动广播
            // notification（method 与前端 onTransportNotification 的 canonical 名一致）。
            ide_chat_broadcast_notification(
                "gitPanel.watchChanged",
                serde_json::to_value(payload).unwrap_or(serde_json::Value::Null),
            );
        }
    }
}

/// 解析仓库的实际 git 目录：普通仓库 `.git` 是目录直接返回；
/// worktree/submodule 的 `.git` 是 gitdir 文件（内容形如 `gitdir: <target>`），
/// 解析目标并按仓库根解析相对路径；解析失败返回 None。
fn git_panel_watch_resolve_git_dir(repo_root: &std::path::Path) -> Option<std::path::PathBuf> {
    let dot_git = repo_root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let text = std::fs::read_to_string(&dot_git).ok()?;
    let target = text.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix("gitdir:").map(str::trim)
    })?;
    // 路径含空格时 git 会用双引号包裹目标（C 风格转义，复杂场景暂不展开）
    let target = target
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(target);
    let target_path = std::path::PathBuf::from(target);
    if target_path.is_absolute() {
        Some(target_path)
    } else {
        Some(repo_root.join(target_path))
    }
}

/// refs 指纹：HEAD + packed-refs + refs/** 的 (相对路径, 大小, mtime 纳秒) 哈希。
/// 直接读文件元数据而非 git 命令，避开读缓存导致的旧值误判。
/// git 目录经 gitdir 解析（兼容 worktree/submodule 的 `.git` 文件形态）。
fn git_panel_watch_compute_refs_fingerprint(repo_root: &str) -> u64 {
    use std::hash::Hasher;

    fn entry_text(git_dir: &std::path::Path, file: &std::path::Path) -> Option<String> {
        let metadata = std::fs::metadata(file).ok()?;
        let modified = metadata.modified().ok()?;
        let nanos = modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let relative = file.strip_prefix(git_dir).ok()?.to_string_lossy().replace('\\', "/");
        Some(format!("{relative}|{}|{nanos}", metadata.len()))
    }

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut entries: Vec<String> = Vec::new();
    let Some(git_dir) = git_panel_watch_resolve_git_dir(std::path::Path::new(repo_root)) else {
        // git 目录不可解析（如 .git 文件损坏）：指纹退化为 0，等同无历史可比较
        return 0;
    };
    for name in ["HEAD", "packed-refs"] {
        let file = git_dir.join(name);
        if file.is_file() {
            if let Some(text) = entry_text(&git_dir, &file) {
                entries.push(text);
            }
        }
    }
    for entry in walkdir::WalkDir::new(git_dir.join("refs"))
        .max_depth(8)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() {
            if let Some(text) = entry_text(&git_dir, entry.path()) {
                entries.push(text);
            }
        }
    }
    entries.sort();
    for text in &entries {
        hasher.write(text.as_bytes());
    }
    hasher.finish()
}

// ---------- watcher 构建 ----------

fn git_panel_watch_try_native(
    repo_root: &std::path::Path,
    filter: std::sync::Arc<GitPanelIgnoreFilter>,
    tx: GitPanelWatchTx,
) -> Result<notify_debouncer_mini::Debouncer<notify::RecommendedWatcher>, String> {
    let mut debouncer = notify_debouncer_mini::new_debouncer(
        std::time::Duration::from_millis(GIT_PANEL_WATCH_DEBOUNCE_MS),
        {
            let repo_root_text = repo_root.to_string_lossy().to_string();
            let filter = std::sync::Arc::clone(&filter);
            let tx = tx.clone();
            move |result: notify_debouncer_mini::DebounceEventResult| {
                git_panel_watch_dispatch_batch(result, &repo_root_text, &filter, &tx);
            }
        },
    )
    .map_err(|err| format!("创建原生监视器失败:{err}"))?;
    debouncer
        .watcher()
        .watch(repo_root, notify::RecursiveMode::Recursive)
        .map_err(|err| format!("注册递归监听失败:{err}"))?;
    Ok(debouncer)
}

fn git_panel_watch_try_poll(
    repo_root: &std::path::Path,
    filter: std::sync::Arc<GitPanelIgnoreFilter>,
    tx: GitPanelWatchTx,
) -> Result<notify_debouncer_mini::Debouncer<notify::PollWatcher>, String> {
    let config = notify_debouncer_mini::Config::default()
        .with_timeout(std::time::Duration::from_millis(GIT_PANEL_WATCH_DEBOUNCE_MS))
        .with_notify_config(
            notify::Config::default()
                .with_poll_interval(std::time::Duration::from_millis(GIT_PANEL_WATCH_POLL_INTERVAL_MS)),
        );
    let mut debouncer = notify_debouncer_mini::new_debouncer_opt::<_, notify::PollWatcher>(
        config,
        {
            let repo_root_text = repo_root.to_string_lossy().to_string();
            let filter = std::sync::Arc::clone(&filter);
            let tx = tx.clone();
            move |result: notify_debouncer_mini::DebounceEventResult| {
                git_panel_watch_dispatch_batch(result, &repo_root_text, &filter, &tx);
            }
        },
    )
    .map_err(|err| format!("创建轮询监视器失败:{err}"))?;
    debouncer
        .watcher()
        .watch(repo_root, notify::RecursiveMode::Recursive)
        .map_err(|err| format!("注册轮询监听失败:{err}"))?;
    Ok(debouncer)
}

// ---------- 启停与命令 ----------

/// watcher 持柄的 drop 会停监视线程，可能阻塞；统一拿到状态锁外交给后台线程销毁。
fn git_panel_watch_dispose_handle(handle: GitPanelWatcherHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        drop(handle);
    });
}

/// start_internal 最终提交时的发起资格：
/// - Owner：普通 start，校验发起归属的在途凭证仍存活；
/// - DegradedRecovery：降级恢复重建，复核状态仍是同一仓库、仍降级、无存活 handle 且仍有订阅者。
enum GitPanelWatchStartValidity {
    Owner(GitPanelWatchOwnerTicket),
    DegradedRecovery,
}

/// 在同一个状态 cell 锁内完成资格复核、取当下订阅表与写入新 watcher，返回是否提交成功。
/// 创建 watcher 期间可能发生 release_owner（同步回调不拿 OP_LOCK）：会摘掉其他归属的订阅、
/// 甚至回收整个状态；因此不能拿创建前的订阅快照回写，必须取锁内当下的订阅。
/// 资格失效时新 handle 在锁外销毁，绝不覆盖现有状态。
fn git_panel_watch_commit_start(
    repo_root: &str,
    handle: GitPanelWatcherHandle,
    validity: &GitPanelWatchStartValidity,
) -> bool {
    let cell = git_panel_watch_state_cell();
    let mut guard = cell.lock();
    let allowed_subscriptions: Option<GitPanelWatchSubscriptions> = match validity {
        GitPanelWatchStartValidity::Owner(ticket) => {
            if git_panel_watch_ticket_alive(ticket) {
                // 同仓库保留锁内当下订阅（已被释放的归属不会回来）；切仓库则旧归属跟不过来
                Some(match guard.as_ref() {
                    Some(state) if state.repo_root == repo_root => state.subscriptions.clone(),
                    Some(_) | None => GitPanelWatchSubscriptions::default(),
                })
            } else {
                None
            }
        }
        GitPanelWatchStartValidity::DegradedRecovery => match guard.as_ref() {
            Some(state)
                if state.repo_root == repo_root
                    && state.degraded
                    && state.handle.is_none()
                    && !state.subscriptions.is_empty() =>
            {
                Some(state.subscriptions.clone())
            }
            _ => None,
        },
    };
    let Some(subscriptions) = allowed_subscriptions else {
        drop(guard);
        git_panel_watch_dispose_handle(handle);
        return false;
    };
    let previous_handle = guard.take().and_then(|state| state.handle);
    *guard = Some(GitPanelWatchState {
        repo_root: repo_root.to_string(),
        handle: Some(handle),
        degraded: false,
        subscriptions,
    });
    *GIT_PANEL_LAST_REFS_FINGERPRINT.lock() = 0;
    drop(guard);
    if let Some(previous_handle) = previous_handle {
        git_panel_watch_dispose_handle(previous_handle);
    }
    true
}

async fn git_panel_watch_start_internal(
    app: tauri::AppHandle,
    repo_root: String,
    validity: GitPanelWatchStartValidity,
) -> Result<(), String> {
    let cell = git_panel_watch_state_cell();
    {
        let guard = cell.lock();
        if let Some(existing) = guard.as_ref() {
            if existing.repo_root == repo_root && existing.handle.is_some() && !existing.degraded {
                return Ok(());
            }
        }
    }

    let filter = std::sync::Arc::new(GitPanelIgnoreFilter::load(std::path::Path::new(&repo_root)));
    let (tx, rx) = tokio::sync::mpsc::channel::<GitPanelWatchSignals>(64);
    let root_path = std::path::PathBuf::from(&repo_root);

    let handle = match git_panel_watch_try_native(&root_path, filter.clone(), tx.clone()) {
        Ok(handle) => {
            runtime_log_info(format!(
                "[系统] 开始监听仓库（原生 watcher，防抖 {}ms）工作区={repo_root}",
                GIT_PANEL_WATCH_DEBOUNCE_MS
            ));
            GitPanelWatcherHandle {
                mode: "原生",
                inner: Box::new(handle),
            }
        }
        Err(native_error) => {
            runtime_log_warn(format!(
                "[系统] 原生 watcher 失败({native_error})，回退轮询模式（间隔 {}ms）",
                GIT_PANEL_WATCH_POLL_INTERVAL_MS
            ));
            let handle = git_panel_watch_try_poll(&root_path, filter, tx.clone())?;
            GitPanelWatcherHandle {
                mode: "轮询",
                inner: Box::new(handle),
            }
        }
    };

    let consumer_repo = repo_root.clone();
    tokio::spawn(async move {
        git_panel_watch_consumer(rx, consumer_repo, app).await;
    });

    if !git_panel_watch_commit_start(&repo_root, handle, &validity) {
        runtime_log_debug(format!(
            "[系统] 跳过 任务=提交仓库监听 原因=发起资格已失效 工作区={repo_root}"
        ));
    }
    Ok(())
}

/// 页面刷新 / 窗口销毁 / 桥接断开时按归属清理订阅：旧文档已不能再发 stop，
/// 不清掉会让订阅表只增不减，最后一个窗口关掉后 watcher 也停不下来。
/// 只做内存标记与状态清理，不等待磁盘/异步锁，可在同步回调里直接调用；
/// 唯一可能阻塞的 watcher drop 会 take 出来交给锁外后台线程。
fn git_panel_watch_release_owner(owner: &str) {
    let owner = owner.trim();
    if owner.is_empty() {
        return;
    }
    let cell = git_panel_watch_state_cell();
    let mut guard = cell.lock();
    // 先同步吊销该归属的在途 start 凭证：正在等待 resolve_root 或重建的旧 start
    // 最终提交时校验存活标记会放弃登记，不会把刚清理的订阅复活。
    git_panel_watch_invalidate_owner_ticket(owner);
    let Some(state) = guard.as_mut() else {
        return;
    };
    if !state.subscriptions.remove_owner(owner) {
        return;
    }
    let repo_root = state.repo_root.clone();
    let remaining = state.subscriptions.len();
    let active_key = state.active_session_key();
    let mut disposed_handle: Option<GitPanelWatcherHandle> = None;
    if remaining == 0 {
        // 不能在状态锁内 drop watcher（停监视线程可能阻塞主线程回调）
        disposed_handle = guard.take().and_then(|state| state.handle);
        runtime_log_info(format!(
            "[系统] 停止监听仓库（订阅归属已释放）归属={owner} 工作区={repo_root}"
        ));
    } else {
        runtime_log_debug(format!(
            "[系统] 订阅归属释放 归属={owner} 剩余订阅={remaining} 当前会话={active_key} 工作区={repo_root}"
        ));
    }
    drop(guard);
    if let Some(handle) = disposed_handle {
        git_panel_watch_dispose_handle(handle);
    }
}

fn git_panel_watch_release_window(window_label: &str) {
    let label = window_label.trim();
    if label.is_empty() {
        return;
    }
    git_panel_watch_release_owner(&format!("window:{label}"));
}

async fn git_panel_watch_start_for_owner(
    app: tauri::AppHandle,
    input: GitPanelWorkspaceInput,
    session_key: String,
    owner: &str,
    token: String,
) -> Result<(), String> {
    let owner = owner.trim().to_string();
    let session_key = session_key.trim().to_string();
    let token = token.trim().to_string();
    // 在途凭证必须在等待操作锁之前取：等待锁期间发生的释放也要吊销本次 start
    let owner_ticket = GitPanelWatchOwnerTicketGuard::acquire(&owner);
    // resolve_root 有 await：同批 start/stop 串行执行，避免并发覆盖订阅表
    let _op_guard = GIT_PANEL_WATCH_OP_LOCK.lock().await;
    let repo_root = git_panel_resolve_root(&input.workspace_path).await?;
    if !owner_ticket.is_alive() {
        runtime_log_debug(format!(
            "[系统] 跳过 任务=仓库监听订阅登记 原因=归属在探测仓库期间已释放 归属={owner} 工作区={repo_root}"
        ));
        return Ok(());
    }
    let cell = git_panel_watch_state_cell();
    // 同仓库且监听正常：按归属覆盖登记（同一归属重复 start 不累加订阅数），不重建 watcher
    {
        let mut guard = cell.lock();
        if let Some(state) = guard.as_mut() {
            if state.repo_root == repo_root && state.handle.is_some() && !state.degraded {
                // 与 release_owner 同锁互斥：拿到状态锁后复查凭证，释放已发生则不再登记
                if !owner_ticket.is_alive() {
                    runtime_log_debug(format!(
                        "[系统] 跳过 任务=仓库监听订阅登记 原因=归属已释放 归属={owner} 工作区={repo_root}"
                    ));
                    return Ok(());
                }
                let previous_key = state.active_session_key();
                state.subscriptions.upsert(&owner, &token, &session_key);
                let current_key = state.active_session_key();
                if previous_key != current_key {
                    runtime_log_debug(format!(
                        "[系统] 订阅会话接管 工作区={repo_root} 原会话={previous_key} 新会话={current_key}"
                    ));
                }
                runtime_log_debug(format!(
                    "[系统] 同仓库订阅登记 归属={owner} 订阅数={} 当前会话={current_key} 工作区={repo_root}",
                    state.subscriptions.len()
                ));
                return Ok(());
            }
        }
    }
    git_panel_watch_start_internal(
        app,
        repo_root.clone(),
        GitPanelWatchStartValidity::Owner(owner_ticket.ticket()),
    )
    .await?;
    // 重建（降级恢复）或切仓库后的登记：
    // - 切仓库：提交时订阅表已按当下状态重置，只剩本次登记；
    // - 降级恢复：提交时保留了锁内当下订阅，本次按归属覆盖或追加。
    let mut guard = cell.lock();
    if !owner_ticket.is_alive() {
        // 重建期间归属被释放：旧订阅不能复活；清掉可能带出来的旧归属登记，
        // 没有任何订阅者时一并回收监听，避免留下无主 watcher。
        let mut clear_state = false;
        if let Some(state) = guard.as_mut() {
            if state.repo_root == repo_root {
                state.subscriptions.remove_owner(&owner);
                clear_state = state.subscriptions.is_empty();
            }
        }
        let disposed_handle = if clear_state {
            guard.take().and_then(|state| state.handle)
        } else {
            None
        };
        drop(guard);
        if let Some(handle) = disposed_handle {
            git_panel_watch_dispose_handle(handle);
        }
        runtime_log_debug(format!(
            "[系统] 跳过 任务=仓库监听订阅登记 原因=重建期间归属已释放 归属={owner} 工作区={repo_root} 已回收监听={clear_state}"
        ));
        return Ok(());
    }
    if let Some(state) = guard.as_mut() {
        if state.repo_root == repo_root {
            state.subscriptions.upsert(&owner, &token, &session_key);
            runtime_log_debug(format!(
                "[系统] 订阅登记 归属={owner} 订阅数={} 当前会话={} 工作区={repo_root}",
                state.subscriptions.len(),
                state.active_session_key()
            ));
        }
    }
    Ok(())
}

async fn git_panel_watch_stop_for_owner(
    input: GitPanelWorkspaceInput,
    session_key: String,
    owner: &str,
    token: String,
) -> Result<(), String> {
    let _op_guard = GIT_PANEL_WATCH_OP_LOCK.lock().await;
    // 解析失败（仓库已不存在等）时静默返回：没有可停的监听对象
    let Ok(repo_root) = git_panel_resolve_root(&input.workspace_path).await else {
        return Ok(());
    };
    let session_key = session_key.trim().to_string();
    let owner = owner.trim().to_string();
    let token = token.trim().to_string();
    let cell = git_panel_watch_state_cell();
    let mut guard = cell.lock();
    let Some(state) = guard.as_mut() else {
        return Ok(());
    };
    if state.repo_root != repo_root {
        // 仓库不匹配：不是本实例的监听，保护其他并存实例的全局监听状态
        return Ok(());
    }
    if !state.subscriptions.remove(&owner, &token, &session_key) {
        // 旧 stop（令牌/会话已对不上）或归属不存在：不摘别人的订阅
        return Ok(());
    }
    let remaining = state.subscriptions.len();
    let active_key = state.active_session_key();
    let mut disposed_handle: Option<GitPanelWatcherHandle> = None;
    if remaining == 0 {
        disposed_handle = guard.take().and_then(|state| state.handle);
        runtime_log_info(format!(
            "[系统] 停止监听仓库（最后一个订阅退出）工作区={repo_root}"
        ));
    } else {
        runtime_log_debug(format!(
            "[系统] 订阅退出 归属={owner} 会话={session_key} 剩余订阅={remaining} 当前会话={active_key}，继续监听 工作区={repo_root}"
        ));
    }
    drop(guard);
    if let Some(handle) = disposed_handle {
        git_panel_watch_dispose_handle(handle);
    }
    Ok(())
}

#[tauri::command]
async fn git_panel_watch_start(
    app: tauri::AppHandle,
    window: tauri::Window,
    input: GitPanelWorkspaceInput,
    session_key: String,
    subscription_token: Option<String>,
) -> Result<(), String> {
    let owner = format!("window:{}", window.label().trim());
    git_panel_watch_start_for_owner(
        app,
        input,
        session_key,
        &owner,
        subscription_token.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
async fn git_panel_watch_stop(
    window: tauri::Window,
    input: GitPanelWorkspaceInput,
    session_key: String,
    subscription_token: Option<String>,
) -> Result<(), String> {
    let owner = format!("window:{}", window.label().trim());
    git_panel_watch_stop_for_owner(
        input,
        session_key,
        &owner,
        subscription_token.unwrap_or_default(),
    )
    .await
}

// ---------- 自适应降级状态机 ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GitPanelWatchTimingAction {
    None,
    EnterDegraded,
    ExitDegraded,
}

/// 纯决策函数：耗时超阈值且未降级 → 进入降级；未超阈值且已降级 → 恢复。
/// 边界语义：恰好等于阈值视为正常区间（严格大于才降级）。
fn git_panel_watch_decide_timing_action(
    elapsed_ms: u128,
    degraded: bool,
) -> GitPanelWatchTimingAction {
    if elapsed_ms > GIT_PANEL_WATCH_DEGRADE_MS {
        if degraded {
            GitPanelWatchTimingAction::None
        } else {
            GitPanelWatchTimingAction::EnterDegraded
        }
    } else if degraded {
        GitPanelWatchTimingAction::ExitDegraded
    } else {
        GitPanelWatchTimingAction::None
    }
}

/// git_panel_status 收尾钩子：按本次耗时驱动降级状态机。
/// 仅对当前正在监听的仓库生效；恢复即以同一仓库重启监听（复用 start 的幂等检查）。
async fn git_panel_watch_adapt_after_status(
    repo_root: &str,
    elapsed_ms: u128,
    app: tauri::AppHandle,
) {
    let action = {
        let cell = git_panel_watch_state_cell();
        let guard = cell.lock();
        let Some(state) = guard.as_ref() else {
            return;
        };
        // 只对正在监视的仓库做状态机；其他仓库的 status 调用不干扰当前监听
        if state.repo_root != repo_root {
            return;
        }
        git_panel_watch_decide_timing_action(elapsed_ms, state.degraded)
    };
    match action {
        GitPanelWatchTimingAction::None => {}
        GitPanelWatchTimingAction::EnterDegraded => {
            let cell = git_panel_watch_state_cell();
            let mut guard = cell.lock();
            let mut disposed_handle: Option<GitPanelWatcherHandle> = None;
            if let Some(state) = guard.as_mut() {
                if state.repo_root == repo_root {
                    if let Some(handle) = state.handle.take() {
                        let handle_mode = handle.mode;
                        state.degraded = true;
                        disposed_handle = Some(handle);
                        runtime_log_warn(format!(
                            "[系统] status 耗时 {elapsed_ms}ms 超过阈值 {}ms，暂停自动刷新（大仓库降级，等待下一次快速 status 恢复；原监视模式：{handle_mode}）工作区={repo_root}",
                            GIT_PANEL_WATCH_DEGRADE_MS,
                        ));
                    }
                }
            }
            drop(guard);
            if let Some(handle) = disposed_handle {
                git_panel_watch_dispose_handle(handle);
            }
        }
        GitPanelWatchTimingAction::ExitDegraded => {
            // 与 start/stop 命令共用同一把操作锁：恢复重建期间不允许并发改订阅表
            let _op_guard = GIT_PANEL_WATCH_OP_LOCK.lock().await;
            // 拿锁后复查：等待锁期间可能已切仓库、重新降级、已重建或已回收，
            // 只有仍是同一仓库、仍处于降级且确实没有存活 handle 时才重建，
            // 否则会把切仓库后的新 watcher 覆盖掉。最终提交时 commit_start 会再复核一次。
            {
                let cell = git_panel_watch_state_cell();
                let guard = cell.lock();
                let Some(state) = guard.as_ref() else {
                    return;
                };
                if state.repo_root != repo_root
                    || !state.degraded
                    || state.handle.is_some()
                    || state.subscriptions.is_empty()
                {
                    runtime_log_debug(format!(
                        "[系统] 跳过 任务=降级恢复重建 原因=拿锁后状态已变化 工作区={repo_root} 当前工作区={} 降级={} 已有监听={} 订阅数={}",
                        state.repo_root,
                        state.degraded,
                        state.handle.is_some(),
                        state.subscriptions.len()
                    ));
                    return;
                }
            }
            runtime_log_info(format!(
                "[系统] status 耗时 {elapsed_ms}ms 已回落到阈值 {}ms 内，恢复自动刷新 工作区={repo_root}",
                GIT_PANEL_WATCH_DEGRADE_MS
            ));
            let _ = git_panel_watch_start_internal(
                app,
                repo_root.to_string(),
                GitPanelWatchStartValidity::DegradedRecovery,
            )
            .await;
        }
    }
}

// ---------- 测试 ----------

#[cfg(test)]
mod git_panel_watch_tests {
    use super::*;

    #[test]
    fn classify_git_internal_paths_by_category() {
        let head = git_panel_watch_classify_path("E:/repo/.git/HEAD");
        assert!(head.head_changed && !head.workdir_changed && !head.refs_changed);

        // index 变化等价于暂存区变化（外部 git add/reset 等），仍是工作区信号
        let index = git_panel_watch_classify_path("E:/repo/.git/index");
        assert!(index.workdir_changed && !index.head_changed && !index.refs_changed);

        // index.lock 是 git 写索引的中间文件，不代表工作区改动：归 refs，由指纹去重挡掉
        let index_lock = git_panel_watch_classify_path("E:/repo/.git/index.lock");
        assert!(index_lock.refs_changed && !index_lock.head_changed && !index_lock.workdir_changed);

        let refs = git_panel_watch_classify_path("E:/repo/.git/refs/heads/main");
        assert!(refs.refs_changed && !refs.workdir_changed);

        // logs/COMMIT_EDITMSG 等其他 .git 内部路径保守归 refs
        let logs = git_panel_watch_classify_path("E:/repo/.git/logs/HEAD");
        assert!(logs.refs_changed);

        let commit_editmsg = git_panel_watch_classify_path("E:/repo/.git/COMMIT_EDITMSG");
        assert!(commit_editmsg.refs_changed);

        // Windows 反斜杠同样可分类
        let backslash = git_panel_watch_classify_path("E:\\repo\\.git\\HEAD");
        assert!(backslash.head_changed);
    }

    #[test]
    fn classify_workspace_paths_as_workdir() {
        for path in [
            "E:/repo/src/main.rs",
            "E:/repo/.gitignore",
            "E:/repo/.github/workflows/ci.yml",
            "E:/my.gitrepo/file.txt",
            "E:/repo/sub/.gitconfig-note.txt",
        ] {
            let signal = git_panel_watch_classify_path(path);
            assert!(
                signal.workdir_changed && !signal.head_changed && !signal.refs_changed,
                "{path} 应归类为工作区变化"
            );
        }
    }

    #[test]
    fn classify_skips_git_in_repo_name_and_uses_real_git_dir() {
        // 仓库名含 ".git"（如 dotfiles.git）：应跳过仓库名内的假匹配，
        // 命中真正的 .git 目录后按既有规则分类
        let head = git_panel_watch_classify_path("E:/dotfiles.git/.git/HEAD");
        assert!(head.head_changed && !head.workdir_changed && !head.refs_changed);

        let refs = git_panel_watch_classify_path("E:/dotfiles.git/.git/refs/heads/main");
        assert!(refs.refs_changed && !refs.workdir_changed && !refs.head_changed);

        let index = git_panel_watch_classify_path("E:/dotfiles.git/.git/index");
        assert!(index.workdir_changed && !index.head_changed && !index.refs_changed);

        // 仓库名含 .git 但无真实 git 目录：仍按工作区处理
        let workdir = git_panel_watch_classify_path("E:/dotfiles.git/src/main.rs");
        assert!(workdir.workdir_changed && !workdir.head_changed && !workdir.refs_changed);
    }

    #[test]
    fn resolve_git_dir_follows_gitdir_file_targets() {
        let temp = std::env::temp_dir().join(format!("pai-git-watch-test-{}", std::process::id()));
        let repo = temp.join("repo");
        let real_git = temp.join("real-git");
        std::fs::create_dir_all(&real_git).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        // worktree/submodule 形态：.git 是文件，gitdir 目标为相对路径（基于仓库根解析）
        std::fs::write(repo.join(".git"), "gitdir: ../real-git\n").unwrap();
        let resolved = git_panel_watch_resolve_git_dir(&repo).unwrap();
        assert_eq!(
            std::fs::canonicalize(&resolved).unwrap(),
            std::fs::canonicalize(&real_git).unwrap()
        );
        // 绝对目标同样支持
        std::fs::write(
            repo.join(".git"),
            format!("gitdir: {}\n", real_git.display()),
        )
        .unwrap();
        let resolved_abs = git_panel_watch_resolve_git_dir(&repo).unwrap();
        assert_eq!(resolved_abs, real_git);
        // 普通仓库形态：.git 是目录，直接返回
        let normal = temp.join("normal");
        std::fs::create_dir_all(normal.join(".git")).unwrap();
        let resolved_normal = git_panel_watch_resolve_git_dir(&normal).unwrap();
        assert_eq!(resolved_normal, normal.join(".git"));
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn timing_action_follows_degrade_thresholds() {
        // 正常监听中：慢 → 降级
        assert_eq!(
            git_panel_watch_decide_timing_action(500, false),
            GitPanelWatchTimingAction::EnterDegraded
        );
        // 边界：严格大于阈值才降级
        assert_eq!(
            git_panel_watch_decide_timing_action(201, false),
            GitPanelWatchTimingAction::EnterDegraded
        );
        // 已降级：快 → 恢复；阈值处也视为快速
        assert_eq!(
            git_panel_watch_decide_timing_action(150, true),
            GitPanelWatchTimingAction::ExitDegraded
        );
        assert_eq!(
            git_panel_watch_decide_timing_action(200, true),
            GitPanelWatchTimingAction::ExitDegraded
        );
        // 已降级仍慢：保持现状
        assert_eq!(
            git_panel_watch_decide_timing_action(900, true),
            GitPanelWatchTimingAction::None
        );
        // 正常监听且不慢：不动
        assert_eq!(
            git_panel_watch_decide_timing_action(80, false),
            GitPanelWatchTimingAction::None
        );
    }

    #[test]
    fn ignore_filter_matches_root_gitignore_rules() {
        let base = std::env::temp_dir().join(format!(
            "pai-git-watch-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join("src")).expect("创建测试目录结构");
        std::fs::create_dir_all(repo.join("target/debug")).expect("创建测试目录结构");
        std::fs::create_dir_all(repo.join("node_modules/pkg")).expect("创建测试目录结构");
        std::fs::write(repo.join(".gitignore"), "target/\n*.log\n!keep.log\nnode_modules\n")
            .expect("写入测试 .gitignore");

        let filter = GitPanelIgnoreFilter::load(&repo);
        let ignored_paths = [
            "target/debug/a.o",
            "build.log",
            "sub/dir/deep.log",
            "node_modules/pkg/index.js",
            "node_modules",
        ];
        for relative in ignored_paths {
            assert!(
                filter.is_ignored(&repo.join(relative)),
                "{relative} 应被忽略规则命中"
            );
        }
        let kept_paths = ["src/main.rs", "keep.log", ".gitignore"];
        for relative in kept_paths {
            assert!(
                !filter.is_ignored(&repo.join(relative)),
                "{relative} 不应被忽略"
            );
        }
        // 仓库外路径一律不过滤
        assert!(!filter.is_ignored(&base.join("outside/file.txt")));

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn subscriptions_dedupe_repeated_start_from_same_window() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "token-1", "conv-a");
        subs.upsert("window:chat", "token-2", "conv-a");
        subs.upsert("window:chat", "token-3", "conv-a");
        // 同一窗口同仓库刷新（重复 start）只覆盖登记，订阅数保持 1，不再 1→2→3
        assert_eq!(subs.len(), 1);
        assert_eq!(subs.active_session_key(), "conv-a");
        assert!(subs.remove("window:chat", "token-3", "conv-a"));
        assert!(subs.is_empty());
    }

    #[test]
    fn subscriptions_keep_other_window_alive_when_one_stops() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "chat-1", "conv-a");
        subs.upsert("window:file-reader", "reader-1", "conv-a");
        assert_eq!(subs.len(), 2);
        assert!(subs.remove("window:chat", "chat-1", "conv-a"));
        assert_eq!(subs.len(), 1);
        // 另一个窗口仍在：会话键不因先退出的窗口被清掉
        assert_eq!(subs.active_session_key(), "conv-a");
        assert!(subs.remove("window:file-reader", "reader-1", "conv-a"));
        assert!(subs.is_empty());
    }

    #[test]
    fn subscriptions_ignore_stale_stop_with_old_token_or_session() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "old-token", "conv-old");
        // 同一归属切换会话/刷新：新 start 换新令牌并覆盖登记
        subs.upsert("window:chat", "new-token", "conv-new");
        assert_eq!(subs.len(), 1);
        // 旧令牌的迟到 stop 不摘新订阅
        assert!(!subs.remove("window:chat", "old-token", "conv-old"));
        assert_eq!(subs.len(), 1);
        // 无令牌客户端按会话键兜底：旧会话的迟到 stop 同样不生效
        assert!(!subs.remove("window:chat", "", "conv-old"));
        assert_eq!(subs.active_session_key(), "conv-new");
        // 本人带当前令牌的 stop 才生效
        assert!(subs.remove("window:chat", "new-token", "conv-new"));
        assert!(subs.is_empty());

        // 带令牌的旧 stop 不能摘掉不带令牌的新登记（即使会话键相同）
        let mut legacy = GitPanelWatchSubscriptions::default();
        legacy.upsert("window:chat", "", "conv-new");
        assert!(!legacy.remove("window:chat", "old-token", "conv-new"));
        assert_eq!(legacy.len(), 1);
    }

    #[test]
    fn subscriptions_release_window_cleans_refresh_entries_without_touching_others() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "chat-1", "conv-a");
        subs.upsert("window:file-reader", "reader-1", "conv-b");
        // 刷新/销毁按归属清理，不影响另一个窗口
        assert!(subs.remove_owner("window:chat"));
        assert_eq!(subs.len(), 1);
        assert_eq!(subs.active_session_key(), "conv-b");
        // 重复清理与旧 stop 都是无操作
        assert!(!subs.remove_owner("window:chat"));
        assert!(!subs.remove("window:chat", "chat-1", "conv-a"));
    }

    #[test]
    fn subscriptions_active_session_key_skips_empty_keys() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "chat-1", "conv-a");
        subs.upsert("window:file-reader", "reader-1", "");
        assert_eq!(subs.active_session_key(), "conv-a");
        assert!(subs.remove("window:chat", "chat-1", "conv-a"));
        assert_eq!(subs.active_session_key(), "");
    }

    #[test]
    fn distinct_session_keys_delivers_each_session_once() {
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "chat-1", "conv-a");
        subs.upsert("window:file-reader", "reader-1", "conv-b");
        subs.upsert("bridge:client-2", "bridge-2", "conv-b");
        subs.upsert("bridge:client-3", "bridge-3", "");
        // 同仓库两个不同会话各推一次；同会话（含桥接）去重；空会话键跳过
        assert_eq!(
            subs.distinct_session_keys(),
            vec!["conv-b".to_string(), "conv-a".to_string()]
        );
        // 单会话订阅仍只推一次
        let mut single = GitPanelWatchSubscriptions::default();
        single.upsert("window:chat", "chat-1", "conv-a");
        assert_eq!(single.distinct_session_keys(), vec!["conv-a".to_string()]);
    }

    static GIT_PANEL_WATCH_TEST_STATE_LOCK: parking_lot::Mutex<()> =
        parking_lot::Mutex::new(());

    fn git_panel_watch_test_fake_handle() -> GitPanelWatcherHandle {
        GitPanelWatcherHandle {
            mode: "测试",
            inner: Box::new(()),
        }
    }

    fn git_panel_watch_test_set_state(
        repo_root: &str,
        degraded: bool,
        subscriptions: GitPanelWatchSubscriptions,
    ) {
        *git_panel_watch_state_cell().lock() = Some(GitPanelWatchState {
            repo_root: repo_root.to_string(),
            handle: None,
            degraded,
            subscriptions,
        });
    }

    fn git_panel_watch_test_take_state() -> Option<GitPanelWatchState> {
        git_panel_watch_state_cell().lock().take()
    }

    #[test]
    fn owner_ticket_cleans_bridge_entry_and_release_invalidates() {
        let _test_guard = GIT_PANEL_WATCH_TEST_STATE_LOCK.lock();
        let owner = format!("bridge:ticket-test-{}", std::process::id());
        let guard1 = GitPanelWatchOwnerTicketGuard::acquire(&owner);
        let guard2 = GitPanelWatchOwnerTicketGuard::acquire(&owner);
        assert!(guard1.is_alive());
        assert!(git_panel_watch_owner_tickets().lock().contains_key(&owner));
        // 仍有在途 start 持有时映射条目保留
        drop(guard1);
        assert!(git_panel_watch_owner_tickets().lock().contains_key(&owner));
        // 最后一个在途 start 结束：映射条目被清掉，bridge client_id 不永久积累
        drop(guard2);
        assert!(!git_panel_watch_owner_tickets().lock().contains_key(&owner));

        let in_flight = GitPanelWatchOwnerTicketGuard::acquire(&owner);
        git_panel_watch_release_owner(&owner);
        // 释放立即吊销在途凭证并移除映射
        assert!(!in_flight.is_alive());
        assert!(!git_panel_watch_owner_tickets().lock().contains_key(&owner));
    }

    #[test]
    fn commit_start_owner_keeps_current_subscriptions_only() {
        let _test_guard = GIT_PANEL_WATCH_TEST_STATE_LOCK.lock();
        let repo = "repo-commit-owner-test";
        let owner = format!("window:commit-owner-{}", std::process::id());
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:other", "other-1", "conv-other");
        git_panel_watch_test_set_state(repo, true, subs);

        let ticket = GitPanelWatchOwnerTicketGuard::acquire(&owner);
        // 模拟 watcher 创建期间另一个归属释放，状态被整体回收
        git_panel_watch_release_owner("window:other");
        assert!(git_panel_watch_state_cell().lock().is_none());

        // 发起归属仍有效：提交成功，但订阅表取锁内当下（空），不复活已释放的 window:other
        let committed = git_panel_watch_commit_start(
            repo,
            git_panel_watch_test_fake_handle(),
            &GitPanelWatchStartValidity::Owner(ticket.ticket()),
        );
        assert!(committed);
        {
            let guard = git_panel_watch_state_cell().lock();
            let state = guard.as_ref().expect("应提交新状态");
            assert_eq!(state.repo_root, repo);
            assert!(!state.degraded);
            assert!(state.handle.is_some());
            assert!(state.subscriptions.is_empty(), "不能复活创建期间已释放的归属");
        }
        assert!(git_panel_watch_session_keys_for_repo(repo).is_empty());
        drop(ticket);
        drop(git_panel_watch_test_take_state());
    }

    #[test]
    fn commit_start_rejects_invalidated_ticket_without_touching_other_repo() {
        let _test_guard = GIT_PANEL_WATCH_TEST_STATE_LOCK.lock();
        let other_repo = "repo-keep-other";
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:keep", "keep-1", "conv-keep");
        git_panel_watch_test_set_state(other_repo, false, subs);

        let owner = format!("bridge:commit-invalid-{}", std::process::id());
        let ticket = GitPanelWatchOwnerTicketGuard::acquire(&owner);
        // 在途期间归属被释放
        git_panel_watch_release_owner(&owner);
        let committed = git_panel_watch_commit_start(
            "repo-new",
            git_panel_watch_test_fake_handle(),
            &GitPanelWatchStartValidity::Owner(ticket.ticket()),
        );
        assert!(!committed);
        {
            let guard = git_panel_watch_state_cell().lock();
            let state = guard.as_ref().expect("其他仓库状态不能被覆盖");
            assert_eq!(state.repo_root, other_repo);
            assert_eq!(state.subscriptions.active_session_key(), "conv-keep");
        }
        drop(ticket);
        drop(git_panel_watch_test_take_state());
    }

    #[test]
    fn commit_start_degraded_recovery_requires_live_state_and_current_subs() {
        let _test_guard = GIT_PANEL_WATCH_TEST_STATE_LOCK.lock();
        let repo = "repo-degraded-commit";
        // 1) 重建期间最后一个订阅者释放、状态回收：恢复提交被拒绝，不复活状态
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:other", "other-1", "conv-other");
        git_panel_watch_test_set_state(repo, true, subs);
        // 模拟 watcher 创建期间最后一个订阅者释放，状态被整体回收
        git_panel_watch_release_owner("window:other");
        assert!(git_panel_watch_state_cell().lock().is_none());
        let ticket = git_panel_watch_commit_start(
            repo,
            git_panel_watch_test_fake_handle(),
            &GitPanelWatchStartValidity::DegradedRecovery,
        );
        assert!(!ticket);
        assert!(git_panel_watch_state_cell().lock().is_none());

        // 2) 重建期间只释放部分归属：提交保留锁内当下订阅，不复活被释放的那个
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:keep", "keep-1", "conv-keep");
        subs.upsert("window:gone", "gone-1", "conv-gone");
        git_panel_watch_test_set_state(repo, true, subs);
        git_panel_watch_release_owner("window:gone");
        let committed = git_panel_watch_commit_start(
            repo,
            git_panel_watch_test_fake_handle(),
            &GitPanelWatchStartValidity::DegradedRecovery,
        );
        assert!(committed);
        {
            let guard = git_panel_watch_state_cell().lock();
            let state = guard.as_ref().expect("降级恢复应提交");
            assert!(!state.degraded);
            assert!(state.handle.is_some());
            assert_eq!(state.subscriptions.len(), 1);
            assert_eq!(state.subscriptions.active_session_key(), "conv-keep");
        }
        drop(git_panel_watch_test_take_state());
    }

    #[test]
    fn session_keys_for_repo_ignore_state_of_other_repo() {
        let _test_guard = GIT_PANEL_WATCH_TEST_STATE_LOCK.lock();
        let mut subs = GitPanelWatchSubscriptions::default();
        subs.upsert("window:chat", "chat-1", "conv-new-repo");
        git_panel_watch_test_set_state("repo-new", false, subs);
        // 旧仓库 consumer 取会话键：状态已属于新仓库，返回空，避免套用新仓库会话键
        assert!(git_panel_watch_session_keys_for_repo("repo-old").is_empty());
        assert_eq!(
            git_panel_watch_session_keys_for_repo("repo-new"),
            vec!["conv-new-repo".to_string()]
        );
        drop(git_panel_watch_test_take_state());
    }
}
