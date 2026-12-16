fn normalize_terminal_tool_session_id(session_id: &str) -> String {
    let trimmed = session_id.trim();
    if trimmed.is_empty() {
        "default-session".to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_shell_workspace_level_text(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        SHELL_WORKSPACE_LEVEL_SYSTEM => SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
        SHELL_WORKSPACE_LEVEL_MAIN => SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
        SHELL_WORKSPACE_LEVEL_SECONDARY => SHELL_WORKSPACE_LEVEL_SECONDARY.to_string(),
        _ => String::new(),
    }
}

fn shell_workspace_default_access_for_level(level: &str) -> String {
    match level {
        SHELL_WORKSPACE_LEVEL_SYSTEM => SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        _ => SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
    }
}

fn shell_workspace_level_rank(level: &str) -> i32 {
    match level {
        SHELL_WORKSPACE_LEVEL_SYSTEM => 0,
        SHELL_WORKSPACE_LEVEL_MAIN => 1,
        _ => 2,
    }
}

fn shell_workspace_display_name_fallback(path: &Path) -> String {
    path.file_name()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

fn shell_workspace_display_name_from_input_or_path(raw_name: &str, path: &Path) -> String {
    let normalized_name = raw_name.trim();
    if !normalized_name.is_empty() {
        return normalized_name.to_string();
    }
    shell_workspace_display_name_fallback(path)
}

fn shell_workspace_resolve_path_candidate(
    state: &AppState,
    workspace: &ShellWorkspaceConfig,
) -> Option<PathBuf> {
    let normalized = normalize_terminal_path_input_for_current_platform(workspace.path.trim());
    if normalized.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(&normalized);
    if candidate.is_absolute() {
        Some(candidate)
    } else {
        Some(state.llm_workspace_path.join(candidate))
    }
}

fn configured_system_workspace_root_from_shell_workspaces(
    shell_workspaces: &[ShellWorkspaceConfig],
    state: &AppState,
) -> PathBuf {
    for workspace in shell_workspaces {
        if normalize_shell_workspace_level_text(&workspace.level) != SHELL_WORKSPACE_LEVEL_SYSTEM {
            continue;
        }
        if let Some(path) = shell_workspace_resolve_path_candidate(state, workspace) {
            return path;
        }
    }
    state.llm_workspace_path.clone()
}

fn terminal_workspace_path_from_conversation(
    state: &AppState,
    conversation: &Conversation,
) -> Option<PathBuf> {
    let raw = conversation
        .shell_workspace_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let path = PathBuf::from(raw);
    let canonical = match path.canonicalize() {
        Ok(value) if value.is_dir() => value,
        _ => return None,
    };
    let target_key = normalize_terminal_path_for_compare(&canonical);
    let workspaces = terminal_allowed_workspaces_for_conversation_canonical(state, Some(conversation)).ok()?;
    for workspace in workspaces {
        if normalize_terminal_path_for_compare(&workspace.path) == target_key {
            return Some(canonical);
        }
    }
    None
}

fn terminal_session_conversation_id(session_id: &str) -> Option<String> {
    let normalized = normalize_terminal_tool_session_id(session_id);
    delegate_session_conversation_id(&normalized)
}

/// 取会话元数据（工作区、Shell 模式、远程标记等），**不读消息正文**。
///
/// 这里曾经有一个整读版（连带 `chat_store_read_all_messages`），被 exec 前置的
/// 路径/写目标循环反复调用，单次工具调用就能扇出十几次全量读取——真机上一条命令
/// 起来之前花了 22.2 秒，就是这个。现在全库只保留这一条读法：工作区与权限判定只需要
/// 元数据，需要正文的场合请显式走会话服务的对应接口，别在这里加回整读。
fn terminal_session_conversation_meta(state: &AppState, session_id: &str) -> Result<Option<Conversation>, String> {
    let Some(conversation_id) = terminal_session_conversation_id(session_id) else {
        return Ok(None);
    };
    if let Some(conversation) = delegate_runtime_thread_conversation_get_any(state, &conversation_id)? {
        return Ok(Some(conversation));
    }
    Ok(conversation_service_v2()
        .get_conversation_metadata_record(state, &conversation_id)
        .ok())
}

fn normalize_terminal_timeout_ms(timeout_ms: Option<u64>) -> u64 {
    let value = timeout_ms.unwrap_or(TERMINAL_DEFAULT_TIMEOUT_MS);
    value.max(1)
}

fn normalize_terminal_path_for_compare(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        let text = path.to_string_lossy().to_string();
        if let Some(stripped) = text.strip_prefix("\\\\?\\") {
            return stripped.to_ascii_lowercase();
        }
        return text.to_ascii_lowercase();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let text = path
            .canonicalize()
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_string();
        #[cfg(target_os = "macos")]
        {
            for (canonical_prefix, user_prefix) in [
                ("/private/var", "/var"),
                ("/private/tmp", "/tmp"),
                ("/private/etc", "/etc"),
            ] {
                if text == canonical_prefix {
                    return user_prefix.to_string();
                }
                if let Some(suffix) = text.strip_prefix(&format!("{canonical_prefix}/")) {
                    return format!("{user_prefix}/{suffix}");
                }
            }
        }
        text
    }
}

fn path_is_within(base: &Path, target: &Path) -> bool {
    let base_norm = normalize_terminal_path_for_compare(base);
    let target_norm = normalize_terminal_path_for_compare(target);
    let separator = std::path::MAIN_SEPARATOR.to_string();
    let base_prefix = if base_norm.ends_with(&separator) {
        base_norm.clone()
    } else {
        format!("{base_norm}{separator}")
    };
    target_norm == base_norm
        || target_norm.strip_prefix(&base_prefix).is_some()
}

fn resolve_terminal_path(base_dir: &Path, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Path is empty.".to_string());
    }
    let normalized = normalize_terminal_path_input_for_current_platform(trimmed);
    if normalized.is_empty() {
        return Err("Path is empty.".to_string());
    }
    let raw_path = PathBuf::from(&normalized);
    let joined = if raw_path.is_absolute() {
        raw_path
    } else {
        base_dir.join(raw_path)
    };

    let canonical = joined
        .canonicalize()
        .map_err(|_| format!("Path does not exist: {}", joined.to_string_lossy()))?;
    if !canonical.is_dir() {
        return Err(format!(
            "Path is not a directory: {}",
            canonical.to_string_lossy()
        ));
    }
    Ok(canonical)
}

fn configured_workspace_root_from_config(config: &AppConfig, state: &AppState) -> PathBuf {
    configured_system_workspace_root_from_shell_workspaces(&config.shell_workspaces, state)
}

fn configured_workspace_root_path(state: &AppState) -> Result<PathBuf, String> {
    let mut config = state_read_config_cached(state)?;
    normalize_app_config(&mut config);
    let _ = ensure_default_shell_workspace_in_config(&mut config, state);
    Ok(configured_workspace_root_from_config(&config, state))
}

fn configured_workspace_root_canonical(state: &AppState) -> Result<PathBuf, String> {
    let root = configured_workspace_root_path(state)?;
    root.canonicalize()
        .map_err(|err| format!("Resolve configured workspace failed: {err}"))
}

fn ensure_workspace_root_ready(root: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(root)
        .map_err(|err| format!("Create workspace root failed ({}): {err}", root.display()))?;
    root.canonicalize()
        .map_err(|err| format!("Resolve workspace root failed ({}): {err}", root.display()))
}

fn terminal_workspace_canonical(state: &AppState) -> Result<PathBuf, String> {
    configured_workspace_root_canonical(state)
}

#[derive(Debug, Clone)]
struct TerminalWorkspaceResolved {
    id: String,
    name: String,
    level: String,
    access: String,
    built_in: bool,
    path: PathBuf,
}

fn terminal_conversation_shell_autonomous_mode(conversation: Option<&Conversation>) -> bool {
    conversation
        .map(|value| value.shell_autonomous_mode)
        .unwrap_or(false)
}

fn terminal_autonomous_workspace_for_target(target: &Path) -> TerminalWorkspaceResolved {
    let normalized = terminal_normalize_for_access_check(target);
    let path = if normalized.is_file() {
        normalized
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| normalized.clone())
    } else {
        normalized
    };
    TerminalWorkspaceResolved {
        id: "conversation-autonomous".to_string(),
        name: "给予本会话最大权限".to_string(),
        level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: false,
        path,
    }
}

fn terminal_paths_match(left: &Path, right: &Path) -> bool {
    if let (Ok(left_canonical), Ok(right_canonical)) = (left.canonicalize(), right.canonicalize()) {
        return normalize_terminal_path_for_compare(&left_canonical)
            == normalize_terminal_path_for_compare(&right_canonical);
    }
    normalize_terminal_path_for_compare(left) == normalize_terminal_path_for_compare(right)
}

fn legacy_default_shell_workspace_path() -> Option<PathBuf> {
    ProjectDirs::from("ai", "easycall", "easy-call-ai").map(|dirs| {
        dirs.config_dir()
            .parent()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| dirs.config_dir().to_path_buf())
            .join("llm-workspace")
    })
}

fn ensure_default_shell_workspace_in_config(config: &mut AppConfig, state: &AppState) -> bool {
    let original_snapshot = serde_json::to_string(&config.shell_workspaces).unwrap_or_default();
    let default_path = terminal_path_for_user(&state.llm_workspace_path);
    let default_path_buf = PathBuf::from(&default_path);
    let legacy_default_path = legacy_default_shell_workspace_path();
    let mut prepared = Vec::<(ShellWorkspaceConfig, PathBuf)>::new();
    for raw in std::mem::take(&mut config.shell_workspaces) {
        let Some(candidate) = shell_workspace_resolve_path_candidate(state, &raw) else {
            continue;
        };
        let normalized_path = terminal_path_for_user(&candidate);

        let mut workspace = raw.clone();
        workspace.path = normalized_path;
        workspace.id = workspace.id.trim().to_string();
        workspace.name = workspace.name.trim().to_string();
        prepared.push((workspace, candidate));
    }

    let explicit_system_index = prepared.iter().position(|(workspace, _)| {
        normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_SYSTEM
    });
    let recovery_system_index = explicit_system_index.and_then(|system_idx| {
        let (system_workspace, system_candidate) = &prepared[system_idx];
        let system_matches_default = terminal_paths_match(system_candidate, &default_path_buf)
            || legacy_default_path
                .as_deref()
                .map(|path| terminal_paths_match(system_candidate, path))
                .unwrap_or(false);
        if !system_workspace.built_in || !system_matches_default {
            return None;
        }
        prepared.iter().enumerate().find_map(|(idx, (workspace, _))| {
            if idx == system_idx {
                return None;
            }
            if workspace.name.trim().is_empty() {
                return None;
            }
            Some(idx)
        })
    });
    let selected_system_index = recovery_system_index
        .or(explicit_system_index)
        .or_else(|| prepared.iter().position(|_| true));

    let mut system = selected_system_index
        .and_then(|idx| prepared.into_iter().nth(idx))
        .map(|(mut workspace, candidate)| {
            if workspace.built_in
                && legacy_default_path
                    .as_deref()
                    .map(|legacy_path| terminal_paths_match(&candidate, legacy_path))
                    .unwrap_or(false)
                && !terminal_paths_match(&candidate, &default_path_buf)
            {
                workspace.path = default_path.clone();
                runtime_log_info(format!(
                    "[系统] 助理空间路径已更新: '{}' -> '{}'",
                    candidate.display(),
                    workspace.path
                ));
            }
            if workspace.name.is_empty() {
                workspace.name = shell_workspace_display_name_fallback(&candidate);
            }
            workspace
        })
        .unwrap_or_else(|| ShellWorkspaceConfig {
        id: "system-workspace".to_string(),
        name: shell_workspace_display_name_fallback(&state.llm_workspace_path),
        path: default_path.clone(),
        level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: true,
    });
    if system.id.trim().is_empty() {
        system.id = "system-workspace".to_string();
    }
    system.level = SHELL_WORKSPACE_LEVEL_SYSTEM.to_string();
    if normalize_shell_workspace_access_text(&system.access).is_empty() {
        system.access = SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string();
    }
    system.built_in = true;
    if system.name.trim().is_empty() {
        system.name = shell_workspace_display_name_fallback(
            &shell_workspace_resolve_path_candidate(state, &system)
                .unwrap_or_else(|| state.llm_workspace_path.clone()),
        );
    }
    system.path = terminal_path_for_user(
        &shell_workspace_resolve_path_candidate(state, &system)
            .unwrap_or_else(|| state.llm_workspace_path.clone()),
    );
    config.shell_workspaces = vec![system];
    let current_snapshot = serde_json::to_string(&config.shell_workspaces).unwrap_or_default();
    original_snapshot != current_snapshot
}

