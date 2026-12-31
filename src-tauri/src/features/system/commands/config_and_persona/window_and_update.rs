#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), String> {
    show_window(&app, "main")
}

#[tauri::command]
fn show_chat_window(app: AppHandle) -> Result<(), String> {
    show_window(&app, "chat")
}

#[tauri::command]
fn hide_current_window(window: tauri::Window) -> Result<(), String> {
    window.hide().map_err(|err| format!("隐藏当前窗口失败：{err}"))
}

#[tauri::command]
fn toggle_current_window_maximize(window: tauri::Window, app: AppHandle) -> Result<bool, String> {
    toggle_window_maximize_with_default_restore(&app, window.label())
}

#[tauri::command]
fn start_current_window_drag(window: tauri::Window, app: AppHandle) -> Result<(), String> {
    start_window_drag_with_default_restore(&app, window.label())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateRecordHotkeyInput {
    record_hotkey: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateRecordBackgroundWakeInput {
    enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordHotkeyUpdateResult {
    record_hotkey: String,
    record_background_wake_enabled: bool,
    min_record_seconds: u32,
    max_record_seconds: u32,
}

#[tauri::command]
fn set_chat_window_active(active: bool) {
    static CHAT_WINDOW_INACTIVE_LOGGED_ONCE: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if !active && !CHAT_WINDOW_INACTIVE_LOGGED_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        runtime_log_debug(format!("[系统] 聊天窗口激活状态变更：跳过"));
    }
    mark_record_hotkey_probe_chat_window_activity_reported();
    set_record_hotkey_probe_chat_window_active(active);
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppRuntimeInfo {
    app_root: String,
    data_path: String,
    config_path: String,
    is_portable: bool,
}

#[tauri::command]
async fn get_app_runtime_info(state: State<'_, AppState>) -> Result<AppRuntimeInfo, String> {
    let app_state = state.inner().clone();
    // 探测便携运行根要探文件系统，不能留在消息循环线程上。
    offload_blocking("get_app_runtime_info", move || {
        let data_path = app_state.data_path.clone();
        let config_path = app_state.config_path.clone();
        let app_root = app_root_from_data_path(&data_path);
        let is_portable = detect_portable_runtime_root().is_some();
        Ok(AppRuntimeInfo {
            app_root: app_root.to_string_lossy().to_string(),
            data_path: data_path.to_string_lossy().to_string(),
            config_path: config_path.to_string_lossy().to_string(),
            is_portable,
        })
    })
    .await
}

fn parse_version_parts(input: &str) -> Vec<u64> {
    let cleaned = input
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or_default();
    cleaned
        .split('.')
        .map(|part| part.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

fn config_provider_domain_changed(old_config: &AppConfig, new_config: &AppConfig) -> bool {
    let old_providers = serde_json::to_string(&old_config.api_providers).unwrap_or_default();
    let new_providers = serde_json::to_string(&new_config.api_providers).unwrap_or_default();
    let old_api_configs = serde_json::to_string(&old_config.api_configs).unwrap_or_default();
    let new_api_configs = serde_json::to_string(&new_config.api_configs).unwrap_or_default();
    old_providers != new_providers
        || old_api_configs != new_api_configs
        || old_config.expert_api_config_id
            != new_config.expert_api_config_id
        || old_config.tool_review_api_config_id != new_config.tool_review_api_config_id
}

fn ide_chat_broadcast_simple_notification(method: &str) {
    ide_chat_broadcast_notification(method, serde_json::json!({}));
}

fn broadcast_sidebar_persona_changed() {
    ide_chat_broadcast_simple_notification("persona.changed");
}

const PERSONAS_UPDATED_EVENT: &str = "easy-call:personas-updated";

/// 人格表写盘成功后广播一次，让应用内各窗口就地重拉人格列表。
///
/// payload 只带原因、不带整张表：前端本来就只需要知道「变了」然后自己重拉，
/// 塞一份快照过去反而要在前端做合并，还会和服务端下一次写盘打架。
/// 双通道：tauri 窗口事件给应用内，persona.listUpdated 给 IDE/WS 客户端。
fn broadcast_personas_updated(state: &AppState, reason: &str) {
    let payload = serde_json::json!({ "reason": reason });
    ide_chat_broadcast_notification("persona.listUpdated", payload.clone());
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => None,
    };
    let Some(app_handle) = app_handle else {
        return;
    };
    // 人格表变更：三处都要就地重拉名字
    window_event_routing::emit_to_audience(&app_handle, PERSONAS_UPDATED_EVENT, &payload);
}

const RELOAD_REQUESTED_EVENT: &str = "easy-call:config-reload-requested";

/// config 工具 reload 成功后广播一次，请求应用内所有窗口重新加载页面。
///
/// 后端内存态此刻已经换成新配置，但各窗口里渲染的还是旧值；让它们自己刷新页面，
/// 比在每个窗口里逐项重拉配置要简单，也不会漏掉某一处。
/// 双通道：tauri 窗口事件给应用内，config.reloadRequested 给 IDE/WS 客户端。
fn broadcast_reload_requested(state: &AppState, reason: &str) {
    let payload = serde_json::json!({ "reason": reason });
    ide_chat_broadcast_notification("config.reloadRequested", payload.clone());
    let app_handle = match state.app_handle.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => None,
    };
    let Some(app_handle) = app_handle else {
        return;
    };
    // reload 请求：各窗口收到都重载页面，让新配置整体生效
    window_event_routing::emit_to_audience(&app_handle, RELOAD_REQUESTED_EVENT, &payload);
}

fn broadcast_sidebar_provider_changed() {
    ide_chat_broadcast_simple_notification("provider.changed");
}

/// 搜索密钥打码：写入类命令的返回值与所有 `easy-call:config-updated`
/// 配置广播都从这里取配置。打码放在这里而不是各调用点，是为了让新增的写入类命令
/// 不可能漏掉——它们拿到的是同一个已经打码的返回值。
///
/// 注意两条边界：
/// - 读取路径不走这里。`load_config_inner` 与启动快照各自直接调 `mask_search_engine_keys`，
///   别再以为加了这个函数就把全链路的明文都堵住了。
/// - 内部消费方（会话读取、prompt 准备）仍然直接用
///   `build_runtime_organization_snapshot_from_parts`，拿的是明文密钥。
fn runtime_config_for_transport(config: &AppConfig) -> AppConfig {
    config_for_transport(config.clone())
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    let a = parse_version_parts(current);
    let b = parse_version_parts(latest);
    let max_len = a.len().max(b.len());
    for idx in 0..max_len {
        let av = *a.get(idx).unwrap_or(&0);
        let bv = *b.get(idx).unwrap_or(&0);
        if bv > av {
            return true;
        }
        if bv < av {
            return false;
        }
    }
    false
}

const GITHUB_REPO_PAGE: &str = "https://github.com/kawayiYokami/P-ai";

fn set_preferred_release_source(state: &AppState, source: &str) {
    match state.preferred_release_source.lock() {
        Ok(mut slot) => {
            *slot = source.to_string();
        }
        Err(err) => {
            runtime_log_error(format!(
                "[系统] set_preferred_release_source 锁定 preferred_release_source 失败 来源={} 错误={}",
                source,
                err
            ));
        }
    }
}

async fn probe_release_source_once(state: &AppState) {
    set_preferred_release_source(state, "github");
}

#[tauri::command]
fn get_project_repository_url(_state: State<'_, AppState>) -> String {
    GITHUB_REPO_PAGE.to_string()
}

#[tauri::command]
async fn set_github_update_method(
    update_method: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_github_update_method", move || {
        set_github_update_method_inner(update_method, &app, &app_state)
    })
    .await
}

fn set_github_update_method_inner(
    update_method: String,
    app: &AppHandle,
    state: &AppState,
) -> Result<AppConfig, String> {
    let normalized = normalize_github_update_method(&update_method);
    let mut runtime_config: Option<AppConfig> = None;
    // 字段级 mutate：锁内读原文再改，防止与其它配置 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        normalize_app_config(config);
        if config.github_update_method != normalized {
            config.github_update_method = normalized.clone();
            runtime_log_info(format!("[系统] 更新方式偏好已保存 方式={normalized}"));
        }
        runtime_config = Some(runtime_config_for_transport(config));
        Ok(())
    })?;
    let runtime_config = runtime_config
        .ok_or_else(|| "保存更新方式失败：配置未读取".to_string())?;
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &runtime_config);
    Ok(runtime_config)
}

#[tauri::command]
async fn set_skipped_github_update_version(
    version: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_skipped_github_update_version", move || {
        set_skipped_github_update_version_inner(version, &app, &app_state)
    })
    .await
}

fn set_skipped_github_update_version_inner(
    version: String,
    app: &AppHandle,
    state: &AppState,
) -> Result<AppConfig, String> {
    let normalized = normalize_skipped_github_update_version(&version);
    let mut runtime_config: Option<AppConfig> = None;
    // 字段级 mutate：锁内读原文再改，防止与其它配置 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        normalize_app_config(config);
        if config.skipped_github_update_version != normalized {
            config.skipped_github_update_version = normalized.clone();
            runtime_log_info(format!("[系统] 已保存跳过版本 版本={normalized}"));
        }
        runtime_config = Some(runtime_config_for_transport(config));
        Ok(())
    })?;
    // 更新器状态用的是自己的锁，放在配置锁外同步，避免两把锁嵌套。
    sync_update_state_from_skip_version(app, &normalized);
    let runtime_config = runtime_config
        .ok_or_else(|| "保存跳过版本失败：配置未读取".to_string())?;
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &runtime_config);
    Ok(runtime_config)
}

fn normalize_ui_language(value: &str) -> String {
    match value.trim() {
        "en-US" => "en-US".to_string(),
        "zh-TW" => "zh-TW".to_string(),
        _ => "zh-CN".to_string(),
    }
}

#[tauri::command]
async fn set_ui_language(
    ui_language: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_ui_language", move || {
        set_ui_language_inner(ui_language, &app, &app_state)
    })
    .await
}