fn assistant_workspace_as_conversation_main_workspace(
    state: &AppState,
    config: &AppConfig,
) -> ShellWorkspaceConfig {
    let system_workspace = config.shell_workspaces.iter().find(|workspace| {
        normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_SYSTEM
    });
    let candidate = system_workspace
        .and_then(|workspace| shell_workspace_resolve_path_candidate(state, workspace))
        .unwrap_or_else(|| state.llm_workspace_path.clone());
    let name = system_workspace
        .map(|workspace| workspace.name.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| shell_workspace_display_name_fallback(&candidate));
    ShellWorkspaceConfig {
        id: "assistant-main-workspace".to_string(),
        name,
        path: terminal_path_for_user(&candidate),
        level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: false,
    }
}

fn normalize_conversation_shell_workspaces(
    state: &AppState,
    raw_entries: &[ShellWorkspaceConfig],
) -> Vec<ShellWorkspaceConfig> {
    let mut prepared = Vec::<(ShellWorkspaceConfig, PathBuf, String)>::new();
    for raw in raw_entries {
        let Some(candidate) = shell_workspace_resolve_path_candidate(state, raw) else {
            continue;
        };
        let normalized_path = terminal_path_for_user(&candidate);
        let path_key = normalize_terminal_path_for_compare(&PathBuf::from(&normalized_path));
        let mut workspace = raw.clone();
        workspace.path = normalized_path;
        workspace.id = workspace.id.trim().to_string();
        workspace.name = shell_workspace_display_name_from_input_or_path(&workspace.name, &candidate);
        workspace.level = if normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_MAIN {
            SHELL_WORKSPACE_LEVEL_MAIN.to_string()
        } else {
            SHELL_WORKSPACE_LEVEL_SECONDARY.to_string()
        };
        let access = normalize_shell_workspace_access_text(&workspace.access);
        workspace.access = if access.is_empty() {
            shell_workspace_default_access_for_level(&workspace.level)
        } else {
            access
        };
        workspace.built_in = false;
        prepared.push((workspace, candidate, path_key));
    }

    let mut rebuilt = Vec::<ShellWorkspaceConfig>::new();
    let mut seen_paths = std::collections::HashSet::<String>::new();
    for (mut workspace, candidate, path_key) in prepared {
        if !seen_paths.insert(path_key) {
            continue;
        }
        workspace.name = shell_workspace_display_name_from_input_or_path(&workspace.name, &candidate);
        rebuilt.push(workspace);
    }
    if !rebuilt.is_empty()
        && !rebuilt
            .iter()
            .any(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_MAIN)
    {
        if let Some(first) = rebuilt.first_mut() {
            first.level = SHELL_WORKSPACE_LEVEL_MAIN.to_string();
            first.access = SHELL_WORKSPACE_ACCESS_APPROVAL.to_string();
        }
    }
    rebuilt.sort_by(|left, right| {
        shell_workspace_level_rank(&left.level)
            .cmp(&shell_workspace_level_rank(&right.level))
            .then_with(|| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()))
    });
    rebuilt
}

#[derive(Debug, Clone)]
struct TerminalConfigAllowedWorkspacesCacheEntry {
    signature: String,
    workspaces: Vec<TerminalWorkspaceResolved>,
}

fn terminal_config_allowed_workspaces_cache(
) -> &'static std::sync::Mutex<
    std::collections::HashMap<String, TerminalConfigAllowedWorkspacesCacheEntry>,
> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<String, TerminalConfigAllowedWorkspacesCacheEntry>,
        >,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn terminal_config_allowed_workspaces_cache_scope_key(state: &AppState) -> String {
    normalize_terminal_path_for_compare(&state.config_path)
}

fn clear_terminal_config_allowed_workspaces_cache_for_state(state: &AppState) {
    let scope_key = terminal_config_allowed_workspaces_cache_scope_key(state);
    let mut cache = terminal_workspace_cache_lock_recover(
        "terminal_config_allowed_workspaces",
        terminal_config_allowed_workspaces_cache(),
    );
    cache.remove(&scope_key);
}

fn terminal_shell_workspaces_cache_signature(
    state: &AppState,
    shell_workspaces: &[ShellWorkspaceConfig],
) -> String {
    let mut parts = vec![format!(
        "llm_workspace={}",
        normalize_terminal_path_for_compare(&state.llm_workspace_path)
    )];
    for workspace in shell_workspaces {
        parts.push(format!(
            "id={}|name={}|level={}|access={}|path={}|built_in={}",
            workspace.id.trim(),
            workspace.name.trim(),
            workspace.level.trim(),
            workspace.access.trim(),
            workspace.path.trim(),
            workspace.built_in
        ));
    }
    parts.join("||")
}

fn terminal_workspace_cache_lock_recover<'a, T>(
    label: &str,
    mutex: &'a std::sync::Mutex<T>,
) -> std::sync::MutexGuard<'a, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(err) => {
            runtime_log_info(format!(
                "[系统] 警告: {} 锁已 poison，继续恢复使用 错误={}",
                label, err
            ));
            err.into_inner()
        }
    }
}

fn terminal_config_allowed_workspaces_canonical(
    state: &AppState,
) -> Result<Vec<TerminalWorkspaceResolved>, String> {
    let mut config = state_read_config_cached(state)?;
    normalize_app_config(&mut config);
    let _ = ensure_default_shell_workspace_in_config(&mut config, state);
    let cache_scope_key = terminal_config_allowed_workspaces_cache_scope_key(state);
    let cache_signature = terminal_shell_workspaces_cache_signature(state, &config.shell_workspaces);
    {
        let cache = terminal_workspace_cache_lock_recover(
            "terminal_config_allowed_workspaces",
            terminal_config_allowed_workspaces_cache(),
        );
        if let Some(entry) = cache.get(&cache_scope_key) {
            if entry.signature == cache_signature {
                return Ok(entry.workspaces.clone());
            }
        }
    }
    let mut out = Vec::<TerminalWorkspaceResolved>::new();
    let mut seen_paths = std::collections::HashSet::<String>::new();
    for raw in &config.shell_workspaces {
        let path = raw.path.trim();
        if path.is_empty() {
            continue;
        }
        let canonical = match PathBuf::from(path).canonicalize() {
            Ok(v) if v.is_dir() => v,
            _ => continue,
        };
        let key = normalize_terminal_path_for_compare(&canonical);
        if !seen_paths.insert(key.clone()) {
            continue;
        }
        let mut name = raw.name.trim().to_string();
        if name.is_empty() {
            name = shell_workspace_display_name_fallback(&canonical);
        }
        out.push(TerminalWorkspaceResolved {
            id: if raw.id.trim().is_empty() {
                format!("config-{}", key)
            } else {
                raw.id.trim().to_string()
            },
            name,
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
            path: canonical,
        });
    }
    if out.is_empty() {
        let fallback_path = terminal_workspace_canonical(state)?;
        out.push(TerminalWorkspaceResolved {
            id: "system-workspace".to_string(),
            name: shell_workspace_display_name_fallback(&fallback_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
            path: fallback_path,
        });
    }
    out.sort_by(|left, right| {
        shell_workspace_level_rank(&left.level)
            .cmp(&shell_workspace_level_rank(&right.level))
            .then_with(|| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()))
    });
    {
        let mut cache = terminal_workspace_cache_lock_recover(
            "terminal_config_allowed_workspaces",
            terminal_config_allowed_workspaces_cache(),
        );
        cache.insert(
            cache_scope_key,
            TerminalConfigAllowedWorkspacesCacheEntry {
                signature: cache_signature,
                workspaces: out.clone(),
            },
        );
    }
    Ok(out)
}

/// 沿 parent/root 会话链判定远程归属、取最近远程祖先的工作区。
///
/// 只读会话元数据，绝不打开 `state.sqlite` 查联系人：`Contact.shell_workspaces`
/// 是待迁移的历史字段，`Conversation.shell_workspaces` 才是唯一执行依据。
/// 委托 / 追问 / 秘书等派生子会话的 `conversation_kind` 不是 `remote_im_contact`，
/// 只能靠这条链找回远程归属；漏判会让它们落进本地分支拿到助理空间。
///
/// `root_conversation_id` 在联系人会话上存的是联系人身份键（不是会话 id），
/// 解析不到就跳过继续上溯；环与异常深度由 visited + 上限兜住。
fn terminal_remote_workspace_scope(
    state: &AppState,
    conversation: &Conversation,
) -> (bool, Vec<ShellWorkspaceConfig>) {
    let own_is_remote =
        conversation.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT;
    if own_is_remote {
        return (true, Vec::new());
    }
    const MAX_ANCESTOR_NODES: usize = 16;
    let mut is_remote = false;
    let mut inherited = Vec::<ShellWorkspaceConfig>::new();
    let mut visited = std::collections::HashSet::<String>::new();
    let mut pending = std::collections::VecDeque::<String>::new();
    for candidate in [
        conversation.parent_conversation_id.as_deref(),
        conversation.root_conversation_id.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let id = candidate.trim();
        if !id.is_empty() {
            pending.push_back(id.to_string());
        }
    }
    while let Some(ancestor_id) = pending.pop_front() {
        if !visited.insert(ancestor_id.clone()) || visited.len() > MAX_ANCESTOR_NODES {
            continue;
        }
        let Ok(meta) = conversation_service_v2().get_conversation_meta(state, &ancestor_id) else {
            continue;
        };
        if meta.conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT {
            is_remote = true;
            if inherited.is_empty() && !meta.shell_workspaces.is_empty() {
                inherited = meta.shell_workspaces.clone();
            }
        }
        for candidate in [meta.parent_conversation_id.as_deref(), meta.root_conversation_id.as_deref()]
            .into_iter()
            .flatten()
        {
            let id = candidate.trim();
            if !id.is_empty() && !visited.contains(id) {
                pending.push_back(id.to_string());
            }
        }
    }
    (is_remote, inherited)
}

fn terminal_conversation_is_remote_im(state: &AppState, conversation: &Conversation) -> bool {
    terminal_remote_workspace_scope(state, conversation).0
}

/// 助理空间本体：`level = system` 或路径恰为助理空间根目录。助理空间下的隔离子目录
/// （如 `remote-contacts/<id>`）是合法工作区，不算本体。只给路径侧补齐判重使用。
fn terminal_workspace_is_assistant_space(state: &AppState, workspace: &ShellWorkspaceConfig) -> bool {
    if normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_SYSTEM {
        return true;
    }
    let raw_path = workspace.path.trim();
    if raw_path.is_empty() {
        return false;
    }
    let path = PathBuf::from(raw_path);
    let absolute = if path.is_absolute() {
        path
    } else {
        state.llm_workspace_path.join(path)
    };
    let candidate = absolute
        .canonicalize()
        .unwrap_or_else(|_| absolute.clone());
    let root = state
        .llm_workspace_path
        .canonicalize()
        .unwrap_or_else(|_| state.llm_workspace_path.clone());
    candidate == root
}

/// 会话工作区的权限档收敛：远程会话只有只读 / 完全，本地会话只有审批 / 完全。
/// 只降不升——任何情况下都不会把非 `full_access` 提成 `full_access`。
fn terminal_converge_conversation_workspace_access(remote_session: bool, raw: &str) -> String {
    let access = normalize_shell_workspace_access_text(raw);
    if remote_session {
        if access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS {
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string()
        } else {
            SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string()
        }
    } else if access == SHELL_WORKSPACE_ACCESS_READ_ONLY {
        SHELL_WORKSPACE_ACCESS_APPROVAL.to_string()
    } else {
        access
    }
}