fn set_ui_language_inner(
    ui_language: String,
    app: &AppHandle,
    state: &AppState,
) -> Result<AppConfig, String> {
    let normalized = normalize_ui_language(&ui_language);
    let mut runtime_config: Option<AppConfig> = None;
    // 走字段级 mutate：锁内重新读原文再改，避免与其它 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        normalize_app_config(config);
        if config.ui_language != normalized {
            config.ui_language = normalized.clone();
            runtime_log_info(format!("[系统] 界面语言已保存 界面语言={normalized}"));
        }
        runtime_config = Some(runtime_config_for_transport(config));
        Ok(())
    })?;
    let runtime_config = runtime_config
        .ok_or_else(|| "保存界面语言失败：配置未读取".to_string())?;
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &runtime_config);
    Ok(runtime_config)
}

#[tauri::command]
async fn load_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    let app_state = state.inner().clone();
    offload_blocking("load_config", move || load_config_inner(&app_state)).await
}

fn load_config_inner(state: &AppState) -> Result<AppConfig, String> {
    require_message_store_migration_completed_for_runtime(state, "加载应用配置")?;
    let mut result = state_read_config_cached(&state)?;
    normalize_app_config(&mut result);
    // 数据迁移会读取旧单文件配置里的旧结构（旧键、旧 departments），而任何一次配置落盘都会
    // 丢掉这些旧结构。因此迁移必须先于下面的补齐写盘执行；这一步的补齐只改内存，仅作为迁移的
    // 上下文，落盘放到迁移之后。
    let _ = ensure_default_shell_workspace_in_config(&mut result, &state);
    let _ = run_app_data_migrations_with_state(&state, &result);
    // 迁移可能已改写磁盘配置，按 mtime 重新读取，避免把迁移前的旧快照回写覆盖。
    let mut result = state_read_config_cached(&state)?;
    normalize_app_config(&mut result);
    let workspace_changed = ensure_default_shell_workspace_in_config(&mut result, &state);
    let remote_im_private_state_migrated =
        remote_im_migrate_channel_private_states(&state, &mut result)?;
    // 补齐写盘：全新安装时归一会给空的 `web_access_password` 生成密码，不落盘用户每次重启都变。
    if workspace_changed || remote_im_private_state_migrated {
        state_write_config_cached(&state, &result)?;
    }
    // 无可用 LLM 时强制进入简单设置模式，方便首次启动用户直接配置供应商。
    if !has_usable_text_llm(&result) {
        result.simple_setup_mode = true;
    }
    // 搜索引擎密钥只在本地配置里落明文，回传前端一律打码（保存时按掩码识别未改动）。
    mask_search_engine_keys(&mut result);
    Ok(result)
}

fn read_app_bootstrap_snapshot(state: &AppState) -> Result<AppBootstrapSnapshot, String> {
    require_message_store_migration_completed_for_runtime(state, "加载应用启动快照")?;
    // 快照 = 配置 + 人格表 + 聊天设置拼出来的视图，今天靠「同步命令在主线程串行执行」保证
    // 读不到半更新状态。取写侧同一把人格锁，替代那份串行。
    let _agents_guard = lock_agents_mutation()?;
    let mut config = state_read_config_cached(state)?;
    normalize_app_config(&mut config);
    // 同 load_config_inner：迁移必须早于任何配置落盘，否则旧键与旧 departments 会被新快照抹掉。
    let _ = ensure_default_shell_workspace_in_config(&mut config, state);
    let _ = run_app_data_migrations_with_state(state, &config);
    let mut config = state_read_config_cached(state)?;
    normalize_app_config(&mut config);
    let workspace_changed = ensure_default_shell_workspace_in_config(&mut config, state);
    let remote_im_private_state_migrated =
        remote_im_migrate_channel_private_states(state, &mut config)?;
    if workspace_changed || remote_im_private_state_migrated {
        state_write_config_cached(state, &config)?;
    }
    // 无可用 LLM 时强制进入简单设置模式，方便首次启动用户直接配置供应商。
    if !has_usable_text_llm(&config) {
        config.simple_setup_mode = true;
    }
    // 启动快照阶段修复会话总索引，避免旧版本误删归档入口后仍需人工恢复。
    let _ = ensure_system_notification_conversation_shard(&state.data_path)?;
    let _ = state_read_chat_index_cached(state)?;
    let agents = state_read_agents_cached(state)?;
    // 搜索引擎密钥只在本地配置里落明文，回传前端一律打码（保存时按掩码识别未改动）。
    mask_search_engine_keys(&mut config);
    let mut runtime_data = AppData::default();
    runtime_data.agents = agents.clone();
    let chat_settings = ChatSettings {
        assistant_agent_id: state_service_get_assistant_agent_id(state)?,
        user_alias: user_persona_name(&runtime_data),
        pdf_read_mode: state_service_get_pdf_read_mode(state)?,
        background_voice_screenshot_keywords: state_service_get_background_voice_screenshot_keywords(state)?,
        background_voice_screenshot_mode: state_service_get_background_voice_screenshot_mode(state)?,
    };
    Ok(AppBootstrapSnapshot {
        config,
        agents: runtime_data.agents,
        chat_settings,
    })
}

#[tauri::command]
async fn load_app_bootstrap_snapshot(
    state: State<'_, AppState>,
) -> Result<AppBootstrapSnapshot, String> {
    let app_state = state.inner().clone();
    offload_blocking("load_app_bootstrap_snapshot", move || {
        read_app_bootstrap_snapshot(&app_state)
    })
    .await
}

#[tauri::command]
fn is_backend_ready(state: State<'_, AppState>) -> bool {
    state.backend_ready.load(std::sync::atomic::Ordering::Acquire)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemFontInfo {
    family: String,
    monospace: bool,
}

/// 系统字体列表进程内缓存：字体安装状态几乎不变，避免每次打开设置页都重新枚举+加载字形。
static SYSTEM_FONTS_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Vec<SystemFontInfo>>>> =
    std::sync::OnceLock::new();

/// 枚举并分类系统字体（耗时操作：数百字体族逐一加载字形判断等宽）。
fn enumerate_system_fonts() -> Result<Vec<SystemFontInfo>, String> {
    let source = font_kit::source::SystemSource::new();
    let mut families = source
        .all_families()
        .map_err(|err| format!("列出系统字体失败：{err}"))?;
    families.sort_by_key(|name| name.to_ascii_lowercase());
    families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let mut result = Vec::with_capacity(families.len());
    for family in families {
        // 取该族第一个字形判断等宽属性；加载失败时保守视为非等宽，避免漏列字体
        let handle = source
            .select_family_by_name(&family)
            .ok()
            .and_then(|fh| fh.fonts().first().cloned());
        let monospace = handle
            .as_ref()
            .and_then(|handle| handle.load().ok())
            .map(|font| font.is_monospace())
            .unwrap_or(false);
        result.push(SystemFontInfo {
            family,
            monospace,
        });
    }
    Ok(result)
}

#[tauri::command]
async fn list_system_fonts() -> Result<Vec<SystemFontInfo>, String> {
    // 命中缓存直接返回，避免重复枚举；miss 时把重活丢到阻塞线程池，不占 IPC 线程。
    let cache = SYSTEM_FONTS_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.clone());
        }
    }
    let result = tauri::async_runtime::spawn_blocking(enumerate_system_fonts)
        .await
        .map_err(|err| format!("枚举系统字体任务失败：{err}"))?
        .map_err(|err| err.to_string())?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(result.clone());
    }
    Ok(result)
}

fn validate_record_hotkey_available(config: &AppConfig) -> Result<String, String> {
    let normalized = normalize_record_hotkey_label(&config.record_hotkey)?;
    if normalized.is_empty() {
        return Ok(normalized);
    }
    let record_signature = record_hotkey_signature(&normalized)
        .ok_or_else(|| format!("录音热键格式无效：{}", normalized))?;
    let summon_signature = record_hotkey_signature(&config.hotkey);
    if summon_signature.as_deref() == Some(record_signature.as_str()) {
        return Err(format!(
            "录音热键 {} 不能与呼唤热键 {} 相同。",
            normalized, config.hotkey
        ));
    }
    Ok(normalized)
}

#[tauri::command]
async fn update_record_hotkey(
    input: UpdateRecordHotkeyInput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RecordHotkeyUpdateResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("update_record_hotkey", move || {
        update_record_hotkey_inner(input, &app, &app_state)
    })
    .await
}

fn update_record_hotkey_inner(
    input: UpdateRecordHotkeyInput,
    app: &AppHandle,
    state: &AppState,
) -> Result<RecordHotkeyUpdateResult, String> {
    let candidate = input.record_hotkey.trim().to_string();
    let mut saved_config: Option<AppConfig> = None;
    let mut transport_config: Option<AppConfig> = None;
    let mut hotkey_changed = false;
    let mut probe_target: Option<String> = None;
    // 字段级 mutate：锁内读原文再改，防止与其它配置 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        normalize_app_config(config);
        if config.record_hotkey.trim() == candidate.as_str() {
            let normalized = normalize_record_hotkey_label(&config.record_hotkey)?;
            if normalized != config.record_hotkey {
                config.record_hotkey = normalized;
                hotkey_changed = true;
            }
        } else {
            let normalized = {
                let mut next = config.clone();
                next.record_hotkey = candidate.clone();
                validate_record_hotkey_available(&next)?
            };
            config.record_hotkey = normalized.clone();
            probe_target = Some(normalized);
            hotkey_changed = true;
        }
        transport_config = Some(runtime_config_for_transport(config));
        saved_config = Some(config.clone());
        Ok(())
    })?;
    let saved_config =
        saved_config.ok_or_else(|| "更新录音热键失败：配置未读取".to_string())?;
    let transport_config =
        transport_config.ok_or_else(|| "更新录音热键失败：配置未读取".to_string())?;
    // 热键探针与事件广播都放在配置锁外，避免持锁回调外部状态。
    if let Some(normalized) = probe_target {
        set_record_hotkey_probe_hotkey(&normalized)?;
    }
    if hotkey_changed {
        window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &transport_config);
    }
    Ok(RecordHotkeyUpdateResult {
        record_hotkey: saved_config.record_hotkey,
        record_background_wake_enabled: saved_config.record_background_wake_enabled,
        min_record_seconds: saved_config.min_record_seconds,
        max_record_seconds: saved_config.max_record_seconds,
    })
}