fn terminal_allowed_workspaces_for_conversation_canonical(
    state: &AppState,
    conversation: Option<&Conversation>,
) -> Result<Vec<TerminalWorkspaceResolved>, String> {
    let config_workspaces = terminal_config_allowed_workspaces_canonical(state)?;
    let system_workspace = config_workspaces
        .into_iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_SYSTEM)
        .ok_or_else(|| "No assistant space available".to_string())?;

    let (remote_session, inherited_workspaces) = conversation
        .map(|item| terminal_remote_workspace_scope(state, item))
        .unwrap_or((false, Vec::new()));
    let raw_workspaces = conversation
        .map(|item| item.shell_workspaces.as_slice())
        .filter(|items| !items.is_empty())
        .map(<[ShellWorkspaceConfig]>::to_vec)
        .unwrap_or(inherited_workspaces);

    let mut out = Vec::<TerminalWorkspaceResolved>::new();
    let mut seen_paths = std::collections::HashSet::<String>::new();
    // 读取侧只做一件事：远程会话不 push 助理空间本体。会话自带条目一律按普通工作区处理，
    // 迁移已过滤旧数据，这里不做二次判定。
    if !remote_session {
        seen_paths.insert(normalize_terminal_path_for_compare(&system_workspace.path));
        out.push(system_workspace);
    }
    for mut raw in normalize_conversation_shell_workspaces(state, &raw_workspaces) {
        raw.access = terminal_converge_conversation_workspace_access(remote_session, &raw.access);
        let canonical = match PathBuf::from(raw.path.trim()).canonicalize() {
            Ok(value) if value.is_dir() => value,
            _ => {
                runtime_log_warn(format!(
                    "[终端] 工作区 跳过 原因=路径不可用 conversation={} workspace={} path={}",
                    conversation.map(|item| item.id.as_str()).unwrap_or("<none>"),
                    raw.id,
                    raw.path
                ));
                continue;
            }
        };
        let key = normalize_terminal_path_for_compare(&canonical);
        if !seen_paths.insert(key.clone()) {
            continue;
        }
        let mut name = raw.name.trim().to_string();
        if name.is_empty() {
            name = shell_workspace_display_name_fallback(&canonical);
        }
        out.push(TerminalWorkspaceResolved {
            id: if raw.id.trim().is_empty() {
                format!("conversation-{}", key)
            } else {
                raw.id.trim().to_string()
            },
            name,
            level: raw.level.trim().to_string(),
            access: raw.access,
            built_in: false,
            path: canonical,
        });
    }

    out.sort_by(|left, right| {
        shell_workspace_level_rank(&left.level)
            .cmp(&shell_workspace_level_rank(&right.level))
            .then_with(|| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()))
    });
    Ok(out)
}

fn terminal_allowed_workspaces_canonical(
    state: &AppState,
) -> Result<Vec<TerminalWorkspaceResolved>, String> {
    terminal_config_allowed_workspaces_canonical(state)
}

fn terminal_allowed_project_roots_canonical(state: &AppState) -> Result<Vec<PathBuf>, String> {
    let mut roots = Vec::<PathBuf>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for ws in terminal_allowed_workspaces_canonical(state)? {
        let canonical = ws.path;
        let key = normalize_terminal_path_for_compare(&canonical);
        if seen.insert(key) {
            roots.push(canonical);
        }
    }

    Ok(roots)
}

/// 已持有会话快照时的版本。
///
/// 热路径必须用它：一次 exec 会按命令里的路径候选数、写目标数反复做工作区判定，
/// 每次都重取会话等于每次都整读全部消息（真机上单次 exec 前置因此花了 22 秒）。
fn terminal_allowed_project_roots_for_conversation_canonical(
    state: &AppState,
    conversation: Option<&Conversation>,
) -> Result<Vec<PathBuf>, String> {
    let mut roots = Vec::<PathBuf>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for ws in terminal_session_permitted_workspaces(state, conversation)? {
        let canonical = ws.path;
        let key = normalize_terminal_path_for_compare(&canonical);
        if seen.insert(key) {
            roots.push(canonical);
        }
    }
    Ok(roots)
}

fn terminal_system_workspace_resolved(state: &AppState) -> Result<TerminalWorkspaceResolved, String> {
    terminal_config_allowed_workspaces_canonical(state)?
        .into_iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_SYSTEM)
        .ok_or_else(|| "No assistant space available".to_string())
}

fn terminal_default_workspace_resolved(state: &AppState) -> Result<TerminalWorkspaceResolved, String> {
    let workspaces = terminal_allowed_workspaces_canonical(state)?;
    if let Some(workspace) = workspaces
        .iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_MAIN)
    {
        return Ok(workspace.clone());
    }
    workspaces
        .into_iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_SYSTEM)
        .ok_or_else(|| "No default workspace available".to_string())
}

fn terminal_default_workspace_for_conversation_resolved(
    state: &AppState,
    conversation: Option<&Conversation>,
) -> Result<TerminalWorkspaceResolved, String> {
    let workspaces = terminal_allowed_workspaces_for_conversation_canonical(state, conversation)?;
    if let Some(workspace) = workspaces
        .iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_MAIN)
    {
        return Ok(workspace.clone());
    }
    workspaces
        .into_iter()
        .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_SYSTEM)
        .ok_or_else(|| "No default workspace available".to_string())
}

/// 会话私有自动化目录：会话主工作区为「完全权限」时单独补进白名单。
/// 自动化目录位于应用数据目录（`chat/conversations/<id>/automations/`），不在任何
/// 用户工作区内，仅靠工作区包含判定会被拒绝；审批与只读会话不补，仍按原范围限制。
/// 目录尚未创建时也可能命中（写工具会顺带建目录），因此走 `terminal_normalize_for_access_check`
/// 而非要求目录已存在的 canonical 列表。
fn terminal_append_conversation_automation_workspace(
    state: &AppState,
    conversation: &Conversation,
    workspaces: &mut Vec<TerminalWorkspaceResolved>,
) {
    let conversation_id = conversation.id.trim();
    if conversation_id.is_empty() {
        return;
    }
    let automation_dir = terminal_normalize_for_access_check(&automation_dir_for_conversation(
        &state.data_path,
        conversation_id,
    ));
    let already_covered = workspaces.iter().any(|workspace| {
        workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS
            && path_is_within(&workspace.path, &automation_dir)
    });
    if already_covered {
        return;
    }
    workspaces.push(TerminalWorkspaceResolved {
        id: format!("conversation-automations-{conversation_id}"),
        name: "自动化".to_string(),
        level: SHELL_WORKSPACE_LEVEL_SECONDARY.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: false,
        path: automation_dir,
    });
}

/// 本会话的权限白名单：读、写、执行 cwd、补丁目标统一以它为准，判定口径唯一。
/// - 工作树模式且已绑定有效工作树：只放行「主工作区/.pai」资产目录与「绑定的工作树」，
///   两者都继承会话主工作区的访问级别；
/// - 其他情况：会话可见的全部 shell 工作区。
/// - 主工作区为完全权限时，额外放行本会话的私有自动化目录。
fn terminal_session_permitted_workspaces(
    state: &AppState,
    conversation: Option<&Conversation>,
) -> Result<Vec<TerminalWorkspaceResolved>, String> {
    let default_workspace =
        terminal_default_workspace_for_conversation_resolved(state, conversation)?;
    let bound_worktree = conversation.and_then(|value| {
        (normalize_shell_work_mode_text(&value.shell_work_mode) == SHELL_WORK_MODE_WORKTREE)
            .then(|| {
                terminal_conversation_worktree_dir_for_conversation(value, &default_workspace.path)
            })
            .flatten()
    });
    let Some(worktree) = bound_worktree else {
        let mut permitted =
            terminal_allowed_workspaces_for_conversation_canonical(state, conversation)?;
        let full_access = permitted.iter().any(|workspace| {
            workspace.level == SHELL_WORKSPACE_LEVEL_MAIN
                && workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        });
        if full_access {
            if let Some(conversation) = conversation {
                terminal_append_conversation_automation_workspace(
                    state,
                    conversation,
                    &mut permitted,
                );
            }
        }
        return Ok(permitted);
    };
    let access = default_workspace.access.clone();
    let worktree_key = normalize_terminal_path_for_compare(&worktree);
    let worktree_name = worktree
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "worktree".to_string());
    let mut workspaces = vec![
        TerminalWorkspaceResolved {
            id: "session-worktree-assets".to_string(),
            name: ".pai".to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: access.clone(),
            built_in: false,
            path: terminal_normalize_for_access_check(&default_workspace.path.join(".pai")),
        },
        TerminalWorkspaceResolved {
            id: format!("session-worktree-{worktree_key}"),
            name: worktree_name,
            level: SHELL_WORKSPACE_LEVEL_SECONDARY.to_string(),
            access: access.clone(),
            built_in: false,
            path: worktree,
        },
    ];
    if access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS {
        if let Some(conversation) = conversation {
            terminal_append_conversation_automation_workspace(
                state,
                conversation,
                &mut workspaces,
            );
        }
    }
    Ok(workspaces)
}

fn terminal_match_workspace_for_target_in_conversation(
    state: &AppState,
    conversation: Option<&Conversation>,
    target: &Path,
) -> Result<Option<TerminalWorkspaceResolved>, String> {
    if terminal_conversation_shell_autonomous_mode(conversation) {
        return Ok(Some(terminal_autonomous_workspace_for_target(target)));
    }
    let normalized = terminal_normalize_for_access_check(target);
    let mut best_match: Option<TerminalWorkspaceResolved> = None;
    let mut best_len = 0usize;
    for workspace in terminal_session_permitted_workspaces(state, conversation)? {
        if !path_is_within(&workspace.path, &normalized) {
            continue;
        }
        let current_len = normalize_terminal_path_for_compare(&workspace.path).len();
        if current_len >= best_len {
            best_len = current_len;
            best_match = Some(workspace);
        }
    }
    Ok(best_match)
}

fn terminal_match_workspace_for_session_target(
    state: &AppState,
    session_id: &str,
    target: &Path,
) -> Result<Option<TerminalWorkspaceResolved>, String> {
    let conversation = terminal_session_conversation_meta(state, session_id)?;
    terminal_match_workspace_for_target_in_conversation(state, conversation.as_ref(), target)
}