#[tauri::command]
async fn update_record_background_wake(
    input: UpdateRecordBackgroundWakeInput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RecordHotkeyUpdateResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("update_record_background_wake", move || {
        update_record_background_wake_inner(input, &app, &app_state)
    })
    .await
}

fn update_record_background_wake_inner(
    input: UpdateRecordBackgroundWakeInput,
    app: &AppHandle,
    state: &AppState,
) -> Result<RecordHotkeyUpdateResult, String> {
    let next_enabled = input.enabled;
    let mut saved_config: Option<AppConfig> = None;
    let mut transport_config: Option<AppConfig> = None;
    // 字段级 mutate：锁内读原文再改，防止与其它配置 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        normalize_app_config(config);
        if config.record_background_wake_enabled != next_enabled {
            config.record_background_wake_enabled = next_enabled;
        }
        transport_config = Some(runtime_config_for_transport(config));
        saved_config = Some(config.clone());
        Ok(())
    })?;
    let saved_config =
        saved_config.ok_or_else(|| "更新后台唤醒失败：配置未读取".to_string())?;
    let transport_config =
        transport_config.ok_or_else(|| "更新后台唤醒失败：配置未读取".to_string())?;
    // 探针开关与事件广播都放在配置锁外，避免持锁回调外部状态。
    set_record_hotkey_probe_background_wake_enabled(saved_config.record_background_wake_enabled);
    runtime_log_info(format!(
        "[系统] 完成 任务=后台唤醒切换 已启用={}",
        saved_config.record_background_wake_enabled
    ));
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &transport_config);
    Ok(RecordHotkeyUpdateResult {
        record_hotkey: saved_config.record_hotkey,
        record_background_wake_enabled: saved_config.record_background_wake_enabled,
        min_record_seconds: saved_config.min_record_seconds,
        max_record_seconds: saved_config.max_record_seconds,
    })
}

#[tauri::command]
async fn save_config(
    config: AppConfig,
    app: AppHandle,
    state: State<'_, AppState>,
    ide_context_runtime: State<'_, IdeContextRuntime>,
) -> Result<SaveConfigOutput, String> {
    let app_state = state.inner().clone();
    let runtime = ide_context_runtime.inner().clone();
    offload_blocking("save_config", move || {
        save_config_inner(config, &app, &app_state, &runtime)
    })
    .await
}

fn removed_remote_im_channels(
    previous: &AppConfig,
    next: &AppConfig,
) -> Vec<RemoteImChannelConfig> {
    let next_ids = next
        .remote_im_channels
        .iter()
        .map(|channel| channel.id.trim().to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>();
    previous
        .remote_im_channels
        .iter()
        .filter(|channel| !next_ids.contains(&channel.id.trim().to_ascii_lowercase()))
        .cloned()
        .collect()
}

fn stop_removed_remote_im_channel_runtimes(
    state: AppState,
    channels: Vec<RemoteImChannelConfig>,
) {
    if channels.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for channel in channels {
            let channel_id = channel.id.trim().to_string();
            if channel_id.is_empty() {
                continue;
            }
            match channel.platform {
                RemoteImPlatform::OnebotV11 => {
                    if let Err(err) = onebot_v11_ws_manager().stop_channel(&channel_id).await {
                        runtime_log_error(format!(
                            "[远程IM] 删除渠道后停止 OneBot v11 运行态失败 渠道={} 错误={}",
                            channel_id, err
                        ));
                    }
                }
                RemoteImPlatform::Dingtalk => {
                    dingtalk_stream_manager().stop_channel(&channel_id).await;
                }
                RemoteImPlatform::WeixinOc => {
                    weixin_oc_manager().stop_channel(&channel_id).await;
                }
                RemoteImPlatform::QqOfficial => {
                    qq_official_manager().stop_channel(&channel_id).await;
                }
                RemoteImPlatform::Feishu => {}
            }
            if let Err(err) =
                remote_im_delete_channel_private_state(&state, &channel.platform, &channel_id)
            {
                runtime_log_error(format!(
                    "[远程IM] 删除渠道后清理私有状态失败 渠道={} 平台={} 错误={}",
                    channel_id, channel.platform.as_str(), err
                ));
            }
        }
    });
}

/// 交回前端的配置：搜索密钥一律打码。只由 `runtime_config_for_transport` 调用，
/// 也就是所有对外出口共用这一个打码点；别在调用点外面再套一层。
fn config_for_transport(mut config: AppConfig) -> AppConfig {
    mask_search_engine_keys(&mut config);
    config
}

/// 把已确定的 Python 路径写进进程级缓存，不跑探测子进程。
fn cache_stored_python_executor(program: &str, leading_args: &[String]) {
    pai_ptc::interpreter::cache_python_executor_json(
        &pai_ptc::interpreter::interpreter_json_from_stored(program, leading_args),
    );
}