fn terminal_prompt_trusted_roots_block(
    state: &AppState,
    selected_api: &ApiConfig,
    conversation: Option<&Conversation>,
) -> Option<String> {
    // 挂哪些工具由 `enable_tools` 与人格权限决定；供应商/模型侧的 tools 清单已删除
    // （那本是随默认值落盘的副本，改不动实际装配结果），这里只看总开关。
    if !selected_api.enable_tools {
        return None;
    }

    let default_workspace = conversation
        .map(|value| terminal_default_workspace_for_conversation_resolved(state, Some(value)))
        .unwrap_or_else(|| terminal_default_workspace_resolved(state))
        .ok();
    let include_assistant_space = conversation
        .map(|value| {
            value.conversation_kind.trim() != CONVERSATION_KIND_DELEGATE
                && !terminal_conversation_is_remote_im(state, value)
        })
        .unwrap_or(true);
    let assistant_space = if include_assistant_space {
        terminal_system_workspace_resolved(state).ok()
    } else {
        None
    };
    let runtime_shell = terminal_shell_for_state(state);

    let shell_title = match runtime_shell.kind.as_str() {
        "powershell7" => "PowerShell 7",
        "powershell5" => "Windows PowerShell 5.1",
        "git-bash" => "Git Bash",
        "missing-terminal-shell" => "Unavailable",
        other => other,
    };
    let mut lines = Vec::<String>::new();
    lines.push(format!("当前操作系统: {}", std::env::consts::OS));
    lines.push(format!("当前 shell: {}", shell_title));
    if runtime_shell.kind == "powershell5" {
        lines.push("检测到当前仅有 Windows PowerShell 5.1（未安装 Git Bash 与 PowerShell 7），该环境兼容性差，不适合作为自动化执行 shell。请主动帮助用户安装 Git for Windows（自带 Git Bash）：优先执行 winget install --id Git.Git --source winget；若因网络问题无法下载 Git，则尝试安装 PowerShell 7：winget install --id Microsoft.PowerShell --source winget。安装完成后，提示用户重启 PAI 使新 shell 生效。".to_string());
    }
    lines.push("说明: 当前工作目录是用户任务的默认执行目录。".to_string());
    if terminal_conversation_shell_autonomous_mode(conversation) {
        lines.push("当前会话已开启“给予本会话最大权限”：终端与补丁工具可访问任意目录，并跳过目录权限、智能评估与人工审批。".to_string());
    }
    if let Some(default_workspace) = &default_workspace {
        let root = terminal_path_for_user(&default_workspace.path);
        let work_mode = conversation
            .map(|value| normalize_shell_work_mode_text(&value.shell_work_mode))
            .unwrap_or_else(default_shell_work_mode);
        let bound_worktree = if work_mode == SHELL_WORK_MODE_WORKTREE {
            conversation.and_then(|value| {
                conversation_recorded_worktree_path(value, &root)
                    .filter(|path| conversation_worktree_dir_is_valid(path))
                    .map(|path| terminal_path_for_user(&path))
            })
        } else {
            None
        };
        if let Some(worktree) = bound_worktree {
            // 已绑定：shell 实际落点与项目改动都在工作树，开头就说清，
            // 避免模型在「主工作区 vs 工作树」两个路径之间猜。
            lines.push(format!(
                "{}：当前 shell 工作目录（Session Working Directory）。用户为本会话选择了工作树，你在这里工作：读代码、执行命令、修改项目、Git 提交都在这个目录进行。",
                worktree
            ));
            lines.push(format!(
                "{}：主工作区（仓库根）。本会话不要在这里改动或提交项目文件（权限层会拒绝）；「{}/.pai/**」例外，plan、skill 等工作记录仍写在那里。",
                root, root
            ));
            lines.push("工作树是仓库的独立检出，只包含已提交内容；主工作区里未提交的改动不会出现在工作树中。".to_string());
            lines.push("当你已经能一句话说清这条工作线在做什么时，把当前工作树的分支改成一个能表达它的语义名；目录名不要改。改名时机不限，做晚了没有代价。".to_string());
            lines.push("注意不要让 .pai/ 被 Git 追踪。不要自动删除工作树或分支，除非用户明确要求。".to_string());
        } else {
            lines.push(format!(
                "{}：当前工作目录（Session Working Directory）",
                root
            ));
            lines.push("用户希望直接在当前工作目录中工作，请将其作为本次任务的默认读取、修改和命令执行根目录。".to_string());
            // 工作树信息来自会话 meta（保存工作区/切分支时探测写入），
            // 注入时不探测 git，避免慢仓库/网络盘拖慢 prompt 生成。
            let meta_worktree = conversation
                .map(|value| value.shell_worktree_path.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_default();
            if !meta_worktree.is_empty() {
                let meta_branch = conversation
                    .map(|value| value.shell_recorded_branch.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "(detached)".to_string());
                lines.push(format!(
                    "当前会话绑定在 git 工作树「{}」，分支「{}」。",
                    terminal_path_for_user(std::path::Path::new(&meta_worktree)),
                    meta_branch
                ));
            }
        }
        lines.push(".pai/ 是 PAI 的项目级资产目录（通常被 Git 忽略），存放与项目本身无关、不应残留进代码库的资产，请主动按目录职责管理与维护：\n- .pai/skills/：项目专用 Skill\n- .pai/mcp/：项目级 MCP 预留位置\n- .pai/plan/{domain}/：按领域归类的计划文件\n- .pai/report/：审查、调查、验收报告\n- .pai/workflow/：项目固定工作流\n- .pai/reference-projects/：外部参考仓库（独立 Git 状态）\n- .pai/.worktree/：隔离开发工作树\n- .pai/temp/：可丢弃的临时产物".to_string());
    }
    let shell_block = prompt_xml_block("shell workspace", lines.join("\n"));
    let assistant_block = assistant_space.map(|workspace| {
        prompt_xml_block(
            "assistant space",
            format!(
                "说明: 助理空间是 PAI 的配置目录与助理个人长期目录，用于跨项目记忆和个人配置。\n{}：PAI 助理空间（Assistant Space）",
                terminal_path_for_user(&workspace.path)
            ),
        )
    });
    let mut blocks = vec![shell_block];
    if let Some(assistant_block) = assistant_block {
        if !assistant_block.trim().is_empty() {
            blocks.push(assistant_block);
        }
    }
    Some(blocks.join("\n"))
}

fn terminal_default_session_root_canonical(state: &AppState) -> Result<PathBuf, String> {
    Ok(terminal_default_workspace_resolved(state)?.path)
}

/// 本会话的工作树目录：直接读会话字段，存在且是有效工作树才返回。
/// 不再推导 .pai/.worktree/ 下的目录——工作树由用户显式选择。
fn terminal_conversation_worktree_dir_for_conversation(
    conversation: &Conversation,
    root: &Path,
) -> Option<PathBuf> {
    let recorded = conversation_recorded_worktree_path(conversation, &root.to_string_lossy())?;
    if !conversation_worktree_dir_is_valid(&recorded) {
        return None;
    }
    // 统一 canonical 形式：会话字段里的工作树路径可能是正斜杠文本，
    // 若原样返回，会与 canonicalize 后的 cwd / 写入目标在分隔符上不一致，
    // 导致 path_is_within 误判为不在白名单内。
    Some(terminal_normalize_for_access_check(&recorded))
}

/// 终端默认工作目录：工作树模式下指向会话绑定的工作树（已创建时），否则沿用会话主工作区。
/// 只作用于终端默认 cwd；会话根目录、权限判定与相对路径基准仍以主工作区为准。
fn terminal_default_cwd_for_conversation(
    state: &AppState,
    session_id: &str,
    session_root: &Path,
) -> Option<PathBuf> {
    let conversation = terminal_session_conversation_meta(state, session_id).ok().flatten();
    terminal_default_cwd_in_conversation(conversation.as_ref(), session_root)
}

/// 已持有会话快照时的版本，语义与原函数一致。
fn terminal_default_cwd_in_conversation(
    conversation: Option<&Conversation>,
    session_root: &Path,
) -> Option<PathBuf> {
    let conversation = conversation?;
    if normalize_shell_work_mode_text(&conversation.shell_work_mode) != SHELL_WORK_MODE_WORKTREE {
        return None;
    }
    terminal_conversation_worktree_dir_for_conversation(conversation, session_root)
}

/// 会话根目录：始终取会话主工作区（仓库根），作为权限判定与相对路径解析的基准。
fn terminal_session_root_canonical(state: &AppState, session_id: &str) -> Result<PathBuf, String> {
    let conversation = terminal_session_conversation_meta(state, session_id)?;
    terminal_session_root_in_conversation(state, session_id, conversation.as_ref())
}

/// 已持有会话快照时的会话根目录。
fn terminal_session_root_in_conversation(
    state: &AppState,
    session_id: &str,
    conversation: Option<&Conversation>,
) -> Result<PathBuf, String> {
    if let Some(conversation) = conversation {
        return Ok(
            terminal_default_workspace_for_conversation_resolved(state, Some(conversation))?.path,
        );
    }
    let default_root = terminal_default_session_root_canonical(state)?;
    let root_text = {
        let guard = state
            .terminal_session_roots
            .lock()
            .map_err(|_| "Failed to lock terminal session roots".to_string())?;
        guard.get(session_id).cloned()
    };
    let Some(root_text) = root_text else {
        return Ok(default_root);
    };

    let root = PathBuf::from(root_text);
    match root.canonicalize() {
        Ok(path) if path.is_dir() => {
            Ok(path)
        }
        _ => Ok(default_root),
    }
}

/// 已持有会话快照时的 cwd 校验。
fn ensure_terminal_workdir_allowed_in_conversation(
    state: &AppState,
    conversation: Option<&Conversation>,
    cwd: &Path,
) -> Result<(), String> {
    if terminal_match_workspace_for_target_in_conversation(state, conversation, cwd)?.is_some() {
        return Ok(());
    }
    Err(format!(
        "Working directory is outside current shell root: {}. 本会话仅允许在主工作区或已绑定的工作树内执行命令；请改用这些目录，或在会话工作区配置中调整工作树绑定。",
        cwd.to_string_lossy()
    ))
}

fn resolve_terminal_cwd(
    state: &AppState,
    session_id: &str,
    requested_cwd: Option<&str>,
) -> Result<PathBuf, String> {
    let conversation = terminal_session_conversation_meta(state, session_id)?;
    resolve_terminal_cwd_in_conversation(state, session_id, conversation.as_ref(), requested_cwd)
}

/// 已持有会话快照时的 cwd 解析。
fn resolve_terminal_cwd_in_conversation(
    state: &AppState,
    session_id: &str,
    conversation: Option<&Conversation>,
    requested_cwd: Option<&str>,
) -> Result<PathBuf, String> {
    let session_root = terminal_session_root_in_conversation(state, session_id, conversation)?;
    let resolved = match requested_cwd.filter(|raw| !raw.trim().is_empty()) {
        Some(raw) => resolve_terminal_path(&session_root, raw)?,
        // 未显式指定：工作树模式下默认落在本会话工作树目录
        None => terminal_default_cwd_in_conversation(conversation, &session_root)
            .unwrap_or_else(|| session_root.clone()),
    };
    ensure_terminal_workdir_allowed_in_conversation(state, conversation, &resolved)?;
    Ok(resolved)
}

fn terminal_normalize_for_access_check(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }
    let mut missing = Vec::<std::ffi::OsString>::new();
    let mut cursor = path;
    loop {
        if let Ok(canonical) = cursor.canonicalize() {
            return missing.into_iter().rev().fold(canonical, |base, name| base.join(name));
        }
        let Some(name) = cursor.file_name() else { break };
        missing.push(name.to_os_string());
        let Some(parent) = cursor.parent() else { break };
        cursor = parent;
    }
    path.to_path_buf()
}

// ========== Worktree 自动创建（首轮发送时） ==========

/// 读工作树目录里的 .git 指针文件，取出 gitdir 指向的路径（形如 <common>/worktrees/<name>）。
fn read_worktree_gitdir(dot_git_file: &Path) -> Option<PathBuf> {
    let content = std::fs::read_to_string(dot_git_file).ok()?;
    let raw = content
        .lines()
        .find_map(|line| line.trim().strip_prefix("gitdir:"))?
        .trim();
    if raw.is_empty() {
        return None;
    }
    Some(PathBuf::from(raw))
}

/// 取仓库的 git 目录：普通仓库是 {git_root}/.git；仓库根本身是工作树时 .git 是文件，
/// 顺着它指向的 <common>/worktrees/<name> 回到 common 目录。
fn repo_git_dir(git_root: &str) -> Option<PathBuf> {
    let dot_git = PathBuf::from(git_root).join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let gitdir = read_worktree_gitdir(&dot_git)?;
    let worktrees_dir = gitdir.parent()?;
    if worktrees_dir
        .file_name()
        .map(|name| name != "worktrees")
        .unwrap_or(true)
    {
        return None;
    }
    worktrees_dir.parent().map(PathBuf::from)
}

/// 目录是否为当前仓库已注册的工作树：其 gitdir 指回本仓库的 worktrees 目录。
/// 主仓库目录（.git 是目录）不算，它由会话主工作区承担。
fn worktree_belongs_to_repo(git_root: &str, path: &Path) -> bool {
    let Some(target_git_dir) = repo_git_dir(git_root) else {
        return false;
    };
    let Some(gitdir) = read_worktree_gitdir(&path.join(".git")) else {
        return false;
    };
    let Some(worktrees_dir) = gitdir.parent() else {
        return false;
    };
    if worktrees_dir
        .file_name()
        .map(|name| name != "worktrees")
        .unwrap_or(true)
    {
        return false;
    }
    let Some(owner_git_dir) = worktrees_dir.parent() else {
        return false;
    };
    // git 写进 .git 指针文件的是正斜杠路径，而仓库根可能来自反斜杠的 Windows 路径
    let owner = normalize_terminal_path_for_compare(owner_git_dir).replace('\\', "/");
    let target = normalize_terminal_path_for_compare(&target_git_dir).replace('\\', "/");
    owner == target
}

/// 会话记录的工作树路径：目录已存在时必须是当前仓库已注册的工作树（含用户手动建在
/// 约定目录之外的工作树）；目录尚未创建时只接受 {git_root}/.pai/.worktree/ 下的计划路径。
/// 不满足时视为失效（典型：会话中途换过工作区），交由推导流程重新解析并回填。
fn conversation_recorded_worktree_path(
    conversation: &Conversation,
    git_root: &str,
) -> Option<PathBuf> {
    let recorded = conversation.shell_worktree_path.trim();
    if recorded.is_empty() {
        return None;
    }
    let path = PathBuf::from(recorded);

    if path.exists() {
        return if worktree_belongs_to_repo(git_root, &path) {
            Some(path)
        } else {
            None
        };
    }
    let base = PathBuf::from(git_root).join(".pai").join(".worktree");
    if path.starts_with(&base) {
        Some(path)
    } else {
        None
    }
}

/// 目录是否为可用工作树：存在，且带 .git（目录或含 gitdir 的指针文件）。
fn conversation_worktree_dir_is_valid(path: &Path) -> bool {
    path.is_dir()
        && (path.join(".git").exists()
            || std::fs::read_to_string(path.join(".git"))
                .map(|content| content.contains("gitdir:"))
                .unwrap_or(false))
}

#[cfg(test)]
mod terminal_workspace_tests {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    fn build_test_state(llm_workspace_path: PathBuf) -> AppState {
        let terminal_shell = detect_default_terminal_shell();
        AppState {
            app_handle: Arc::new(Mutex::new(None)),
            config_path: llm_workspace_path.join("app_config.json"),
            data_path: llm_workspace_path.join("config_mark"),
            llm_workspace_path,
            shared_http_client: reqwest::Client::new(),
            terminal_shell: terminal_shell.clone(),
            terminal_shell_candidates: vec![terminal_shell],
            conversation_lock: Arc::new(ConversationDomainLock::new()),
            memory_lock: Arc::new(Mutex::new(())),
            cached_config: Arc::new(Mutex::new(None)),
            cached_config_mtime: Arc::new(Mutex::new(None)),
            cached_agents: Arc::new(Mutex::new(None)),
            cached_agents_mtime: Arc::new(Mutex::new(None)),
            cached_chat_index: Arc::new(Mutex::new(None)),
            cached_conversation_metadata: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_conversation_field_metadata_ids: Arc::new(Mutex::new(
                std::collections::HashSet::new(),
            )),
            cached_conversation_mtimes: Arc::new(Mutex::new(std::collections::HashMap::new())),
            cached_app_data: Arc::new(Mutex::new(None)),
            cached_app_data_signature: Arc::new(Mutex::new(None)),
            cached_app_data_dirty: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_pending: Arc::new(Mutex::new(None)),
            conversation_persist_notify: Arc::new(tokio::sync::Notify::new()),
            conversation_persist_started: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            conversation_persist_latest_seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            cached_conversation_dirty_ids: Arc::new(Mutex::new(HashSet::new())),
            cached_deleted_conversation_ids: Arc::new(Mutex::new(HashSet::new())),
            app_data_persist_write_lock: Arc::new(Mutex::new(())),
            last_panic_snapshot: Arc::new(Mutex::new(None)),
            inflight_chat_abort_handles: Arc::new(Mutex::new(HashMap::new())),
            stopped_request_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            chat_stop_notify: Arc::new(tokio::sync::Notify::new()),
            inflight_completed_tool_history: Arc::new(Mutex::new(HashMap::new())),
            terminal_session_roots: Arc::new(Mutex::new(HashMap::new())),
            terminal_live_sessions: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            terminal_background_shell_tasks: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            terminal_pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            schedule_events: Arc::new(Mutex::new(ScheduleEventStore::default())),
            conversation_runtime_slots: Arc::new(Mutex::new(HashMap::new())),
            conversation_processing_claims: Arc::new(Mutex::new(HashSet::new())),
            goal_continue_suppressed_conversation_ids: Arc::new(Mutex::new(HashSet::new())),
            pending_chat_result_senders: Arc::new(Mutex::new(HashMap::new())),
            pending_chat_delta_channels: Arc::new(Mutex::new(HashMap::new())),
            accepted_submit_trace_ids: Arc::new(Mutex::new(std::collections::VecDeque::new())),
            active_chat_view_bindings: Arc::new(Mutex::new(HashMap::new())),
            conversation_list_activity_marks: Arc::new(Mutex::new(HashMap::new())),
            dequeue_lock: Arc::new(Mutex::new(())),
            timer_scheduler_notify: Arc::new(tokio::sync::Notify::new()),
            delegate_runtime_threads: Arc::new(Mutex::new(HashMap::new())),
            delegate_recent_threads: Arc::new(Mutex::new(VecDeque::new())),
            provider_streaming_disabled_keys: Arc::new(Mutex::new(HashMap::new())),
            provider_system_message_user_fallback_keys: Arc::new(Mutex::new(HashSet::new())),
            provider_request_gates: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            remote_im_contact_runtime_states: Arc::new(Mutex::new(HashMap::new())),
            hidden_skill_snapshot_cache: Arc::new(Mutex::new(String::new())),
            conversation_project_skills_cache: Arc::new(Mutex::new(
                std::collections::HashMap::new(),
            )),
            preferred_release_source: Arc::new(Mutex::new(String::new())),
            remote_im_channel_state_write_locks: Arc::new(Mutex::new(HashMap::new())),
            migration_preview_dirs: Arc::new(Mutex::new(HashMap::new())),
            delegate_active_ids: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            backend_ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn build_workspace_test_conversation(conversation_id: &str) -> Conversation {
        let mut conversation = build_conversation_record(
            "api-1",
            DEFAULT_AGENT_ID,
            conversation_id,
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.id = conversation_id.to_string();
        conversation
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn path_is_within_should_allow_descendants_of_drive_root() {
        assert!(path_is_within(
            Path::new(r"D:\"),
            Path::new(r"D:\projects\demo")
        ));
        assert!(path_is_within(Path::new(r"D:\"), Path::new(r"D:\")));
        assert!(!path_is_within(
            Path::new(r"D:\"),
            Path::new(r"E:\projects\demo")
        ));
    }

    #[test]
    fn ensure_default_shell_workspace_preserves_custom_built_in_path() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let custom_workspace_path = temp_root.join("outer-space");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&custom_workspace_path).expect("create custom workspace");
        let state = build_test_state(llm_workspace_path);
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "派蒙的家".to_string(),
            path: custom_workspace_path.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];

        let changed = ensure_default_shell_workspace_in_config(&mut config, &state);

        assert_eq!(config.shell_workspaces.len(), 1);
        assert_eq!(config.shell_workspaces[0].name, "派蒙的家".to_string());
        assert_eq!(
            config.shell_workspaces[0].path,
            terminal_path_for_user(&custom_workspace_path)
        );
        assert!(config.shell_workspaces[0].built_in);
        assert_eq!(config.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_SYSTEM);
        assert_eq!(config.shell_workspaces[0].access, SHELL_WORKSPACE_ACCESS_FULL_ACCESS);
        assert!(!changed);

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn normalize_conversation_shell_workspaces_should_keep_input_label() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let custom_workspace_path = temp_root.join("project-alpha");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&custom_workspace_path).expect("create custom workspace");
        let state = build_test_state(llm_workspace_path);

        let normalized = normalize_conversation_shell_workspaces(
            &state,
            &[ShellWorkspaceConfig {
                id: "workspace-1".to_string(),
                name: "前端乱传的标题".to_string(),
                path: custom_workspace_path.to_string_lossy().to_string(),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                built_in: false,
            }],
        );

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].name, "前端乱传的标题".to_string());

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn data_migration_should_fill_empty_unarchived_conversation_shell_workspaces() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let custom_workspace_path = temp_root.join("custom-root");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&custom_workspace_path).expect("create custom workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "天空岛".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");

        let empty_conversation = build_workspace_test_conversation("conv-empty-workspace");
        write_conversation_shard(&state.data_path, &empty_conversation)
            .expect("write empty conversation");
        let mut custom_conversation = build_workspace_test_conversation("conv-custom-workspace");
        custom_conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "custom-main".to_string(),
            name: "Custom".to_string(),
            path: terminal_path_for_user(&custom_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        write_conversation_shard(&state.data_path, &custom_conversation)
            .expect("write custom conversation");
        let mut archived_conversation = build_workspace_test_conversation("conv-archived-workspace");
        archived_conversation.status = "archived".to_string();
        archived_conversation.archived_at = Some(now_iso());
        write_conversation_shard(&state.data_path, &archived_conversation)
            .expect("write archived conversation");
        state_service_set_message_store_migration_version(
            &state,
            MESSAGE_STORE_MIGRATION_CURRENT_VERSION,
        )
        .expect("mark message store migration complete");

        let changed =
            run_app_data_migrations_with_state(&state, &config);

        assert!(changed);
        let migrated = read_conversation_shard(&state.data_path, "conv-empty-workspace")
            .expect("read migrated conversation");
        assert_eq!(migrated.shell_workspace_path, None);
        assert_eq!(migrated.shell_workspaces.len(), 1);
        assert_eq!(migrated.shell_workspaces[0].name, "天空岛");
        assert_eq!(
            migrated.shell_workspaces[0].path,
            terminal_path_for_user(&llm_workspace_path)
        );
        assert_eq!(
            migrated.shell_workspaces[0].level,
            SHELL_WORKSPACE_LEVEL_MAIN
        );
        assert_eq!(
            migrated.shell_workspaces[0].access,
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        );
        let custom = read_conversation_shard(&state.data_path, "conv-custom-workspace")
            .expect("read custom conversation");
        assert_eq!(
            custom.shell_workspaces[0].path,
            terminal_path_for_user(&custom_workspace_path)
        );
        let archived = read_conversation_shard(&state.data_path, "conv-archived-workspace")
            .expect("read archived conversation");
        assert!(archived.shell_workspaces.is_empty());
        assert_eq!(
            state_service_get_data_migration_version(&state)
                .expect("read migration version"),
            DATA_MIGRATION_CURRENT_VERSION
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn assistant_workspace_label_sync_should_update_unarchived_matching_conversations() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let custom_workspace_path = temp_root.join("custom-root");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&custom_workspace_path).expect("create custom workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let mut previous_config = AppConfig::default();
        previous_config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "旧助理空间".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        let mut next_config = previous_config.clone();
        next_config.shell_workspaces[0].name = "新助理空间".to_string();

        let mut assistant_conversation =
            build_workspace_test_conversation("conv-assistant-workspace");
        assistant_conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "assistant-main".to_string(),
            name: "旧助理空间".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        write_conversation_shard(&state.data_path, &assistant_conversation)
            .expect("write assistant conversation");
        let mut custom_conversation = build_workspace_test_conversation("conv-custom-workspace");
        custom_conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "custom-main".to_string(),
            name: "Custom".to_string(),
            path: terminal_path_for_user(&custom_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        write_conversation_shard(&state.data_path, &custom_conversation)
            .expect("write custom conversation");

        let changed = sync_assistant_workspace_label_for_unarchived_conversations(
            &state,
            &previous_config,
            &next_config,
        )
        .expect("sync assistant labels");

        assert_eq!(changed, 1);
        let assistant = read_conversation_shard(&state.data_path, "conv-assistant-workspace")
            .expect("read assistant conversation");
        assert_eq!(assistant.shell_workspaces[0].name, "新助理空间");
        assert_eq!(
            assistant.shell_workspaces[0].path,
            terminal_path_for_user(&llm_workspace_path)
        );
        assert_eq!(
            assistant.shell_workspaces[0].access,
            SHELL_WORKSPACE_ACCESS_APPROVAL
        );
        let custom = read_conversation_shard(&state.data_path, "conv-custom-workspace")
            .expect("read custom conversation");
        assert_eq!(custom.shell_workspaces[0].name, "Custom");

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn ensure_default_shell_workspace_migrates_legacy_builtin_path_only() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let legacy_workspace_path = legacy_default_shell_workspace_path()
            .expect("legacy default workspace path");
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "派蒙的家".to_string(),
            path: legacy_workspace_path.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];

        let changed = ensure_default_shell_workspace_in_config(&mut config, &state);

        assert_eq!(config.shell_workspaces.len(), 1);
        assert_eq!(config.shell_workspaces[0].name, "派蒙的家".to_string());
        assert_eq!(
            config.shell_workspaces[0].path,
            terminal_path_for_user(&llm_workspace_path)
        );
        assert!(config.shell_workspaces[0].built_in);
        assert!(changed);

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn ensure_default_shell_workspace_prefers_user_workspace_over_auto_injected_default_system() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let user_workspace_path = temp_root.join("demo-home");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&user_workspace_path).expect("create user workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![
            ShellWorkspaceConfig {
                id: "system-workspace".to_string(),
                name: "llm-workspace".to_string(),
                path: terminal_path_for_user(&llm_workspace_path),
                level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
                access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
                built_in: true,
            },
            ShellWorkspaceConfig {
                id: "secondary-workspace-1".to_string(),
                name: "派蒙的家".to_string(),
                path: terminal_path_for_user(&user_workspace_path),
                level: SHELL_WORKSPACE_LEVEL_SECONDARY.to_string(),
                access: SHELL_WORKSPACE_ACCESS_READ_ONLY.to_string(),
                built_in: false,
            },
        ];

        let changed = ensure_default_shell_workspace_in_config(&mut config, &state);

        assert!(changed);
        assert_eq!(config.shell_workspaces.len(), 1);
        assert_eq!(config.shell_workspaces[0].level, SHELL_WORKSPACE_LEVEL_SYSTEM);
        assert_eq!(
            config.shell_workspaces[0].path,
            terminal_path_for_user(&user_workspace_path)
        );
        assert_eq!(config.shell_workspaces[0].name, "派蒙的家".to_string());

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_session_root_prefers_conversation_main_workspace() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let custom_workspace_path = temp_root.join("custom-shell-root");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&custom_workspace_path).expect("create custom workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conv-1".to_string(),
            title: "Conversation".to_string(),
            agent_id: "agent-1".to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: Some(custom_workspace_path.to_string_lossy().to_string()),
            shell_workspaces: vec![ShellWorkspaceConfig {
                id: "main-workspace-1".to_string(),
                name: "项目主目录".to_string(),
                path: terminal_path_for_user(&custom_workspace_path),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                built_in: false,
            }],
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            "agent-1",
            Some("conv-1"),
        ));
        let resolved = terminal_session_root_canonical(&state, &session_id).expect("resolve root");

        assert_eq!(
            normalize_terminal_path_for_compare(&resolved),
            normalize_terminal_path_for_compare(&custom_workspace_path)
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_session_root_should_ignore_stale_workspace_override() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let main_workspace_path = temp_root.join("main-root");
        let stale_locked_path = temp_root.join("stale-root");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&main_workspace_path).expect("create main workspace");
        std::fs::create_dir_all(&stale_locked_path).expect("create stale workspace");
        let state = build_test_state(llm_workspace_path.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut data = AppData::default();
        data.conversations.push(Conversation {
            short_id: None,
            questions: Vec::new(),
            question_next_number: 0,
            issues: Vec::new(),
            issue_next_number: 0,
            loaded_mcp_tools: Vec::new(),
            id: "conv-1".to_string(),
            title: "Conversation".to_string(),
            agent_id: "agent-1".to_string(),
            bound_conversation_id: None,
            parent_conversation_id: None,
            child_conversation_ids: Vec::new(),
            fork_message_cursor: None,
            unread_count: 0,
            conversation_kind: CONVERSATION_KIND_CHAT.to_string(),
            root_conversation_id: None,
            delegate_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
            last_user_at: None,
            last_assistant_at: None,
            status: "active".to_string(),
            user_profile_snapshot: String::new(),
            shell_workspace_path: Some(stale_locked_path.to_string_lossy().to_string()),
            shell_workspaces: vec![ShellWorkspaceConfig {
                id: "main-workspace-1".to_string(),
                name: "项目主目录".to_string(),
                path: terminal_path_for_user(&main_workspace_path),
                level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
                access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
                built_in: false,
            }],
            shell_autonomous_mode: false,
            shell_work_mode: default_shell_work_mode(),
            shell_work_branch: String::new(),
            shell_worktree_path: String::new(),
            shell_recorded_branch: String::new(),
            archived_at: None,
            messages: Vec::new(),
            fast_request_turns: Vec::new(),
            current_todos: Vec::new(),
            memory_recall_table: Vec::new(),
            preferred_api_config_id: None,
            auto_push_remote_contact_id: None,
            active_goal: None, team: TeamState::default(), last_error: None,
            cumulative_usage: ConversationCumulativeUsage::default(),
            external_agent: None,
            is_draft: false,
        });
        state_write_app_data_cached(&state, &data).expect("write app data");

        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            "agent-1",
            Some("conv-1"),
        ));
        let resolved = terminal_session_root_canonical(&state, &session_id).expect("resolve root");