fn python_probe_leading_args(probe: &serde_json::Value) -> Vec<String> {
    probe
        .get("leadingArgs")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 自动探测只在从未探过（或用户清空手填路径要求重探）时真跑一次，结果写进
/// `python_executor_detected`，以后启动与保存都直接用记下的路径、不再跑子进程。
fn ensure_auto_python_executor(config: &mut AppConfig, re_detect: bool) {
    if re_detect {
        config.python_executor_detected = PythonExecutorDetectedConfig::default();
    }
    if config.python_executor_detected.attempted {
        cache_stored_python_executor(
            &config.python_executor_detected.path,
            &config.python_executor_detected.leading_args,
        );
        return;
    }
    let probe_json = pai_ptc::interpreter::probe_python_executor_json("");
    config.python_executor_detected.attempted = true;
    match serde_json::from_str::<serde_json::Value>(&probe_json) {
        Ok(probe) => {
            if probe.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
                let program = probe
                    .get("program")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let sys_executable = probe
                    .get("sysExecutable")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if sys_executable.is_empty() {
                    config.python_executor_detected.path = program;
                    config.python_executor_detected.leading_args = python_probe_leading_args(&probe);
                } else {
                    config.python_executor_detected.path = sys_executable;
                    config.python_executor_detected.leading_args = Vec::new();
                }
            }
            pai_ptc::interpreter::cache_python_executor_json(&probe_json);
        }
        Err(err) => {
            runtime_log_warn(format!("[Python执行器] 失败 任务=解析自动探测结果 错误={err}"));
            cache_stored_python_executor("", &[]);
        }
    }
    runtime_log_info(format!(
        "[Python执行器] 完成 任务=自动探测 路径={} 已写入配置",
        if config.python_executor_detected.path.is_empty() {
            "未找到可用解释器"
        } else {
            config.python_executor_detected.path.as_str()
        }
    ));
}

/// Python 执行器：只有用户改了手填路径、或清空手填路径时才真跑一次探测；
/// 其余保存沿用已记下的路径，不跑探测子进程。手填路径不可用时返回 Err（不写盘）。
fn prepare_python_executor_on_save(
    base_config: &AppConfig,
    config: &mut AppConfig,
) -> Result<(), String> {
    let configured = config.python_executor_path.trim().to_string();
    config.python_executor_path = configured.clone();
    // 探测结果由后端维护，前端整份回写时一律沿用磁盘上已有结果。
    config.python_executor_detected = base_config.python_executor_detected.clone();
    let previous = base_config.python_executor_path.trim().to_string();
    if !configured.is_empty() {
        if configured == previous {
            cache_stored_python_executor(&configured, &[]);
            return Ok(());
        }
        let probe_json = pai_ptc::interpreter::probe_python_executor_json(&configured);
        let probe: serde_json::Value = serde_json::from_str(&probe_json)
            .map_err(|err| format!("Python 执行器探测结果解析失败：{err}"))?;
        if probe.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
            let reason = probe
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("Python 执行器不可用");
            return Err(format!("Python 执行器不可用：{reason}"));
        }
        pai_ptc::interpreter::cache_python_executor_json(&probe_json);
        return Ok(());
    }
    ensure_auto_python_executor(config, !previous.is_empty());
    Ok(())
}

/// 启动时把 Python 执行器缓存备好：手填路径或已探测过的都用记下的路径，
/// 从未探测过才真跑一次探测并写回配置。
fn python_executor_ensure_ready_at_startup(state: &AppState) {
    let started_at = std::time::Instant::now();
    let result = (|| -> Result<(), String> {
        let base_config = state_read_config_cached(state)?;
        let configured = base_config.python_executor_path.trim().to_string();
        if !configured.is_empty() {
            cache_stored_python_executor(&configured, &[]);
            return Ok(());
        }
        if base_config.python_executor_detected.attempted {
            cache_stored_python_executor(
                &base_config.python_executor_detected.path,
                &base_config.python_executor_detected.leading_args,
            );
            return Ok(());
        }
        let mut updated = base_config.clone();
        ensure_auto_python_executor(&mut updated, false);
        let detected = updated.python_executor_detected.clone();
        state_mutate_config_cached(state, |config| {
            config.python_executor_detected = detected;
            Ok(())
        })?;
        Ok(())
    })();
    match result {
        Ok(()) => runtime_log_debug(format!(
            "[Python执行器] 完成 任务=启动准备 耗时毫秒={}",
            started_at.elapsed().as_millis()
        )),
        Err(err) => runtime_log_warn(format!(
            "[Python执行器] 失败 任务=启动准备 错误={err} 耗时毫秒={}",
            started_at.elapsed().as_millis()
        )),
    }
}

/// 设置页显示自动探测到的 Python 路径（只读，手填框留空时用它占位）。
#[tauri::command]
async fn python_executor_get_detected_path(state: State<'_, AppState>) -> Result<String, String> {
    let app_state = state.inner().clone();
    offload_blocking_with_error("python_executor_get_detected_path", move || {
        let config = state_read_config_cached(&app_state)?;
        Ok(config.python_executor_detected.path.trim().to_string())
    })
    .await
}