        assert_eq!(
            normalize_terminal_path_for_compare(&resolved),
            normalize_terminal_path_for_compare(&main_workspace_path)
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_session_conversation_id_should_parse_remote_reply_delegate_session() {
        let session_id =
            "agent-a::conversation-sub::remote_reply_delegate:delegate-a".to_string();

        let conversation_id = terminal_session_conversation_id(&session_id);

        assert_eq!(conversation_id.as_deref(), Some("conversation-sub"));
    }

    #[test]
    fn terminal_match_workspace_should_grant_any_path_when_conversation_autonomous() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let outside_path = temp_root.join("outside-root").join("write-target.txt");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(outside_path.parent().expect("outside parent")).expect("create outside root");
        let state = build_test_state(llm_workspace_path.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut conversation = build_conversation_record(
            "api-1",
            "agent-1",
            "Conversation",
            CONVERSATION_KIND_CHAT,
            None,
            None,
        );
        conversation.shell_autonomous_mode = true;

        let workspace = terminal_match_workspace_for_target_in_conversation(
            &state,
            Some(&conversation),
            &outside_path,
        )
        .expect("match workspace")
        .expect("autonomous workspace");

        assert_eq!(workspace.access, SHELL_WORKSPACE_ACCESS_FULL_ACCESS);
        assert_eq!(workspace.name, "给予本会话最大权限");

        let _ = std::fs::remove_dir_all(temp_root);
    }

    fn build_automation_test_conversation(
        conversation_id: &str,
        project_path: &Path,
        access: &str,
    ) -> Conversation {
        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "main-workspace-1".to_string(),
            name: "项目主目录".to_string(),
            path: terminal_path_for_user(project_path),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: access.to_string(),
            built_in: false,
        }];
        conversation
    }

    #[test]
    fn conversation_automation_dir_should_be_writable_only_in_full_access() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-automation-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let project_path = temp_root.join("project");
        let app_data_root = temp_root.join("app-data");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&project_path).expect("create project");
        std::fs::create_dir_all(&app_data_root).expect("create app data");
        let mut state = build_test_state(llm_workspace_path.clone());
        state.data_path = app_data_root.join("config_mark");
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");

        let conversation_id = "conv-automation";
        let automation_file = automation_dir_for_conversation(&state.data_path, conversation_id)
            .join("automations.json");
        for (access, expect_allowed) in [
            (SHELL_WORKSPACE_ACCESS_FULL_ACCESS, true),
            (SHELL_WORKSPACE_ACCESS_APPROVAL, false),
            (SHELL_WORKSPACE_ACCESS_READ_ONLY, false),
        ] {
            let conversation =
                build_automation_test_conversation(conversation_id, &project_path, access);
            let matched = terminal_match_workspace_for_target_in_conversation(
                &state,
                Some(&conversation),
                &automation_file,
            )
            .expect("match workspace");
            assert_eq!(
                matched.is_some(),
                expect_allowed,
                "自动化目录放行必须只在完全权限下生效 access={access}"
            );
            if expect_allowed {
                assert_eq!(
                    matched.map(|workspace| workspace.access),
                    Some(SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string())
                );
            }
        }

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn conversation_automation_dir_should_remain_blocked_for_other_conversation() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-automation-scope-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let project_path = temp_root.join("project");
        let app_data_root = temp_root.join("app-data");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&project_path).expect("create project");
        std::fs::create_dir_all(&app_data_root).expect("create app data");
        let mut state = build_test_state(llm_workspace_path.clone());
        state.data_path = app_data_root.join("config_mark");
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let conversation = build_automation_test_conversation(
            "conv-own",
            &project_path,
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
        );
        let other_automation_file =
            automation_dir_for_conversation(&state.data_path, "conv-other")
                .join("automations.json");
        let matched = terminal_match_workspace_for_target_in_conversation(
            &state,
            Some(&conversation),
            &other_automation_file,
        )
        .expect("match workspace");
        assert!(
            matched.is_none(),
            "完全权限只放行本会话自己的自动化目录，不能顺带放行其他会话"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn conversation_automation_dir_should_be_writable_in_worktree_full_access() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-automation-worktree-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let project_path = temp_root.join("project");
        let worktree_path = temp_root.join("worktree");
        let app_data_root = temp_root.join("app-data");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&project_path).expect("create project");
        std::fs::create_dir_all(&worktree_path).expect("create worktree");
        std::fs::create_dir_all(&app_data_root).expect("create app data");
        std::fs::write(worktree_path.join(".git"), "gitdir: ../.git/worktrees/demo\n")
            .expect("write worktree git file");
        let mut state = build_test_state(llm_workspace_path.clone());
        state.data_path = app_data_root.join("config_mark");
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut conversation = build_automation_test_conversation(
            "conv-worktree",
            &project_path,
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
        );
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        conversation.shell_worktree_path = terminal_path_for_user(&worktree_path);
        let automation_file = automation_dir_for_conversation(&state.data_path, "conv-worktree")
            .join("automations.json");
        let matched = terminal_match_workspace_for_target_in_conversation(
            &state,
            Some(&conversation),
            &automation_file,
        )
        .expect("match workspace");
        assert_eq!(
            matched.map(|workspace| workspace.access),
            Some(SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string()),
            "工作树模式也必须按主工作区的完全权限放行自动化目录"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_prompt_trusted_roots_block_should_use_configured_runtime_shell() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let mut state = build_test_state(llm_workspace_path.clone());
        state.terminal_shell_candidates = vec![
            TerminalShellProfile {
                kind: "git-bash".to_string(),
                path: r"C:\Program Files\Git\bin\bash.exe".to_string(),
                args_prefix: vec!["-lc".to_string()],
            },
            TerminalShellProfile {
                kind: "powershell7".to_string(),
                path: r"C:\Program Files\PowerShell\7\pwsh.exe".to_string(),
                args_prefix: vec!["-NoProfile".to_string(), "-Command".to_string()],
            },
        ];
        state.terminal_shell = state.terminal_shell_candidates[0].clone();
        let mut config = AppConfig::default();
        config.terminal_shell_kind = "powershell7".to_string();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut api = ApiConfig::default();
        api.enable_tools = true;
        let block = terminal_prompt_trusted_roots_block(&state, &api, None).expect("terminal block");

        assert!(block.contains("PowerShell 7"));
        assert!(!block.contains("Git Bash"));
        assert!(!block.contains("请主动帮助用户安装 PowerShell 7"));
        assert!(block.contains("当前工作目录是用户任务的默认执行目录"));
        assert!(block.contains("助理空间是 PAI 的配置目录与助理个人长期目录"));
        assert!(block.contains("</shell workspace>\n<assistant space>"));

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_prompt_trusted_roots_block_should_guide_powershell5_install() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-powershell5-prompt-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let mut state = build_test_state(llm_workspace_path.clone());
        state.terminal_shell_candidates = vec![TerminalShellProfile {
            kind: "powershell5".to_string(),
            path: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_string(),
            args_prefix: vec!["-NoProfile".to_string(), "-Command".to_string()],
        }];
        state.terminal_shell = state.terminal_shell_candidates[0].clone();
        let mut config = AppConfig::default();
        config.terminal_shell_kind = "auto".to_string();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "系统工作目录".to_string(),
            path: terminal_path_for_user(&llm_workspace_path),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut api = ApiConfig::default();
        api.enable_tools = true;
        let block = terminal_prompt_trusted_roots_block(&state, &api, None).expect("terminal block");

        assert!(block.contains("当前 shell: Windows PowerShell 5.1"));
        assert!(block.contains("请主动帮助用户安装 Git for Windows"));
        assert!(block.contains("winget install --id Git.Git --source winget"));
        assert!(block.contains("winget install --id Microsoft.PowerShell --source winget"));
        assert!(block.contains("提示用户重启 PAI"));
        assert!(!block.contains("当前 shell: PowerShell 7"));
        assert!(!block.contains("当前 shell: Git Bash"));

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_prompt_trusted_roots_block_should_describe_isolated_worktree_mode() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-worktree-prompt-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&temp_root).expect("create workspace");
        let state = build_test_state(temp_root.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: temp_root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut conversation = build_workspace_test_conversation("worktree-prompt");
        conversation.shell_workspaces = config.shell_workspaces.clone();
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        let mut api = ApiConfig::default();
        api.enable_tools = true;
        let block = terminal_prompt_trusted_roots_block(&state, &api, Some(&conversation))
            .expect("terminal block");

        // 工作树模式下未命中有效绑定：按会话白名单回落到主工作区直连提示
        assert!(block.contains("用户希望直接在当前工作目录中工作"));
        assert!(!block.contains("尚未绑定工作树"));
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_prompt_trusted_roots_block_should_describe_independent_worktree_mode() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-independent-worktree-prompt-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&temp_root).expect("create workspace");
        let state = build_test_state(temp_root.clone());
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: temp_root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        }];
        state_write_config_cached(&state, &config).expect("write config");
        let mut conversation = build_workspace_test_conversation("a1b2c3d4-independent-worktree");
        conversation.shell_workspaces = config.shell_workspaces.clone();
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        let mut api = ApiConfig::default();
        api.enable_tools = true;
        let block = terminal_prompt_trusted_roots_block(&state, &api, Some(&conversation))
            .expect("terminal block");

        // 工作树模式下未命中有效绑定：按会话白名单回落到主工作区直连提示
        assert!(block.contains("用户希望直接在当前工作目录中工作"));
        assert!(!block.contains("尚未绑定工作树"));
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_prompt_trusted_roots_block_should_point_shell_cwd_at_bound_worktree() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-bound-worktree-prompt-test-{}",
            uuid::Uuid::new_v4()
        ));
        let root = temp_root.join("project");
        std::fs::create_dir_all(&root).expect("创建项目根目录失败");
        let conversation_id = "a1b2c3d4-bound-prompt-conversation";

        // prompt 只认已注册的有效工作树，造真实仓库与工作树
        assert!(run_git(&root, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(root.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&root, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &root,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        let bound_dir = root.join(".pai").join(".worktree").join("bound");
        let bound_dir_text = bound_dir.to_string_lossy().to_string();
        assert!(
            run_git(&root, &["worktree", "add", "-b", "bound-branch", &bound_dir_text])
                .status
                .success(),
            "创建工作树应成功"
        );

        let state = build_test_state(root.clone());
        let workspace = ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        };
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![workspace.clone()];
        state_write_config_cached(&state, &config).expect("写入配置失败");
        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![workspace];
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        conversation.shell_worktree_path = bound_dir_text;
        let mut api = ApiConfig::default();
        api.enable_tools = true;
        let block = terminal_prompt_trusted_roots_block(&state, &api, Some(&conversation))
            .expect("terminal block");

        // 已绑定：开头直接声明 shell 落点在工作树，并说明主工作区分工
        assert!(
            block.contains("当前 shell 工作目录（Session Working Directory）"),
            "应声明 shell 工作目录：{block}"
        );
        assert!(
            block.contains(&terminal_path_for_user(&bound_dir)),
            "应写明工作树路径：{block}"
        );
        assert!(block.contains("主工作区（仓库根）"));
        assert!(block.contains("只包含已提交内容"));
        assert!(!block.contains("尚未绑定工作树"));
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_permitted_workspaces_should_enforce_worktree_boundaries() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-permitted-workspaces-test-{}",
            uuid::Uuid::new_v4()
        ));
        let root = temp_root.join("project");
        std::fs::create_dir_all(&root).expect("创建项目根目录失败");
        let conversation_id = "a1b2c3d4-permitted-workspaces-conversation";

        // 造真实仓库与工作树：只有已注册的工作树才会被白名单认作会话可写范围
        assert!(run_git(&root, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(root.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&root, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &root,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        let bound_dir = root.join(".pai").join(".worktree").join("bound");
        let bound_dir_text = bound_dir.to_string_lossy().to_string();
        assert!(
            run_git(&root, &["worktree", "add", "-b", "bound-branch", &bound_dir_text])
                .status
                .success(),
            "创建工作树应成功"
        );
        let other_dir = temp_root.join("other-worktree");
        let other_dir_text = other_dir.to_string_lossy().to_string();
        assert!(
            run_git(&root, &["worktree", "add", "-b", "other-branch", &other_dir_text])
                .status
                .success(),
            "创建其它工作树应成功"
        );

        let state = build_test_state(root.clone());
        let workspace = ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_APPROVAL.to_string(),
            built_in: false,
        };
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![workspace.clone()];
        state_write_config_cached(&state, &config).expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![workspace];
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        conversation.shell_worktree_path = bound_dir_text;
        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            DEFAULT_AGENT_ID,
            Some(&conversation.id),
        ));
        let mut data = AppData::default();
        data.conversations.push(conversation);
        state_write_app_data_cached(&state, &data).expect("写入会话失败");

        let access_of = |target: &std::path::Path| {
            terminal_match_workspace_for_session_target(&state, &session_id, target)
                .expect("白名单匹配失败")
                .map(|workspace| workspace.access)
        };

        // 工作树模式：只有绑定的工作树 + .pai 资产放行，主工作区项目文件与其它工作树都拒绝
        assert!(
            access_of(&root.join("src").join("main.rs")).is_none(),
            "工作树模式下主工作区项目文件不在白名单"
        );
        assert!(
            access_of(&bound_dir.join("src").join("main.rs")).is_some(),
            "绑定的工作树应在白名单内"
        );
        assert!(
            access_of(&root.join(".pai").join("plan").join("record.md")).is_some(),
            ".pai 资产应在白名单内"
        );
        assert!(
            access_of(&other_dir.join("src").join("main.rs")).is_none(),
            "未绑定的其它工作树不在白名单内"
        );

        // 切回目录模式：白名单回到会话工作区列表，主工作区放行
        conversation_service_v2()
            .set_shell_workspace(
                &state,
                conversation_id,
                None, None, None,
                Some(SHELL_WORK_MODE_DIRECTORY.to_string()),
                None, None, None,
            )
            .expect("切换目录模式");
        assert!(
            access_of(&root.join("src").join("main.rs")).is_some(),
            "目录模式下主工作区应在白名单内"
        );

        // autonomous：放行一切
        conversation_service_v2()
            .set_shell_workspace(
                &state,
                conversation_id,
                None, None,
                Some(true),
                Some(SHELL_WORK_MODE_WORKTREE.to_string()),
                None, None, None,
            )
            .expect("开启 autonomous");
        assert!(
            access_of(&root.join("src").join("main.rs")).is_some(),
            "autonomous 模式应放行一切"
        );
        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn conversation_recorded_worktree_path_should_require_current_repo() {
        let mut conversation = build_workspace_test_conversation("a1b2c3d4-recorded-path");
        assert!(
            conversation_recorded_worktree_path(&conversation, "E:/repo").is_none(),
            "字段为空时不应返回路径"
        );

        conversation.shell_worktree_path =
            "E:/repo/.pai/.worktree/20260921-a1b2c3d4".to_string();
        assert_eq!(
            conversation_recorded_worktree_path(&conversation, "E:/repo"),
            Some(PathBuf::from("E:/repo/.pai/.worktree/20260921-a1b2c3d4")),
            "落在当前仓库工作树根下时应采用记录值"
        );

        conversation.shell_worktree_path =
            "E:/other/.pai/.worktree/20260921-a1b2c3d4".to_string();
        assert!(
            conversation_recorded_worktree_path(&conversation, "E:/repo").is_none(),
            "记录值属于其他仓库时应视为失效"
        );
    }

    #[test]
    fn conversation_recorded_worktree_path_should_accept_registered_worktree_outside_default_dir() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-worktree-recorded-registered-test-{}",
            uuid::Uuid::new_v4()
        ));
        let repo = temp_root.join("repo");
        std::fs::create_dir_all(&repo).expect("创建仓库目录失败");
        assert!(run_git(&repo, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(repo.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&repo, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &repo,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );

        // 手动建在约定目录之外的工作树：它仍注册在当前仓库下
        let outside = temp_root.join("outside-worktree");
        let outside_text = outside.to_string_lossy().to_string();
        assert!(
            run_git(&repo, &["worktree", "add", "-b", "outside-branch", &outside_text])
                .status
                .success(),
            "创建工作树应成功"
        );

        let mut conversation = build_workspace_test_conversation("a1b2c3d4-recorded-registered");
        conversation.shell_worktree_path = outside_text.clone();
        assert_eq!(
            conversation_recorded_worktree_path(&conversation, &repo.to_string_lossy()),
            Some(outside.clone()),
            "已注册到当前仓库的工作树应被采纳，即使不在 .pai/.worktree/ 下"
        );

        // 另一个仓库的工作树不应被采纳
        let other_repo = temp_root.join("other-repo");
        std::fs::create_dir_all(&other_repo).expect("创建另一个仓库目录失败");
        assert!(run_git(&other_repo, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(other_repo.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&other_repo, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &other_repo,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        let other_worktree = temp_root.join("other-worktree");
        let other_worktree_text = other_worktree.to_string_lossy().to_string();
        assert!(
            run_git(
                &other_repo,
                &["worktree", "add", "-b", "other-branch", &other_worktree_text],
            )
            .status
            .success(),
            "在另一个仓库创建工作树应成功"
        );
        conversation.shell_worktree_path = other_worktree_text.clone();
        assert!(
            conversation_recorded_worktree_path(&conversation, &repo.to_string_lossy()).is_none(),
            "属于其他仓库的工作树应被拒绝"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    fn run_git(cwd: &Path, args: &[&str]) -> std::process::Output {
        std::process::Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .expect("git 命令应能执行")
    }

    #[test]
    fn terminal_cwd_should_point_to_conversation_worktree_in_worktree_mode() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-worktree-cwd-test-{}",
            uuid::Uuid::new_v4()
        ));
        let root = temp_root.join("project");
        std::fs::create_dir_all(&root).expect("创建项目根目录失败");
        let conversation_id = "a1b2c3d4-cwd-conversation";

        // 造真实 git 仓库与工作树：conversation_recorded_worktree_path 只认已注册的工作树
        assert!(run_git(&root, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(root.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&root, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &root,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        let bound_dir = root.join(".pai").join(".worktree").join("bound-worktree");
        let bound_dir_text = bound_dir.to_string_lossy().to_string();
        assert!(
            run_git(&root, &["worktree", "add", "-b", "bound-branch", &bound_dir_text])
                .status
                .success(),
            "创建工作树应成功"
        );

        let state = build_test_state(root.clone());
        let workspace = ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        };
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![workspace.clone()];
        state_write_config_cached(&state, &config).expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![workspace];
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        // 工作树路径由用户显式选择并保存到会话字段
        conversation.shell_worktree_path = bound_dir_text;
        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            DEFAULT_AGENT_ID,
            Some(&conversation.id),
        ));
        let mut data = AppData::default();
        data.conversations.push(conversation);
        state_write_app_data_cached(&state, &data).expect("写入会话失败");

        // 会话根目录保持为主工作区：权限判定与相对路径基准不受工作树模式影响
        assert_eq!(
            std::fs::canonicalize(
                terminal_session_root_canonical(&state, &session_id).expect("解析会话根目录失败")
            )
            .expect("会话根目录应存在"),
            std::fs::canonicalize(&root).expect("项目根目录应存在"),
            "会话根目录应始终是主工作区"
        );

        let resolved =
            resolve_terminal_cwd(&state, &session_id, None).expect("解析终端默认工作目录失败");
        assert_eq!(
            std::fs::canonicalize(&resolved).expect("解析结果应是真实目录"),
            std::fs::canonicalize(&bound_dir).expect("工作树目录应存在"),
            "工作树模式下终端默认工作目录应指向会话绑定的工作树"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_cwd_should_allow_worktree_outside_main_workspace() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-worktree-external-cwd-test-{}",
            uuid::Uuid::new_v4()
        ));
        let root = temp_root.join("project");
        std::fs::create_dir_all(&root).expect("创建项目根目录失败");
        let conversation_id = "a1b2c3d4-external-cwd-conversation";

        // 造真实 git 仓库，并把工作树注册到主工作区之外（模拟用户自选的外部路径）
        assert!(run_git(&root, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(root.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&root, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &root,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        let bound_dir = temp_root.join("external-worktree");
        let bound_dir_text = bound_dir.to_string_lossy().to_string();
        assert!(
            run_git(
                &root,
                &["worktree", "add", "-b", "external-branch", &bound_dir_text],
            )
            .status
            .success(),
            "创建主工作区之外的工作树应成功"
        );

        let state = build_test_state(root.clone());
        let workspace = ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        };
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![workspace.clone()];
        state_write_config_cached(&state, &config).expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![workspace];
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        conversation.shell_worktree_path = bound_dir_text;
        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            DEFAULT_AGENT_ID,
            Some(&conversation.id),
        ));
        let mut data = AppData::default();
        data.conversations.push(conversation);
        state_write_app_data_cached(&state, &data).expect("写入会话失败");

        // 默认 cwd 落在主工作区之外的工作树内，必须放行而不是拦死
        let resolved =
            resolve_terminal_cwd(&state, &session_id, None).expect("工作树内默认 cwd 应放行");
        assert_eq!(
            std::fs::canonicalize(&resolved).expect("解析结果应是真实目录"),
            std::fs::canonicalize(&bound_dir).expect("工作树目录应存在"),
            "默认 cwd 应指向主工作区之外的工作树"
        );
        assert!(
            terminal_match_workspace_for_session_target(
                &state,
                &session_id,
                &bound_dir.join("src").join("main.rs"),
            )
            .expect("工作树内路径匹配失败")
            .is_some(),
            "主工作区之外的工作树路径应命中会话工作区匹配"
        );

        // 统一白名单：工作树内目标继承会话主工作区权限，范围外目标一律不匹配
        assert_eq!(
            terminal_match_workspace_for_session_target(
                &state,
                &session_id,
                &bound_dir.join("src").join("main.rs"),
            )
            .expect("工作树内路径匹配失败")
            .map(|workspace| workspace.access),
            Some(SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string()),
            "工作树内目标的访问级别应继承会话主工作区"
        );
        assert!(
            terminal_match_workspace_for_session_target(
                &state,
                &session_id,
                &temp_root.join("somewhere-else").join("file.txt"),
            )
            .expect("范围外路径匹配失败")
            .is_none(),
            "范围外目标不应命中白名单"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn terminal_cwd_should_match_worktree_bound_with_forward_slash_path() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-worktree-slash-path-test-{}",
            uuid::Uuid::new_v4()
        ));
        let root = temp_root.join("project");
        std::fs::create_dir_all(&root).expect("创建项目根目录失败");
        let conversation_id = "a1b2c3d4-slash-path-conversation";

        assert!(run_git(&root, &["init", "--quiet"]).status.success(), "git init 应成功");
        std::fs::write(root.join("README.md"), "seed").expect("写入种子文件失败");
        assert!(run_git(&root, &["add", "README.md"]).status.success(), "git add 应成功");
        assert!(
            run_git(
                &root,
                &["-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-m", "init", "--quiet"],
            )
            .status
            .success(),
            "提交应成功"
        );
        // 工作树必须落在主工作区与 .pai 之外，否则会被白名单的 .pai 条目兜住，掩盖判定问题
        let bound_dir = temp_root.join("external-slash-worktree");
        let bound_dir_text = bound_dir.to_string_lossy().to_string();
        assert!(
            run_git(
                &root,
                &["worktree", "add", "-b", "slash-branch", &bound_dir_text],
            )
            .status
            .success(),
            "创建工作树应成功"
        );

        let state = build_test_state(root.clone());
        let workspace = ShellWorkspaceConfig {
            id: "workspace-main".to_string(),
            name: "项目".to_string(),
            path: root.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: false,
        };
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![workspace.clone()];
        state_write_config_cached(&state, &config).expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.shell_workspaces = vec![workspace];
        conversation.shell_work_mode = SHELL_WORK_MODE_WORKTREE.to_string();
        // 会话字段常以正斜杠文本落盘（前端 JSON 序列化），必须与 canonical 路径等价比较
        conversation.shell_worktree_path = bound_dir_text.replace('\\', "/");
        let session_id = normalize_terminal_tool_session_id(&inflight_chat_key(
            DEFAULT_AGENT_ID,
            Some(&conversation.id),
        ));
        let mut data = AppData::default();
        data.conversations.push(conversation);
        state_write_app_data_cached(&state, &data).expect("写入会话失败");

        // cwd / 写入目标都经 canonicalize（反斜杠），正斜杠绑定路径必须仍判定为命中
        assert!(
            terminal_match_workspace_for_session_target(
                &state,
                &session_id,
                &bound_dir.join("src").join("main.rs"),
            )
            .expect("工作树内路径匹配失败")
            .is_some(),
            "正斜杠绑定的工作树仍应命中白名单"
        );
        let resolved = resolve_terminal_cwd(&state, &session_id, None)
            .expect("正斜杠绑定工作树的默认 cwd 应放行");
        assert_eq!(
            std::fs::canonicalize(&resolved).expect("解析结果应是真实目录"),
            std::fs::canonicalize(&bound_dir).expect("工作树目录应存在"),
            "正斜杠绑定工作树的默认 cwd 应指向工作树"
        );

        let _ = std::fs::remove_dir_all(temp_root);
    }

    fn workspace_test_system_config(llm_workspace_path: &std::path::Path) -> AppConfig {
        let mut config = AppConfig::default();
        config.shell_workspaces = vec![ShellWorkspaceConfig {
            id: "system-workspace".to_string(),
            name: "助理空间".to_string(),
            path: llm_workspace_path.to_string_lossy().to_string(),
            level: SHELL_WORKSPACE_LEVEL_SYSTEM.to_string(),
            access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
            built_in: true,
        }];
        config
    }

    fn workspace_test_entry(
        id: &str,
        name: &str,
        path: &std::path::Path,
        level: &str,
        access: &str,
    ) -> ShellWorkspaceConfig {
        ShellWorkspaceConfig {
            id: id.to_string(),
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            level: level.to_string(),
            access: access.to_string(),
            built_in: false,
        }
    }

    fn workspace_test_remote_conversation(
        conversation_id: &str,
        path: &std::path::Path,
        access: &str,
    ) -> Conversation {
        let mut conversation = build_workspace_test_conversation(conversation_id);
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        conversation.shell_workspaces =
            vec![workspace_test_entry("remote-main", "remote-main", path, SHELL_WORKSPACE_LEVEL_MAIN, access)];
        conversation
    }

    #[test]
    fn remote_conversation_workspace_list_should_keep_own_entries_without_filtering() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let remote_dir = llm_workspace_path.join("remote-contacts").join("contact-a");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&remote_dir).expect("create remote dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let mut conversation = workspace_test_remote_conversation(
            "conv-remote",
            &remote_dir,
            SHELL_WORKSPACE_ACCESS_READ_ONLY,
        );
        // 读取侧不再剔除：助理空间本体条目也按普通工作区原样带出。
        conversation.shell_workspaces.push(workspace_test_entry(
            "assistant-root",
            "assistant-root",
            &llm_workspace_path,
            SHELL_WORKSPACE_LEVEL_MAIN,
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
        ));
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("远程会话工作区列表");

        assert_eq!(list.len(), 2, "远程会话自带条目必须原样带出，不做任何剔除");
        let remote_canonical = std::fs::canonicalize(&remote_dir).expect("canonical");
        let root_canonical = std::fs::canonicalize(&llm_workspace_path).expect("canonical");
        assert!(list.iter().any(|workspace| {
            workspace.path == remote_canonical
                && workspace.access == SHELL_WORKSPACE_ACCESS_READ_ONLY
        }));
        assert!(list.iter().any(|workspace| {
            workspace.path == root_canonical
                && workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        }));

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn remote_conversation_should_keep_workspace_entries_pointing_at_assistant_space() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let outside_dir = temp_root.join("projects").join("remote");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&outside_dir).expect("create remote dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation("conv-remote-filter");
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        conversation.shell_workspaces = vec![
            workspace_test_entry(
                "assistant-root",
                "assistant-root",
                &llm_workspace_path,
                SHELL_WORKSPACE_LEVEL_MAIN,
                SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
            ),
            workspace_test_entry(
                "outside",
                "outside",
                &outside_dir,
                SHELL_WORKSPACE_LEVEL_MAIN,
                SHELL_WORKSPACE_ACCESS_READ_ONLY,
            ),
        ];
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("远程会话工作区列表");

        assert_eq!(list.len(), 2, "读取侧不再剔除助理空间条目");
        assert!(list.iter().any(|workspace| {
            workspace.path == std::fs::canonicalize(&llm_workspace_path).expect("canonical")
                && workspace.access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        }));
        assert!(list.iter().any(|workspace| {
            workspace.path == std::fs::canonicalize(&outside_dir).expect("canonical")
                && workspace.access == SHELL_WORKSPACE_ACCESS_READ_ONLY
        }));

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn remote_conversation_should_converge_access_without_escalation() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let approval_dir = temp_root.join("remote-a");
        let full_dir = temp_root.join("remote-b");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&approval_dir).expect("create approval dir");
        std::fs::create_dir_all(&full_dir).expect("create full dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation("conv-remote-mixed");
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        conversation.shell_workspaces = vec![
            workspace_test_entry("remote-a", "remote-a", &approval_dir, SHELL_WORKSPACE_LEVEL_MAIN, SHELL_WORKSPACE_ACCESS_APPROVAL),
            workspace_test_entry("remote-b", "remote-b", &full_dir, SHELL_WORKSPACE_LEVEL_SECONDARY, SHELL_WORKSPACE_ACCESS_FULL_ACCESS),
        ];
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("远程会话工作区列表");

        assert_eq!(list.len(), 2);
        let by_key = |path: &std::path::Path| {
            list.iter()
                .find(|workspace| workspace.path == std::fs::canonicalize(path).expect("canonical"))
                .cloned()
                .expect("工作区应存在")
        };
        assert_eq!(by_key(&approval_dir).access, SHELL_WORKSPACE_ACCESS_READ_ONLY);
        assert_eq!(by_key(&full_dir).access, SHELL_WORKSPACE_ACCESS_FULL_ACCESS);

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn remote_delegate_should_inherit_ancestor_workspace_without_assistant_space() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let remote_dir = llm_workspace_path.join("remote-contacts").join("contact-b");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&remote_dir).expect("create remote dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let parent = workspace_test_remote_conversation(
            "conv-remote-parent",
            &remote_dir,
            SHELL_WORKSPACE_ACCESS_READ_ONLY,
        );
        write_conversation_shard(&state.data_path, &parent).expect("写入远程父会话");

        let mut delegate = build_workspace_test_conversation("conv-remote-delegate");
        delegate.conversation_kind = CONVERSATION_KIND_DELEGATE.to_string();
        delegate.parent_conversation_id = Some(parent.id.clone());
        delegate.root_conversation_id = Some(parent.id.clone());
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&delegate))
            .expect("远程委托工作区列表");

        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, std::fs::canonicalize(&remote_dir).expect("canonical"));
        assert_eq!(list[0].access, SHELL_WORKSPACE_ACCESS_READ_ONLY);

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn remote_side_chat_with_own_workspace_should_stay_remote_domain() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let remote_dir = llm_workspace_path.join("remote-contacts").join("contact-c");
        let side_dir = temp_root.join("side-project");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&remote_dir).expect("create remote dir");
        std::fs::create_dir_all(&side_dir).expect("create side dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let parent = workspace_test_remote_conversation(
            "conv-remote-parent-2",
            &remote_dir,
            SHELL_WORKSPACE_ACCESS_READ_ONLY,
        );
        write_conversation_shard(&state.data_path, &parent).expect("写入远程父会话");

        let mut side_chat = build_workspace_test_conversation("conv-remote-side");
        side_chat.conversation_kind = CONVERSATION_KIND_SIDE_CHAT.to_string();
        side_chat.parent_conversation_id = Some(parent.id.clone());
        side_chat.root_conversation_id = Some(parent.id.clone());
        side_chat.shell_workspaces = vec![workspace_test_entry(
            "side-main",
            "side-main",
            &side_dir,
            SHELL_WORKSPACE_LEVEL_MAIN,
            SHELL_WORKSPACE_ACCESS_APPROVAL,
        )];
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&side_chat))
            .expect("远程追问工作区列表");

        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, std::fs::canonicalize(&side_dir).expect("canonical"));
        assert_eq!(list[0].access, SHELL_WORKSPACE_ACCESS_READ_ONLY);

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn remote_empty_workspaces_should_not_fall_back_to_assistant_space() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation("conv-remote-empty");
        conversation.conversation_kind = CONVERSATION_KIND_REMOTE_IM_CONTACT.to_string();
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("远程空工作区列表");
        assert!(list.is_empty(), "远程空工作区不应兜底到任何目录");

        // 坏路径只跳过，不回落默认目录。
        conversation.shell_workspaces = vec![workspace_test_entry(
            "bad",
            "bad",
            &temp_root.join("does-not-exist"),
            SHELL_WORKSPACE_LEVEL_MAIN,
            SHELL_WORKSPACE_ACCESS_READ_ONLY,
        )];
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("远程坏路径列表");
        assert!(list.is_empty(), "坏路径应跳过而不是回落默认目录");

        let _ = std::fs::remove_dir_all(temp_root);
    }

    #[test]
    fn local_conversation_should_keep_assistant_space_and_converge_read_only() {
        let temp_root = std::env::temp_dir().join(format!(
            "easy-call-ai-terminal-workspace-test-{}",
            uuid::Uuid::new_v4()
        ));
        let llm_workspace_path = temp_root.join("p-ai").join("llm-workspace");
        let project_dir = temp_root.join("local-project");
        std::fs::create_dir_all(&llm_workspace_path).expect("create llm workspace");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        let state = build_test_state(llm_workspace_path.clone());
        state_write_config_cached(&state, &workspace_test_system_config(&llm_workspace_path))
            .expect("写入配置失败");

        let mut conversation = build_workspace_test_conversation("conv-local");
        conversation.shell_workspaces = vec![workspace_test_entry(
            "local-main",
            "local-main",
            &project_dir,
            SHELL_WORKSPACE_LEVEL_MAIN,
            SHELL_WORKSPACE_ACCESS_READ_ONLY,
        )];
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("本地会话工作区列表");

        assert_eq!(list.len(), 2);
        assert_eq!(list[0].level, SHELL_WORKSPACE_LEVEL_SYSTEM);
        assert_eq!(
            list[0].path,
            std::fs::canonicalize(&llm_workspace_path).expect("canonical")
        );
        let project = list
            .iter()
            .find(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_MAIN)
            .expect("本地项目工作区");
        assert_eq!(project.access, SHELL_WORKSPACE_ACCESS_APPROVAL, "本地历史 read_only 收敛为 approval");

        conversation.shell_workspaces.clear();
        let list = terminal_allowed_workspaces_for_conversation_canonical(&state, Some(&conversation))
            .expect("本地空工作区列表");
        assert_eq!(list.len(), 1, "本地空工作区只剩助理空间，不再写入默认主工作区");
        assert_eq!(list[0].level, SHELL_WORKSPACE_LEVEL_SYSTEM);

        let _ = std::fs::remove_dir_all(temp_root);
    }

}