fn save_config_inner(
    config: AppConfig,
    app: &AppHandle,
    state: &AppState,
    ide_context_runtime: &IdeContextRuntime,
) -> Result<SaveConfigOutput, String> {
    if config.api_configs.is_empty() && config.api_providers.is_empty() {
        return Err("至少需要配置一个 API 供应商。".to_string());
    }
    config.redaction.compile().map_err(|error| error.to_string())?;
    let mut config = config;
    normalize_app_config(&mut config);
    remote_im_migrate_channel_private_states(&state, &mut config)?;
    let _ = ensure_default_shell_workspace_in_config(&mut config, &state);
    set_record_hotkey_probe_background_wake_enabled(config.record_background_wake_enabled);

    let base_config = state_read_config_cached(&state)?;
    let qq_scenes_changed = qq_validate_scene_changes(state, &base_config, &config)?;
    prepare_python_executor_on_save(&base_config, &mut config)?;
    // 前端带回的密钥是掩码：能对上旧值就沿用，绝不把掩码写进配置。
    merge_masked_search_engine_keys(&base_config, &mut config);
    let removed_remote_im_channels = removed_remote_im_channels(&base_config, &config);
    let provider_changed = config_provider_domain_changed(&base_config, &config);
    let shell_workspaces_changed = base_config.shell_workspaces != config.shell_workspaces;
    // 短 ID：同 id 沿用旧号，只有真正的新条目才分配新号。
    // 前端回传的配置可能不带 shortId，不能按「进来是 None 就当新配置」处理。
    match inherit_or_assign_config_short_ids(&state, &base_config, &mut config) {
        Ok(0) => {}
        Ok(count) => runtime_log_info(format!("[短ID] 完成 任务=保存配置时分配短ID 新增={count}")),
        Err(err) => runtime_log_warn(format!("[短ID] 失败 任务=保存配置时分配短ID 原因={err}")),
    }
    let main_config = config.clone();
    state_write_config_cached(&state, &main_config)?;
    if qq_scenes_changed {
        qq_refresh_scene_bindings(state, &base_config, &main_config);
    }
    if shell_workspaces_changed || qq_scenes_changed {
        mark_prompt_cache_rebuild_for_all_system_environments(&state);
    }
    let assistant_workspace_label_synced = if shell_workspaces_changed {
        sync_assistant_workspace_label_for_unarchived_conversations(
            &state,
            &base_config,
            &config,
        )?
    } else {
        0
    };
    if base_config.hotkey != main_config.hotkey {
        if let Err(err) = register_hotkey_from_config(&app, &main_config) {
            runtime_log_error(format!(
                "[系统] 召唤热键运行时注册失败，配置已保存但该热键暂不可用 热键={} 错误={}",
                main_config.hotkey,
                err
            ));
            return Err(format!(
                "Register hotkey failed: {}, config saved but hotkey inactive. err={}",
                main_config.hotkey, err
            ));
        }
    }
    if !main_config.web_access_enabled && IDE_CONTEXT_BRIDGE_STARTED.load(Ordering::SeqCst) {
        runtime_log_info(format!(
            "[系统] 配置已关闭，停止 Web 访问服务 端口={}",
            base_config.web_access_port
        ));
        tauri::async_runtime::spawn(async move {
            shutdown_web_access_server().await;
        });
    } else if main_config.web_access_enabled
        && (!base_config.web_access_enabled
            || ((base_config.web_access_port != main_config.web_access_port
                || base_config.web_access_password != main_config.web_access_password)
                && IDE_CONTEXT_BRIDGE_STARTED.load(Ordering::SeqCst)))
    {
        runtime_log_info(format!(
            "[系统] 配置已启用、端口或密码已变更，重启 Web 访问服务 旧启用={} 新启用={} 旧端口={} 新端口={}",
            base_config.web_access_enabled,
            main_config.web_access_enabled,
            base_config.web_access_port,
            main_config.web_access_port
        ));
        let app = app.clone();
        let state = state.clone();
        let ide_context_runtime = ide_context_runtime.clone();
        tauri::async_runtime::spawn(async move {
            restart_web_access_server(
                app,
                state,
                ide_context_runtime,
            )
            .await;
        });
    }
    let runtime_config = runtime_config_for_transport(&main_config);
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &runtime_config);
    // 手动保存与 config 工具 reload 走同一条重载路径：各窗口自己重新加载页面，
    // 比逐字段同步可靠得多——名单漏一个字段就静默丢一处状态，而这层名单永远补不完。
    broadcast_reload_requested(state, "save_config");
    if assistant_workspace_label_synced > 0 {
        emit_unarchived_conversation_overview_updated_from_state(&state)?;
    }
    if provider_changed {
        broadcast_sidebar_provider_changed();
    }
    stop_removed_remote_im_channel_runtimes(state.clone(), removed_remote_im_channels);
    Ok(SaveConfigOutput {
        config: runtime_config,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenaiChatAdapterInfo {
    id: String,
    label: String,
    /// 后端 RequestFormat 路由是否已支持该适配器；不支持的只作候选展示，不能直接保存使用。
    supported: bool,
}

/// 暴露 genai 内置的 chat 适配器清单（来源：AdapterKind::all()），
/// 供前端生成文本供应商协议候选，避免手工维护静态列表产生漂移。
#[tauri::command]
fn list_genai_chat_adapters() -> Vec<GenaiChatAdapterInfo> {
    genai::adapter::AdapterKind::all()
        .iter()
        .map(|kind| GenaiChatAdapterInfo {
            id: kind.as_lower_str().to_string(),
            label: kind.as_str().to_string(),
            supported: request_format_from_genai_adapter(*kind).is_some(),
        })
        .collect()
}

/// 项目 RequestFormat 中有对应 chat 变体时返回 Some；无对应路由视为暂不支持。
fn request_format_from_genai_adapter(kind: genai::adapter::AdapterKind) -> Option<RequestFormat> {
    use RequestFormat::*;
    Some(match kind {
        genai::adapter::AdapterKind::OpenAI => OpenAI,
        genai::adapter::AdapterKind::OpenAIResp => OpenAIResponses,
        genai::adapter::AdapterKind::DeepSeek => DeepSeek,
        genai::adapter::AdapterKind::Gemini => Gemini,
        genai::adapter::AdapterKind::Anthropic => Anthropic,
        genai::adapter::AdapterKind::Fireworks => Fireworks,
        genai::adapter::AdapterKind::Together => Together,
        genai::adapter::AdapterKind::Groq => Groq,
        genai::adapter::AdapterKind::Kimi | genai::adapter::AdapterKind::Moonshot => Moonshot,
        genai::adapter::AdapterKind::Mimo => Mimo,
        genai::adapter::AdapterKind::MiniMax => MiniMax,
        genai::adapter::AdapterKind::Nebius => Nebius,
        genai::adapter::AdapterKind::Xai => Xai,
        genai::adapter::AdapterKind::Zai => Zai,
        genai::adapter::AdapterKind::BigModel => BigModel,
        genai::adapter::AdapterKind::Aliyun => Aliyun,
        genai::adapter::AdapterKind::Baidu => Baidu,
        genai::adapter::AdapterKind::Cohere => Cohere,
        genai::adapter::AdapterKind::Ollama => Ollama,
        genai::adapter::AdapterKind::OllamaCloud => OllamaCloud,
        genai::adapter::AdapterKind::Vertex => Vertex,
        genai::adapter::AdapterKind::GithubCopilot => GithubCopilot,
        genai::adapter::AdapterKind::OpenCodeGo => OpenCodeGo,
        genai::adapter::AdapterKind::BedrockApi => BedrockApi,
        // 以下为 genai 新内置但项目 RequestFormat 尚无对应路由的适配器：
        // Aihubmix / QwenCloud / Omlx / OpenRouter / AtlasCloud / MiniMax(已有) /
        // BedrockSigv4(feature-gated) —— 均返回 None，仅候选展示。
        _ => return None,
    })
}

#[cfg(test)]
mod python_executor_save_tests {
    use super::*;

    #[test]
    fn save_validation_should_reject_missing_manual_python_path() {
        let base = AppConfig::default();
        let mut next = base.clone();
        next.python_executor_path = "definitely-not-a-real-python-executable-xyz".to_string();
        let err = prepare_python_executor_on_save(&base, &mut next)
            .expect_err("不存在的手填路径应拒绝保存");
        assert!(err.starts_with("Python 执行器不可用："), "err={err}");
    }

    #[test]
    fn save_validation_should_accept_existing_system_python_when_manual() {
        let probe = pai_ptc::interpreter::detect_system_python();
        if !probe.ok {
            return;
        }
        let base = AppConfig::default();
        let mut next = base.clone();
        next.python_executor_path = probe.sys_executable.clone();
        prepare_python_executor_on_save(&base, &mut next).expect("系统 Python 路径应通过校验");
        assert!(pai_ptc::interpreter::cached_python_interpreter().is_ok());
    }

    #[test]
    fn auto_detect_should_write_once_and_never_probe_again() {
        let base = AppConfig::default();
        let mut next = base.clone();
        ensure_auto_python_executor(&mut next, false);
        assert!(next.python_executor_detected.attempted, "探测过必须记下 attempted");
        let first = next.python_executor_detected.clone();

        // 第二次调用：即使路径被清空也不会重新探测，只沿用记下的结果。
        let mut again = next.clone();
        ensure_auto_python_executor(&mut again, false);
        assert_eq!(again.python_executor_detected, first);

        // 保存时探测结果不允许被调用方整份回写覆盖掉。
        let mut incoming = AppConfig::default();
        incoming.python_executor_detected = PythonExecutorDetectedConfig::default();
        prepare_python_executor_on_save(&next, &mut incoming).expect("自动探测允许保存");
        assert_eq!(incoming.python_executor_detected, first);
    }
}
