use std::str::FromStr;

const MAIN_TRAY_ID: &str = "easy-call-tray";
const FILE_READER_WINDOW_LABEL: &str = "file-reader";
const NEAR_FULLSCREEN_RESTORE_RATIO: f64 = 0.92;
const WINDOW_LAYOUT_SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

static DETACHED_CHAT_WINDOWS: OnceLock<Mutex<std::collections::HashMap<String, String>>> =
    OnceLock::new();

static CHAT_WINDOW_SIDE_EXPANSION: OnceLock<Mutex<ChatWindowSideExpansion>> = OnceLock::new();
static WINDOW_LAYOUT_STORE: OnceLock<Arc<Mutex<WindowLayoutStore>>> = OnceLock::new();
static WINDOW_LAYOUT_SAVE_SENDER: OnceLock<std::sync::mpsc::Sender<PersistedWindowLayouts>> =
    OnceLock::new();
/// 窗口移动/缩放时的脏标记队列：事件本身只丢一个 label 进来，不读几何。
static WINDOW_LAYOUT_DIRTY_SENDER: OnceLock<std::sync::mpsc::Sender<String>> = OnceLock::new();
/// 拖动的最后一帧过去这么久才落盘：拖动中每秒几十上百次事件不能每次都读几何。
const WINDOW_LAYOUT_PERSIST_DEBOUNCE: std::time::Duration =
    std::time::Duration::from_millis(400);
/// 本进程内已经应用过快照的窗口。官方 window-state 插件的口径是「状态恢复只在创建后、
/// show 前做一次」，不是每次显示都重设尺寸——反复 set_size 会把窗口从最大化状态里拽出来、
/// 让 WebView 按被请求的旧尺寸重排，最后表现为重开窗口时内容错位。
static WINDOW_LAYOUT_RESTORED_LABELS: OnceLock<Mutex<std::collections::HashSet<String>>> =
    OnceLock::new();

fn window_layout_restored_labels() -> &'static Mutex<std::collections::HashSet<String>> {
    WINDOW_LAYOUT_RESTORED_LABELS.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

fn window_layout_already_restored(label: &str) -> bool {
    window_layout_restored_labels()
        .lock()
        .map(|labels| labels.contains(label))
        .unwrap_or(false)
}

fn mark_window_layout_restored(label: &str) {
    if let Ok(mut labels) = window_layout_restored_labels().lock() {
        labels.insert(label.to_string());
    }
}

/// 窗口重建后要重新走一次恢复：新窗口的初始尺寸是配置里的默认值，不是上一次的布局。
#[cfg(target_os = "windows")]
fn clear_window_layout_restored(label: &str) {
    if let Ok(mut labels) = window_layout_restored_labels().lock() {
        labels.remove(label);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ChatWindowSideExpansion {
    left_physical: u32,
    right_physical: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhysicalWindowRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Debug)]
struct WindowLayoutStore {
    layouts: PersistedWindowLayouts,
}

fn chat_window_side_expansion() -> &'static Mutex<ChatWindowSideExpansion> {
    CHAT_WINDOW_SIDE_EXPANSION.get_or_init(|| Mutex::new(ChatWindowSideExpansion::default()))
}

fn read_chat_window_side_expansion() -> Result<ChatWindowSideExpansion, String> {
    chat_window_side_expansion()
        .lock()
        .map(|state| *state)
        .map_err(|err| format!("读取聊天窗口侧栏外扩状态失败：{err}"))
}

fn write_chat_window_side_expansion(
    update: impl FnOnce(&mut ChatWindowSideExpansion),
) -> Result<ChatWindowSideExpansion, String> {
    let mut state = chat_window_side_expansion()
        .lock()
        .map_err(|err| format!("更新聊天窗口侧栏外扩状态失败：{err}"))?;
    update(&mut state);
    Ok(*state)
}

fn calculate_chat_window_expand_target(
    window: PhysicalWindowRect,
    screen: PhysicalWindowRect,
    side: &str,
    requested_width: u32,
) -> Option<PhysicalWindowRect> {
    if requested_width == 0 {
        return None;
    }
    if side != "left" && side != "right" {
        return None;
    }
    if window.width.saturating_add(requested_width) > screen.width {
        return None;
    }
    Some(PhysicalWindowRect {
        x: if side == "left" {
            window.x.saturating_sub(requested_width as i32)
        } else {
            window.x
        },
        y: window.y,
        width: window.width.saturating_add(requested_width),
        height: window.height,
    })
}

fn calculate_chat_window_collapse_target(
    window: PhysicalWindowRect,
    side: &str,
    applied_width: u32,
) -> Option<PhysicalWindowRect> {
    if applied_width == 0 || window.width <= applied_width {
        return None;
    }
    Some(PhysicalWindowRect {
        x: if side == "left" {
            window.x.saturating_add(applied_width as i32)
        } else {
            window.x
        },
        y: window.y,
        width: window.width - applied_width,
        height: window.height,
    })
}

#[cfg(test)]
mod chat_window_side_expansion_tests {
    use super::*;

    fn rect(x: i32, width: u32) -> PhysicalWindowRect {
        PhysicalWindowRect {
            x,
            y: 40,
            width,
            height: 900,
        }
    }

    #[test]
    fn expands_left_when_full_width_fits() {
        let target = calculate_chat_window_expand_target(
            rect(500, 600),
            rect(0, 1920),
            "left",
            320,
        );
        assert_eq!(target, Some(rect(180, 920)));
    }

    #[test]
    fn keeps_current_layout_when_expanded_window_would_exceed_screen_width() {
        let target = calculate_chat_window_expand_target(
            rect(100, 1700),
            rect(0, 1920),
            "left",
            320,
        );
        assert_eq!(target, None);
    }

    #[test]
    fn allows_left_position_to_extend_past_screen_edge_when_total_width_fits() {
        let target = calculate_chat_window_expand_target(
            rect(100, 600),
            rect(0, 1920),
            "left",
            320,
        );
        assert_eq!(target, Some(rect(-220, 920)));
    }

    #[test]
    fn expands_right_without_moving_the_left_edge() {
        let target = calculate_chat_window_expand_target(
            rect(500, 600),
            rect(0, 1920),
            "right",
            320,
        );
        assert_eq!(target, Some(rect(500, 920)));
    }

    #[test]
    fn collapses_left_back_to_the_base_rect() {
        let target = calculate_chat_window_collapse_target(rect(180, 920), "left", 320);
        assert_eq!(target, Some(rect(500, 600)));
    }

    #[test]
    fn chat_window_default_size_matches_tauri_config() {
        assert_eq!(default_window_size("chat"), (618, 1000));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct PersistedWindowLayouts {
    #[serde(default)]
    windows: std::collections::HashMap<String, PersistedWindowLayout>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct PersistedWindowLayout {
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    x: Option<i32>,
    #[serde(default)]
    y: Option<i32>,
    #[serde(default)]
    maximized: bool,
}

fn window_layout_store() -> Result<Arc<Mutex<WindowLayoutStore>>, String> {
    WINDOW_LAYOUT_STORE
        .get()
        .cloned()
        .ok_or_else(|| "窗口布局内存缓存尚未初始化".to_string())
}

fn window_layouts_snapshot() -> Result<PersistedWindowLayouts, String> {
    let store = window_layout_store()?;
    store
        .lock()
        .map(|state| state.layouts.clone())
        .map_err(|err| format!("读取窗口布局内存缓存失败：{err}"))
}

fn enqueue_window_layout_save(layouts: PersistedWindowLayouts) {
    let Some(sender) = WINDOW_LAYOUT_SAVE_SENDER.get() else {
        runtime_log_debug("[系统] 保存队列尚未初始化，跳过异步写盘".to_string());
        return;
    };
    if let Err(err) = sender.send(layouts) {
        runtime_log_warn(format!("[系统] 写入异步保存队列失败：{err}"));
    }
}

fn run_window_layout_save_worker(
    state: AppState,
    receiver: std::sync::mpsc::Receiver<PersistedWindowLayouts>,
) {
    let mut pending = match receiver.recv() {
        Ok(layouts) => layouts,
        Err(_) => return,
    };
    let mut next_save_at = std::time::Instant::now() + WINDOW_LAYOUT_SAVE_INTERVAL;
    loop {
        let wait = next_save_at.saturating_duration_since(std::time::Instant::now());
        match receiver.recv_timeout(wait) {
            Ok(layouts) => pending = layouts,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if let Err(err) = state_service_save_window_layouts(&state, &pending) {
                    runtime_log_warn(format!(
                        "[系统] 异步写盘失败，将在下一轮重试 错误={err}"
                    ));
                    next_save_at = std::time::Instant::now() + WINDOW_LAYOUT_SAVE_INTERVAL;
                    continue;
                }
                next_save_at = std::time::Instant::now() + WINDOW_LAYOUT_SAVE_INTERVAL;
                match receiver.try_recv() {
                    Ok(layouts) => pending = layouts,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        pending = match receiver.recv() {
                            Ok(layouts) => layouts,
                            Err(_) => return,
                        };
                        next_save_at = std::time::Instant::now() + WINDOW_LAYOUT_SAVE_INTERVAL;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn initialize_window_layout_store(app: &AppHandle) {
    if WINDOW_LAYOUT_STORE.get().is_some() {
        return;
    }
    let state = app.state::<AppState>();
    let (layouts, repair_needed) = match state_service_get_window_layouts(state.inner()) {
        Ok(layouts) => (layouts, false),
        Err(err) => {
            runtime_log_warn(format!(
                "[系统] 读取布局失败，已使用新的内存布局 错误={err}"
            ));
            (PersistedWindowLayouts::default(), true)
        }
    };
    let initial_layouts = layouts.clone();
    let (sender, receiver) = std::sync::mpsc::channel::<PersistedWindowLayouts>();
    let store = Arc::new(Mutex::new(WindowLayoutStore {
        layouts,
    }));
    if WINDOW_LAYOUT_STORE.set(store).is_err() {
        return;
    }
    if WINDOW_LAYOUT_SAVE_SENDER.set(sender).is_err() {
        return;
    }
    if repair_needed {
        enqueue_window_layout_save(initial_layouts);
    }
    let worker_state = state.inner().clone();
    std::thread::Builder::new()
        .name("window-layout-save".to_string())
        .spawn(move || run_window_layout_save_worker(worker_state, receiver))
        .ok();
}

fn upsert_window_layout<F>(label: &str, update: F) -> Result<(), String>
where
    F: FnOnce(&mut PersistedWindowLayout),
{
    let store = window_layout_store()?;
    let snapshot = {
        let mut state = store
            .lock()
            .map_err(|err| format!("更新窗口布局内存缓存失败：{err}"))?;
        let entry = state.layouts.windows.entry(label.to_string()).or_default();
        let previous = entry.clone();
        update(entry);
        if *entry == previous {
            return Ok(());
        }
        state.layouts.clone()
    };
    enqueue_window_layout_save(snapshot);
    Ok(())
}

fn default_window_size(label: &str) -> (u32, u32) {
    match label {
        "main" => (900_u32, 900_u32),
        "chat" => (618_u32, 1000_u32),
        "archives" => (900_u32, 900_u32),
        FILE_READER_WINDOW_LABEL => (1040_u32, 760_u32),
        _ => (900_u32, 900_u32),
    }
}

fn minimum_window_size(label: &str) -> (u32, u32) {
    match label {
        "main" => (900_u32, 600_u32),
        "chat" => (520_u32, 520_u32),
        "archives" => (560_u32, 560_u32),
        FILE_READER_WINDOW_LABEL => (720_u32, 520_u32),
        _ => (520_u32, 520_u32),
    }
}

fn restore_window_minimum_size(label: &str) -> (u32, u32) {
    match label {
        "main" => (900_u32, 600_u32),
        _ => minimum_window_size(label),
    }
}

fn detached_chat_windows() -> &'static Mutex<std::collections::HashMap<String, String>> {
    DETACHED_CHAT_WINDOWS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn detached_chat_window_for_conversation(conversation_id: &str) -> Option<String> {
    let cid = conversation_id.trim();
    if cid.is_empty() {
        return None;
    }
    let guard = detached_chat_windows().lock().unwrap_or_else(|poison| {
        runtime_log_info(format!(
            "[系统] 会话到窗口映射锁已中毒，继续恢复读取 错误={}",
            poison
        ));
        poison.into_inner()
    });
    guard.get(cid).cloned()
}

fn register_detached_chat_window(conversation_id: &str, label: &str) -> Result<(), String> {
    let cid = conversation_id.trim();
    let window_label = label.trim();
    if cid.is_empty() || window_label.is_empty() {
        return Err("conversationId 和 windowLabel 不能为空".to_string());
    }
    let mut guard = detached_chat_windows()
        .lock()
        .map_err(|err| format!("锁定独立聊天窗口映射失败：{err}"))?;
    guard.insert(cid.to_string(), window_label.to_string());
    Ok(())
}

fn unregister_detached_chat_window_by_label(label: &str) -> Option<String> {
    let window_label = label.trim();
    if window_label.is_empty() {
        return None;
    }
    let mut guard = detached_chat_windows().lock().ok()?;
    let conversation_id = guard
        .iter()
        .find_map(|(conversation_id, mapped_label)| {
            if mapped_label == window_label {
                Some(conversation_id.clone())
            } else {
                None
            }
        })?;
    guard.remove(&conversation_id);
    Some(conversation_id)
}

fn focus_file_reader_window(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(FILE_READER_WINDOW_LABEL)
        .ok_or_else(|| "文件阅读窗口不存在".to_string())?;
    let _ = window.unminimize();
    let _ = window.show();
    ensure_window_visible_after_show(app, FILE_READER_WINDOW_LABEL);
    window
        .set_focus()
        .map_err(|err| format!("聚焦文件阅读窗口失败：{err}"))
}

fn emit_file_reader_open_path(app: &AppHandle, path: &str) -> Result<(), String> {
    // 只有独立文件阅读窗口消费这条事件
    match window_event_routing::emit_to_audience(
        app,
        "file-reader-open-path",
        serde_json::json!({ "path": path }),
    ) {
        window_event_routing::RouteOutcome::Delivered => Ok(()),
        window_event_routing::RouteOutcome::Undelivered => {
            Err("投递文件阅读请求失败：阅读窗口未就绪".to_string())
        }
    }
}

fn open_file_reader_window(app: &AppHandle, path: String) -> Result<String, String> {
    let normalized_path = path.trim().to_string();
    if normalized_path.is_empty() {
        return Err("path 不能为空".to_string());
    }

    if app.get_webview_window(FILE_READER_WINDOW_LABEL).is_some() {
        focus_file_reader_window(app)?;
        emit_file_reader_open_path(app, &normalized_path)?;
        return Ok(FILE_READER_WINDOW_LABEL.to_string());
    }

    schedule_file_reader_window_creation(app, normalized_path)?;
    Ok(FILE_READER_WINDOW_LABEL.to_string())
}

fn show_file_reader_window(app: &AppHandle) -> Result<String, String> {
    if app.get_webview_window(FILE_READER_WINDOW_LABEL).is_some() {
        focus_file_reader_window(app)?;
        return Ok(FILE_READER_WINDOW_LABEL.to_string());
    }

    schedule_file_reader_window_creation(app, String::new())?;
    Ok(FILE_READER_WINDOW_LABEL.to_string())
}

fn schedule_file_reader_window_creation(app: &AppHandle, path: String) -> Result<(), String> {
    let app_handle = app.clone();
    std::thread::Builder::new()
        .name("file-reader-window-create".to_string())
        .spawn(move || {
            let started_at = std::time::Instant::now();
            runtime_log_info(format!("[系统] 开始创建窗口 窗口={}", FILE_READER_WINDOW_LABEL));
            if app_handle.get_webview_window(FILE_READER_WINDOW_LABEL).is_some() {
                let _ = focus_file_reader_window(&app_handle);
                let _ = emit_file_reader_open_path(&app_handle, &path);
                return;
            }

            let encoded_path = urlencoding::encode(&path);
            let url = format!("file-reader.html?path={encoded_path}");
            let window = match attach_webview_data_directory(
                tauri::WebviewWindowBuilder::new(
                    &app_handle,
                    FILE_READER_WINDOW_LABEL,
                    tauri::WebviewUrl::App(url.into()),
                )
                .title("PAI - 文件阅读")
                .inner_size(1040.0, 760.0)
                .min_inner_size(720.0, 520.0)
                .resizable(true)
                .decorations(false)
                .shadow(true)
                .visible(false),
                webview_data_directory(&app_handle),
            )
            .build()
            {
                Ok(window) => window,
                Err(err) => {
                    runtime_log_error(format!(
                        "[系统] 创建失败 窗口={} 错误={}",
                        FILE_READER_WINDOW_LABEL,
                        err
                    ));
                    return;
                }
            };

            if let Err(err) = apply_window_layout_before_show(&app_handle, FILE_READER_WINDOW_LABEL) {
                runtime_log_error(format!(
                    "[系统] 应用窗口布局失败 窗口={} 错误={}",
                    FILE_READER_WINDOW_LABEL,
                    err
                ));
            }
            #[cfg(target_os = "windows")]
            webview_health::attach_webview_process_failed_monitor(&window, &app_handle);
            let _ = window.unminimize();
            let _ = window.show();
            ensure_window_visible_after_show(&app_handle, FILE_READER_WINDOW_LABEL);
            let _ = window.set_focus();
            runtime_log_info(format!(
                "[系统] 窗口已显示 窗口={} 耗时={}",
                FILE_READER_WINDOW_LABEL,
                started_at.elapsed().as_millis()
            ));
        })
        .map(|_| ())
        .map_err(|err| format!("调度创建文件阅读窗口失败：{err}"))
}

fn monitor_logical_size(monitor: &tauri::Monitor) -> tauri::LogicalSize<f64> {
    monitor
        .size()
        .to_logical::<f64>(monitor.scale_factor().max(0.1))
}

fn default_window_size_for_monitor(label: &str, monitor: &tauri::Monitor) -> (u32, u32) {
    let fallback = default_window_size(label);
    if matches!(label, "chat") {
        return fallback;
    }
    let logical = monitor_logical_size(monitor);
    let min_side = logical.width.min(logical.height);
    if !min_side.is_finite() || min_side <= 1.0 {
        return fallback;
    }
    let target = (min_side * 0.8).round().max(1.0) as u32;
    (target, target)
}

fn logical_to_physical_px(value: u32, scale_factor: f64) -> i32 {
    ((value as f64) * scale_factor.max(0.1)).round() as i32
}

fn preferred_window_monitor(window: &tauri::WebviewWindow) -> Option<tauri::Monitor> {
    if let Ok(Some(monitor)) = window.primary_monitor() {
        return Some(monitor);
    }
    if let Some(monitor) = window
        .available_monitors()
        .ok()
        .and_then(|mut monitors| monitors.drain(..).next())
    {
        return Some(monitor);
    }
    window.current_monitor().ok().flatten()
}

fn resolved_window_size_for_monitor(
    label: &str,
    monitor: &tauri::Monitor,
    width: Option<u32>,
    height: Option<u32>,
) -> (u32, u32) {
    let (default_width, default_height) = default_window_size_for_monitor(label, monitor);
    let (min_width, min_height) = minimum_window_size(label);
    let (restore_min_width, restore_min_height) = restore_window_minimum_size(label);
    let monitor_logical = monitor_logical_size(monitor);
    let max_width = monitor_logical.width.max(1.0).round() as u32;
    let max_height = monitor_logical.height.max(1.0).round() as u32;
    let target_width = width.unwrap_or(default_width);
    let target_height = height.unwrap_or(default_height);
    (
        target_width
            .max(restore_min_width.min(max_width))
            .max(min_width.min(max_width))
            .min(max_width),
        target_height
            .max(restore_min_height.min(max_height))
            .max(min_height.min(max_height))
            .min(max_height),
    )
}

fn window_size_is_near_fullscreen(width: u32, height: u32, monitor: &tauri::Monitor) -> bool {
    let monitor_logical = monitor_logical_size(monitor);
    if !monitor_logical.width.is_finite() || !monitor_logical.height.is_finite() {
        return false;
    }
    if monitor_logical.width <= 1.0 || monitor_logical.height <= 1.0 {
        return false;
    }
    let width_ratio = width as f64 / monitor_logical.width;
    let height_ratio = height as f64 / monitor_logical.height;
    width_ratio >= NEAR_FULLSCREEN_RESTORE_RATIO && height_ratio >= NEAR_FULLSCREEN_RESTORE_RATIO
}

fn saved_window_layout_is_near_fullscreen(
    label: &str,
    monitor: &tauri::Monitor,
) -> bool {
    let Ok(layouts) = window_layouts_snapshot() else {
        return false;
    };
    let Some(saved) = layouts.windows.get(label) else {
        return false;
    };
    let (Some(width), Some(height)) = (saved.width, saved.height) else {
        return false;
    };
    window_size_is_near_fullscreen(width, height, monitor)
}

fn webview_window_inner_size_logical(
    window: &tauri::WebviewWindow,
) -> Result<(u32, u32), String> {
    let inner_size = window
        .inner_size()
        .map_err(|err| format!("Read window inner size failed: {err}"))?;
    let scale_factor = window
        .scale_factor()
        .map_err(|err| format!("Read window scale factor failed: {err}"))?;
    let inner_size_logical = inner_size.to_logical::<f64>(scale_factor.max(0.1));
    Ok((
        inner_size_logical.width.round().max(1.0) as u32,
        inner_size_logical.height.round().max(1.0) as u32,
    ))
}

fn apply_physical_window_rect(
    window: &tauri::WebviewWindow,
    current: PhysicalWindowRect,
    target: PhysicalWindowRect,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        };

        let hwnd = window
            .hwnd()
            .map_err(|err| format!("读取聊天窗口句柄失败：{err}"))?;
        let outer_size = window
            .outer_size()
            .map_err(|err| format!("读取聊天窗口外框尺寸失败：{err}"))?;
        let width_delta = target.width as i64 - current.width as i64;
        let height_delta = target.height as i64 - current.height as i64;
        let target_outer_width = (outer_size.width as i64 + width_delta).max(1) as i32;
        let target_outer_height = (outer_size.height as i64 + height_delta).max(1) as i32;
        let ok = unsafe {
            SetWindowPos(
                hwnd.0,
                std::ptr::null_mut(),
                target.x,
                target.y,
                target_outer_width,
                target_outer_height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        };
        if ok == 0 {
            return Err("原子调整聊天窗口位置和尺寸失败".to_string());
        }
        return Ok(());
    }

    #[cfg(not(target_os = "windows"))]
    let position_changed = current.x != target.x || current.y != target.y;
    #[cfg(not(target_os = "windows"))]
    if position_changed {
        window
            .set_position(Position::Physical(PhysicalPosition::new(target.x, target.y)))
            .map_err(|err| format!("调整聊天窗口位置失败：{err}"))?;
    }
    #[cfg(not(target_os = "windows"))]
    if current.width != target.width || current.height != target.height {
        if let Err(err) = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            target.width,
            target.height,
        ))) {
            if position_changed {
                let _ = window.set_position(Position::Physical(PhysicalPosition::new(
                    current.x,
                    current.y,
                )));
            }
            return Err(format!("调整聊天窗口尺寸失败：{err}"));
        }
    }
    #[cfg(not(target_os = "windows"))]
    Ok(())
}

fn current_physical_window_rect(
    window: &tauri::WebviewWindow,
) -> Result<PhysicalWindowRect, String> {
    let position = window
        .outer_position()
        .map_err(|err| format!("读取聊天窗口位置失败：{err}"))?;
    let size = window
        .inner_size()
        .map_err(|err| format!("读取聊天窗口内容尺寸失败：{err}"))?;
    Ok(PhysicalWindowRect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    })
}

fn current_monitor_bounds(window: &tauri::WebviewWindow) -> Result<PhysicalWindowRect, String> {
    let monitor = window
        .current_monitor()
        .map_err(|err| format!("读取聊天窗口所在显示器失败：{err}"))?
        .ok_or_else(|| "未找到聊天窗口所在显示器".to_string())?;
    Ok(PhysicalWindowRect {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width,
        height: monitor.size().height,
    })
}

#[tauri::command]
fn set_chat_window_side_expanded(
    app: AppHandle,
    window: tauri::Window,
    side: String,
    expanded: bool,
    width_physical: u32,
) -> Result<bool, String> {
    if window.label() != "chat" || (side != "left" && side != "right") {
        return Ok(false);
    }
    let webview = app
        .get_webview_window(window.label())
        .ok_or_else(|| "未找到聊天窗口".to_string())?;
    let maximized = webview
        .is_maximized()
        .map_err(|err| format!("读取聊天窗口最大化状态失败：{err}"))?;
    let previous_state = read_chat_window_side_expansion()?;
    let previous_width = if side == "left" {
        previous_state.left_physical
    } else {
        previous_state.right_physical
    };

    if expanded {
        if maximized || previous_width > 0 {
            return Ok(previous_width > 0);
        }
        let current = current_physical_window_rect(&webview)?;
        let screen_bounds = current_monitor_bounds(&webview)?;
        let requested_width = width_physical.max(1);
        let Some(target) = calculate_chat_window_expand_target(
            current,
            screen_bounds,
            &side,
            requested_width,
        ) else {
            return Ok(false);
        };
        write_chat_window_side_expansion(|state| {
            if side == "left" {
                state.left_physical = requested_width;
            } else {
                state.right_physical = requested_width;
            }
        })?;
        if let Err(err) = apply_physical_window_rect(&webview, current, target) {
            let _ = write_chat_window_side_expansion(|state| *state = previous_state);
            return Err(err);
        }
        persist_window_layout_snapshot(&app, "chat")?;
        return Ok(true);
    }

    if previous_width == 0 {
        return Ok(false);
    }
    write_chat_window_side_expansion(|state| {
        if side == "left" {
            state.left_physical = 0;
        } else {
            state.right_physical = 0;
        }
    })?;
    if maximized {
        return Ok(false);
    }
    let current = current_physical_window_rect(&webview)?;
    let Some(target) = calculate_chat_window_collapse_target(current, &side, previous_width) else {
        let _ = write_chat_window_side_expansion(|state| *state = previous_state);
        return Err("聊天窗口侧栏外扩尺寸无效，无法收回".to_string());
    };
    if let Err(err) = apply_physical_window_rect(&webview, current, target) {
        let _ = write_chat_window_side_expansion(|state| *state = previous_state);
        return Err(err);
    }
    persist_window_layout_snapshot(&app, "chat")?;
    Ok(true)
}

fn current_window_size_is_near_fullscreen(
    window: &tauri::WebviewWindow,
    monitor: &tauri::Monitor,
) -> bool {
    webview_window_inner_size_logical(window)
        .map(|(width, height)| window_size_is_near_fullscreen(width, height, monitor))
        .unwrap_or(false)
}

fn window_rect_is_visible_on_any_monitor(
    monitors: &[tauri::Monitor],
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> bool {
    let right = x.saturating_add(width as i32);
    let bottom = y.saturating_add(height as i32);
    monitors.iter().any(|monitor| {
        let monitor_x = monitor.position().x;
        let monitor_y = monitor.position().y;
        let monitor_right = monitor_x.saturating_add(monitor.size().width as i32);
        let monitor_bottom = monitor_y.saturating_add(monitor.size().height as i32);
        let visible_width = (right.min(monitor_right) - x.max(monitor_x)).max(0);
        let visible_height = (bottom.min(monitor_bottom) - y.max(monitor_y)).max(0);
        visible_width >= 80 && visible_height >= 80
    })
}

fn position_window_on_monitor(
    window: &tauri::WebviewWindow,
    label: &str,
    monitor: &tauri::Monitor,
    width: Option<u32>,
    height: Option<u32>,
) {
    let (resolved_width, resolved_height) =
        resolved_window_size_for_monitor(label, monitor, width, height);
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
        resolved_width as f64,
        resolved_height as f64,
    )));
    let margin = 24_i32;
    let resolved_width_physical = logical_to_physical_px(resolved_width, monitor.scale_factor());
    let x = monitor.position().x + monitor.size().width as i32 - resolved_width_physical - margin;
    let y = monitor.position().y + margin;
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

fn restore_window_to_default_drag_size(
    window: &tauri::WebviewWindow,
    label: &str,
    monitor: &tauri::Monitor,
) -> Result<(), String> {
    let outer_position = window
        .outer_position()
        .map_err(|err| format!("Read window outer position failed: {err}"))?;
    let outer_size = window
        .outer_size()
        .map_err(|err| format!("Read window outer size failed: {err}"))?;
    let cursor_position = window
        .cursor_position()
        .map_err(|err| format!("Read cursor position failed: {err}"))?;
    let (resolved_width, resolved_height) =
        resolved_window_size_for_monitor(label, monitor, None, None);
    let resolved_width_physical = logical_to_physical_px(resolved_width, monitor.scale_factor());
    let cursor_offset_x = (cursor_position.x - outer_position.x as f64)
        .clamp(0.0, outer_size.width.max(1) as f64);
    let cursor_anchor_ratio = if outer_size.width > 0 {
        (cursor_offset_x / outer_size.width as f64).clamp(0.15, 0.85)
    } else {
        0.5
    };
    let cursor_offset_y = (cursor_position.y - outer_position.y as f64).clamp(12.0, 48.0);
    let monitor_left = monitor.position().x;
    let monitor_top = monitor.position().y;
    let monitor_right = monitor_left.saturating_add(monitor.size().width as i32);
    let max_x = monitor_right.saturating_sub(resolved_width_physical);
    let target_x =
        (cursor_position.x.round() as i32) - (resolved_width_physical as f64 * cursor_anchor_ratio).round() as i32;
    let clamped_x = target_x.clamp(monitor_left, max_x.max(monitor_left));
    let target_y = (cursor_position.y.round() as i32) - cursor_offset_y.round() as i32;
    let clamped_y = target_y.max(monitor_top);

    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
        resolved_width as f64,
        resolved_height as f64,
    )));
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(
        clamped_x, clamped_y,
    )));
    Ok(())
}

fn ensure_window_visible_after_show(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    if monitors.is_empty() {
        return;
    }
    let Ok(position) = window.outer_position() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    if window_rect_is_visible_on_any_monitor(
        &monitors,
        position.x,
        position.y,
        size.width,
        size.height,
    ) {
        return;
    }
    let Some(monitor) = preferred_window_monitor(&window) else {
        return;
    };
    position_window_on_monitor(&window, label, &monitor, None, None);
}

fn apply_window_layout_before_show(app: &AppHandle, label: &str) -> Result<(), String> {
    // 官方 window-state 的做法是「创建后、show 前恢复一次」，之后不再动窗口尺寸。
    // 我们这里是 hide/show 复用窗口，早期实现每次 show 都重设一遍，等于每开一次窗口就把
    // 最大化状态拽掉一次；现在对齐成进程内只恢复一次，后续 show 只负责 unminimize + show。
    if window_layout_already_restored(label) {
        runtime_log_info(format!("[系统] 本进程已恢复过，跳过尺寸恢复 标签={label}"));
        return Ok(());
    }
    let result = apply_window_layout_once(app, label);
    if result.is_ok() {
        mark_window_layout_restored(label);
    }
    result
}

fn apply_window_layout_once(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    let (min_width, min_height) = minimum_window_size(label);
    let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(
        min_width as f64,
        min_height as f64,
    ))));
    // 已经最大化的窗口不要再 set_size / set_position。
    // 对 maximized 窗口调 SetWindowPos 只是把窗口尺寸临时改掉再被最大化覆盖，
    // WebView2 会照着那个被请求的旧尺寸重排一次；随后的 maximize 因为「已最大化」不产生新的
    // WM_SIZE，视口就停在错误尺寸上——表现是最大化状态下重开设置窗，内容边缘错位、右侧空一块，
    // 手动拖一下窗口才恢复。尺寸恢复本来就该只在非最大化状态下做。
    if matches!(window.is_maximized(), Ok(true)) {
        runtime_log_info(format!(
            "[系统] 跳过尺寸恢复 标签={label} 当前已最大化"
        ));
        return Ok(());
    }
    let layouts = window_layouts_snapshot()?;
    let saved = layouts.windows.get(label);
    let fallback_monitor = preferred_window_monitor(&window);
    match saved {
        Some(saved) => runtime_log_info(format!(
            "[系统] 快照 标签={label} 宽={} 高={} 横坐标={} 纵坐标={} 最大化={} 显示器={}",
            saved.width.map(|value| value.to_string()).unwrap_or_else(|| "无".to_string()),
            saved.height.map(|value| value.to_string()).unwrap_or_else(|| "无".to_string()),
            saved.x.map(|value| value.to_string()).unwrap_or_else(|| "无".to_string()),
            saved.y.map(|value| value.to_string()).unwrap_or_else(|| "无".to_string()),
            saved.maximized,
            fallback_monitor
                .as_ref()
                .map(|monitor| format!(
                    "{}x{}@{:.2}",
                    monitor.size().width,
                    monitor.size().height,
                    monitor.scale_factor()
                ))
                .unwrap_or_else(|| "none".to_string()),
        )),
        None => runtime_log_info(format!("[系统] 无快照 标签={label}")),
    }

    if let Some(saved) = saved {
        if let Some(monitor) = fallback_monitor.as_ref() {
            let preferred_width = saved.width;
            let preferred_height = saved.height;
            let (resolved_width, resolved_height) =
                resolved_window_size_for_monitor(label, monitor, preferred_width, preferred_height);
            // 历史快照可能把最大化尺寸当成普通尺寸存了下来（无边框窗口上 is_maximized() 不可靠）。
            // 这种尺寸按普通窗口 set_size 会让 outer 带边框扩张、比屏幕可用区还大，
            // 所以直接走最大化：不溢出屏幕，并且下次保存会被记成 maximized。
            if !saved.maximized
                && window_size_is_near_fullscreen(resolved_width, resolved_height, monitor)
            {
                runtime_log_info(format!(
                    "[系统] 快照尺寸接近全屏，改为最大化而不是设置尺寸 标签={label} 尺寸={resolved_width}x{resolved_height}"
                ));
                let _ = window.maximize();
                return Ok(());
            }
            let resolved_width_physical =
                logical_to_physical_px(resolved_width, monitor.scale_factor()) as u32;
            let resolved_height_physical =
                logical_to_physical_px(resolved_height, monitor.scale_factor()) as u32;
            runtime_log_info(format!(
                "[系统] 解析后设置尺寸 标签={label} 请求={resolved_width}x{resolved_height}(逻辑) 物理={resolved_width_physical}x{resolved_height_physical}"
            ));
            let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                resolved_width as f64,
                resolved_height as f64,
            )));
            if let (Some(x), Some(y)) = (saved.x, saved.y) {
                let monitors = window.available_monitors().unwrap_or_default();
                if !monitors.is_empty()
                    && window_rect_is_visible_on_any_monitor(
                        &monitors,
                        x,
                        y,
                        resolved_width_physical,
                        resolved_height_physical,
                    )
                {
                    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
                } else {
                    position_window_on_monitor(
                        &window,
                        label,
                        monitor,
                        Some(resolved_width),
                        Some(resolved_height),
                    );
                }
            } else {
                position_window_on_monitor(
                    &window,
                    label,
                    monitor,
                    Some(resolved_width),
                    Some(resolved_height),
                );
            }
        } else {
            if let (Some(width), Some(height)) = (saved.width, saved.height) {
                let (restore_min_width, restore_min_height) = restore_window_minimum_size(label);
                let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                    width.max(restore_min_width) as f64,
                    height.max(restore_min_height) as f64,
                )));
            } else {
                let (width, height) = default_window_size(label);
                let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                    width as f64,
                    height as f64,
                )));
            }
        }
        if saved.maximized {
            runtime_log_info(format!("[系统] 快照要求最大化 标签={label}"));
            let _ = window.maximize();
        }
        return Ok(());
    }

    if let Some(monitor) = fallback_monitor.as_ref() {
        position_window_on_monitor(&window, label, monitor, None, None);
    }
    Ok(())
}

/// 保存布局前校验可见性：若 x/y 不在任何显示器可见范围内，改写为主屏内兜底坐标，
/// 避免离屏坐标（如副屏拔除后的残留 -32000,-32000）被持久化。
/// 可见性校验与居中均使用待持久化尺寸对应的物理尺寸（width_physical/height_physical），
/// 与 apply_window_layout_before_show 恢复路径的尺寸转换规则保持一致；
/// 不能内部读 window.outer_size()——它包含 expansion，与待持久化的基础布局不一致。
fn fallback_visible_position(
    window: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    width_physical: u32,
    height_physical: u32,
) -> (i32, i32) {
    let Ok(monitors) = window.available_monitors() else {
        return (x, y);
    };
    if monitors.is_empty() {
        return (x, y);
    }
    if window_rect_is_visible_on_any_monitor(
        &monitors,
        x,
        y,
        width_physical,
        height_physical,
    ) {
        return (x, y);
    }
    let Some(monitor) = preferred_window_monitor(window) else {
        return (x, y);
    };
    let monitor_x = monitor.position().x;
    let monitor_y = monitor.position().y;
    let center_x = monitor_x + (monitor.size().width as i32 - width_physical as i32) / 2;
    let center_y = monitor_y + (monitor.size().height as i32 - height_physical as i32) / 2;
    (center_x.max(monitor_x), center_y.max(monitor_y))
}

fn persist_window_layout_snapshot(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    let maximized = {
        let reported = window
            .is_maximized()
            .map_err(|err| format!("Read window maximized state failed: {err}"))?;
        // 无边框窗口调 maximize() 之后 is_maximized() 可能仍返回 false，而尺寸已经等于
        // 显示器可用区。这种尺寸绝不能当普通尺寸存：它比最大化区域还大一圈时
        // （outer 带边框扩张，会溢出屏幕），下次 show 前 set_size 会把窗口撑到比最大化还大。
        let near_fullscreen = preferred_window_monitor(&window)
            .map(|monitor| current_window_size_is_near_fullscreen(&window, &monitor))
            .unwrap_or(false);
        if !reported && near_fullscreen {
            runtime_log_info(format!(
                "[系统] 最大化=false 但尺寸接近全屏，按最大化记账 标签={label}"
            ));
        }
        reported || near_fullscreen
    };
    let size_and_position = if maximized {
        None
    } else {
        let (mut width, height) = webview_window_inner_size_logical(&window)?;
        let outer_pos = window
            .outer_position()
            .map_err(|err| format!("Read window outer position failed: {err}"))?;
        let scale_factor = window
            .scale_factor()
            .map_err(|err| format!("Read window scale factor failed: {err}"))?
            .max(0.1);
        let mut x = outer_pos.x;
        if label == "chat" {
            let expansion = read_chat_window_side_expansion()?;
            let expanded_logical_width = (((expansion.left_physical as u64
                + expansion.right_physical as u64) as f64)
                / scale_factor)
                .round()
                .max(0.0) as u32;
            width = width.saturating_sub(expanded_logical_width).max(1);
            x = x.saturating_add(expansion.left_physical as i32);
        }
        // 用待持久化的 width/height（已扣除 expansion）转物理尺寸做可见性校验，
        // 与 apply_window_layout_before_show 恢复路径的尺寸口径一致。
        let width_physical = logical_to_physical_px(width, scale_factor) as u32;
        let height_physical = logical_to_physical_px(height, scale_factor) as u32;
        let (x, y) =
            fallback_visible_position(&window, x, outer_pos.y, width_physical, height_physical);
        Some((width, height, x, y))
    };

    let upsert_result = upsert_window_layout(label, |entry| {
        if let Some((width, height, x, y)) = size_and_position {
            entry.width = Some(width);
            entry.height = Some(height);
            entry.x = Some(x);
            entry.y = Some(y);
        }
        entry.maximized = maximized;
    });
    upsert_result
}

/// 为单个窗口注册布局持久化监听（大小/位置/关闭/销毁时写快照）
fn attach_window_layout_persistence_for(
    window: &tauri::WebviewWindow,
    app: &AppHandle,
    label: &str,
) {
    let app_handle = app.clone();
    let label = label.to_string();
    let _ = window.on_window_event(move |event| match event {
        // 拖动与缩放期间这两个事件按帧连续触发，每次都完整读一遍窗口几何要枚举显示器两三遍，
        // 会把事件线程塞满，表现为「拖窗口很卡、但不拖别的程序就没事」。这里只记脏标记。
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
            mark_window_layout_dirty(&label);
        }
        tauri::WindowEvent::CloseRequested { .. } => {
            if let Err(err) = persist_window_layout_snapshot(&app_handle, &label) {
                runtime_log_error(format!(
                    "[系统] 持久化窗口布局失败 标签={} 错误={}",
                    label.trim(),
                    err
                ));
            }
        }
        tauri::WindowEvent::Destroyed => {
            if let Err(err) = persist_window_layout_snapshot(&app_handle, &label) {
                runtime_log_error(format!(
                    "[系统] 持久化窗口布局失败 标签={} 错误={}",
                    label.trim(),
                    err
                ));
            }
        }
        _ => {}
    });
}

/// 记一次「这个窗口的几何变了」。只发 label，不读窗口状态。
fn mark_window_layout_dirty(label: &str) {
    let Some(sender) = WINDOW_LAYOUT_DIRTY_SENDER.get() else {
        return;
    };
    let _ = sender.send(label.to_string());
}

fn start_window_layout_persist_debouncer(app: &AppHandle) {
    if WINDOW_LAYOUT_DIRTY_SENDER.get().is_some() {
        return;
    }
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    if WINDOW_LAYOUT_DIRTY_SENDER.set(sender).is_err() {
        return;
    }
    let app_handle = app.clone();
    std::thread::spawn(move || run_window_layout_dirty_worker(app_handle, receiver));
}

/// 尾随防抖：一批窗口事件只在最后一次过去 400ms 后落一次盘，
/// 拖动过程中不会有任何一次几何读取落在事件线程上。
fn run_window_layout_dirty_worker(
    app: AppHandle,
    receiver: std::sync::mpsc::Receiver<String>,
) {
    let mut pending = Vec::<String>::new();
    loop {
        let Ok(first) = receiver.recv() else {
            return;
        };
        pending.push(first);
        loop {
            // 每来一条事件都重新等 400ms：要的是「最后一次事件之后」再落盘。
            match receiver.recv_timeout(WINDOW_LAYOUT_PERSIST_DEBOUNCE) {
                Ok(label) => pending.push(label),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        pending.sort();
        pending.dedup();
        for label in pending.drain(..) {
            if let Err(err) = persist_window_layout_snapshot(&app, &label) {
                runtime_log_error(format!(
                    "[系统] 持久化窗口布局失败 标签={} 错误={}",
                    label.trim(),
                    err
                ));
            }
        }
    }
}

fn attach_window_layout_persistence(app: &AppHandle) {
    start_window_layout_persist_debouncer(app);
    for label in ["main", "chat", "archives"] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        attach_window_layout_persistence_for(&window, app, label);
    }
}

fn sync_default_tray_icon(app: &AppHandle) -> Result<(), String> {
    let tray = app
        .tray_by_id(MAIN_TRAY_ID)
        .ok_or_else(|| "Tray icon not found".to_string())?;

    tray
        .set_icon(app.default_window_icon().cloned())
        .map_err(|err| format!("Set tray icon failed: {err}"))
}

/// 排查「窗口重新打开后尺寸不对」用：把某一刻的窗口几何状态整条打出来。
/// 覆盖最大化标记、外层/内层尺寸、坐标、缩放因子与所在显示器，缺一项都判断不了是
/// 布局恢复算错了，还是 WebView 视口没跟上。
fn log_window_geometry(stage: &str, label: &str, window: &tauri::WebviewWindow) {
    let maximized = window.is_maximized().unwrap_or(false);
    let (outer_w, outer_h) = window
        .outer_size()
        .map(|size| (size.width, size.height))
        .unwrap_or((0, 0));
    let (inner_w, inner_h) = window
        .inner_size()
        .map(|size| (size.width, size.height))
        .unwrap_or((0, 0));
    let (pos_x, pos_y) = window
        .outer_position()
        .map(|pos| (pos.x, pos.y))
        .unwrap_or((0, 0));
    let scale = window.scale_factor().unwrap_or(0.0);
    let (monitor_w, monitor_h, monitor_scale) = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|monitor| (monitor.size().width, monitor.size().height, monitor.scale_factor()))
        .unwrap_or((0, 0, 0.0));
    runtime_log_info(format!(
        "[系统] {stage} 标签={label} 最大化={maximized} 外框={outer_w}x{outer_h} 内框={inner_w}x{inner_h} 位置=({pos_x}, {pos_y}) 缩放={scale:.2} 显示器={monitor_w}x{monitor_h}@{monitor_scale:.2}"
    ));
}

fn show_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let chat_side_expanded = label == "chat"
        && read_chat_window_side_expansion()
            .map(|state| state.left_physical > 0 || state.right_physical > 0)
            .unwrap_or(false);
    if let Some(window) = app.get_webview_window(label) {
        log_window_geometry("显示前", label, &window);
    }
    if !chat_side_expanded {
        apply_window_layout_before_show(app, label)?;
    }
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    log_window_geometry("布局恢复后-show前", label, &window);

    let _ = window.unminimize();
    let _ = window.show();
    ensure_window_visible_after_show(app, label);
    let _ = window.set_focus();
    log_window_geometry("show后", label, &window);
    Ok(())
}

// ==================== WebView2 数据目录 ====================

/// WebView2 用户数据目录，跟随 `app_root`：`<app_root>/webview`。
///
/// 不指定时 Tauri 会退到 `%LOCALAPPDATA%\<identifier>`，而 dev 与便携版的
/// identifier 相同、落到的是同一份目录；两个实例同时开着，后建的 WebView2
/// 环境会把先占着的那个实例的浏览器进程挤掉（多个窗口同一秒 exit_code=2）。
/// 按 `app_root` 分开之后两边各用各的目录，互不相干。
///
/// 同一进程内所有窗口必须用同一个值：WebView2 环境按目录建，混用会让不同
/// 窗口落进不同环境。
fn webview_data_directory(app: &AppHandle) -> Option<std::path::PathBuf> {
    static WEBVIEW_DATA_DIRECTORY: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    WEBVIEW_DATA_DIRECTORY
        .get_or_init(|| {
            let data_path = app.state::<AppState>().data_path.clone();
            let dir = app_root_from_data_path(&data_path).join("webview");
            if let Err(err) = std::fs::create_dir_all(&dir) {
                runtime_log_error(format!(
                    "[系统] WebView 数据目录创建失败 目录={} 错误={err}",
                    dir.display()
                ));
                return None;
            }
            runtime_log_info(format!("[系统] WebView 数据目录：{}", dir.display()));
            Some(dir)
        })
        .clone()
}

/// 给建窗器挂上 WebView2 数据目录。macOS 的 WKWebView 没有这个参数，
/// 原样返回，走 Tauri 默认数据存储。
fn attach_webview_data_directory<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
    data_directory: Option<std::path::PathBuf>,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        if let Some(dir) = data_directory {
            return builder.data_directory(dir);
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = data_directory;
    }
    builder
}

/// 按 tauri.conf.json 的声明创建主窗口（main / chat / archives）。
/// 配置里这些窗口带 `"create": false`，Tauri 不再自己建：只有走建窗器这条
/// 路径才能指定 WebView2 数据目录，Tauri 内置的创建路径不接受该参数。
fn create_configured_windows(app: &AppHandle) -> Result<(), String> {
    let data_directory = webview_data_directory(app);
    for config in app.config().app.windows.clone() {
        if app.get_webview_window(&config.label).is_some() {
            continue;
        }
        let builder = tauri::WebviewWindowBuilder::from_config(app, &config)
            .map_err(|err| format!("构建窗口失败：label={}，error={err}", config.label))?;
        attach_webview_data_directory(builder, data_directory.clone())
            .build()
            .map_err(|err| format!("创建窗口失败：label={}，error={err}", config.label))?;
        runtime_log_info(format!("[系统] 窗口已创建 窗口={}", config.label));
    }
    Ok(())
}

/// 重载窗口内的 WebView：渲染进程死亡或持续无响应后的最小恢复动作。
#[cfg(target_os = "windows")]
fn reload_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    window
        .reload()
        .map_err(|err| format!("Reload window '{label}' failed: {err}"))
}

/// 统一窗口重建入口：销毁后按 tauri.conf.json 的声明重建，并重新挂载布局
/// 持久化、关闭语义与 WebView2 进程失败监控。浏览器进程退出后旧 COM 引用
/// 全部失效，只有重建能恢复；重建会丢失页面内状态，因此排在重载之后使用。
/// 运行日志、文件阅读这类动态创建的窗口不在配置中，退化为重载。
#[cfg(target_os = "windows")]
fn rebuild_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == label)
        .cloned()
    else {
        runtime_log_warn(format!(
            "[系统] 窗口未在配置中声明，无法重建，退化为重载 窗口={label}"
        ));
        return reload_window(app, label);
    };

    if let Some(existing) = app.get_webview_window(label) {
        existing
            .destroy()
            .map_err(|err| format!("销毁窗口失败：label={label}，error={err}"))?;
    }

    let builder = tauri::WebviewWindowBuilder::from_config(app, &config)
        .map_err(|err| format!("构建窗口失败：label={label}，error={err}"))?;
    let window = attach_webview_data_directory(builder, webview_data_directory(app))
        .build()
        .map_err(|err| format!("重建窗口失败：label={label}，error={err}"))?;

    attach_window_layout_persistence_for(&window, app, label);
    install_hide_on_close(&window, app);
    webview_health::attach_webview_process_failed_monitor(&window, app);

    // 重建出来的是全新窗口，初始尺寸来自配置而不是上次布局，所以要重新走一次恢复。
    clear_window_layout_restored(label);
    apply_window_layout_before_show(app, label)?;
    let _ = window.unminimize();
    let _ = window.show();
    ensure_window_visible_after_show(app, label);
    let _ = window.set_focus();
    Ok(())
}

fn toggle_window_maximize_with_default_restore(
    app: &AppHandle,
    label: &str,
) -> Result<bool, String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    let was_maximized = window
        .is_maximized()
        .map_err(|err| format!("Read window maximized state failed: {err}"))?;
    if !was_maximized {
        window
            .maximize()
            .map_err(|err| format!("Maximize window failed: {err}"))?;
        let maximized = window
            .is_maximized()
            .map_err(|err| format!("Read window maximized state failed: {err}"))?;
        return Ok(maximized);
    }

    let restore_monitor = preferred_window_monitor(&window);
    let saved_layout_near_fullscreen = restore_monitor
        .as_ref()
        .map(|monitor| saved_window_layout_is_near_fullscreen(label, monitor))
        .unwrap_or(false);
    window
        .unmaximize()
        .map_err(|err| format!("Restore window failed: {err}"))?;
    let restored_near_fullscreen = restore_monitor
        .as_ref()
        .map(|monitor| current_window_size_is_near_fullscreen(&window, monitor))
        .unwrap_or(false);
    if saved_layout_near_fullscreen || restored_near_fullscreen {
        if let Some(monitor) = restore_monitor.as_ref() {
            position_window_on_monitor(&window, label, monitor, None, None);
            let _ = persist_window_layout_snapshot(app, label);
        }
    }
    let maximized = window
        .is_maximized()
        .map_err(|err| format!("Read window maximized state failed: {err}"))?;
    Ok(maximized)
}

fn start_window_drag_with_default_restore(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    let was_maximized = window
        .is_maximized()
        .map_err(|err| format!("Read window maximized state failed: {err}"))?;
    let restore_monitor = preferred_window_monitor(&window);
    let should_restore_default_size = if was_maximized {
        true
    } else {
        restore_monitor
            .as_ref()
            .map(|monitor| current_window_size_is_near_fullscreen(&window, monitor))
            .unwrap_or(false)
    };

    if should_restore_default_size {
        if was_maximized {
            window
                .unmaximize()
                .map_err(|err| format!("Restore window failed: {err}"))?;
        }
        if let Some(monitor) = restore_monitor.as_ref() {
            restore_window_to_default_drag_size(&window, label, monitor)?;
            let _ = persist_window_layout_snapshot(app, label);
        }
    }

    window
        .start_dragging()
        .map_err(|err| format!("Start dragging window failed: {err}"))
}

fn toggle_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' not found"))?;
    let visible = window
        .is_visible()
        .map_err(|err| format!("Check window visibility failed: {err}"))?;
    let focused = window
        .is_focused()
        .map_err(|err| format!("Check window focus failed: {err}"))?;
    if visible && focused {
        window
            .hide()
            .map_err(|err| format!("Hide window failed: {err}"))?;
        return Ok(());
    }
    show_window(app, label)
}

fn normalize_hotkey_for_parser(raw: &str) -> String {
    let mut text = raw.trim().to_string();
    if text.is_empty() {
        return "Alt+Backquote".to_string();
    }
    text = text.replace('·', "`");
    text = text.replace('＋', "+");
    text
}

fn parse_hotkey(raw: &str) -> Result<Shortcut, String> {
    let normalized = normalize_hotkey_for_parser(raw);
    Shortcut::from_str(&normalized)
        .or_else(|_| Shortcut::from_str("Alt+Backquote"))
        .map_err(|err| format!("Parse hotkey failed: {err}"))
}

fn register_default_hotkey(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let config = read_config(&state.config_path).unwrap_or_default();
    register_hotkeys_from_config(app, &config)
}

fn register_hotkey_from_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    register_hotkeys_from_config(app, config)
}

fn register_hotkeys_from_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let summon_shortcut = parse_hotkey(&config.hotkey)?;
    let manager = app.global_shortcut();
    manager
        .unregister_all()
        .map_err(|err| format!("Unregister hotkeys failed: {err}"))?;
    manager
        .register(summon_shortcut)
        .map_err(|err| format!("Register summon hotkey failed: {err}"))
}

fn default_hotkey_label() -> String {
    "Alt+·".to_string()
}

fn normalize_hotkey_label(value: &str) -> String {
    let raw = value.trim();
    if raw.is_empty() {
        return default_hotkey_label();
    }
    let normalized = raw.replace('＋', "+").replace('`', "·");
    let upper = normalized.to_uppercase();
    if upper.contains("BACKQUOTE") {
        return normalized
            .replace("Backquote", "·")
            .replace("BACKQUOTE", "·")
            .replace("backquote", "·");
    }
    normalized
}

fn ensure_hotkey_config_normalized(config: &mut AppConfig) {
    config.hotkey = normalize_hotkey_label(&config.hotkey);
    if config.hotkey.trim().is_empty() {
        config.hotkey = default_hotkey_label();
    }
}

fn show_chat_entry_window(app: &AppHandle) -> Result<(), String> {
    let target = match state_read_config_cached(app.state::<AppState>().inner()) {
        Ok(mut config) => {
            normalize_app_config(&mut config);
            startup_window_label_for_config(&config)
        }
        Err(err) => {
            runtime_log_error(format!("[系统] 读取对话入口配置失败: {err}"));
            "chat"
        }
    };
    show_window(app, target)
}

fn run_tray_action(app: &AppHandle, action: &str) -> Result<(), String> {
    match action {
        "config" => show_window(app, "main"),
        "chat" => show_chat_entry_window(app),
        "file-reader" => {
            show_file_reader_window(app)?;
            Ok(())
        }
        "archives" => show_window(app, "archives"),
        "runtime-logs" => show_runtime_logs_window(app),
        other => Err(format!("未知托盘动作：{other}")),
    }
}

fn dispatch_tray_action(app: &AppHandle, source: &'static str, action: &'static str) {
    let app_handle = app.clone();
    let thread_name = format!("tray-action-{action}");
    if let Err(err) = std::thread::Builder::new()
        .name(thread_name)
        .spawn(move || {
            runtime_log_info(format!("[系统] 收到动作 来源={} 动作={}", source, action));
            match run_tray_action(&app_handle, action) {
                Ok(()) => {
                    runtime_log_info(format!("[系统] 动作完成 来源={} 动作={}", source, action));
                }
                Err(err) => {
                    runtime_log_error(format!(
                        "[系统] 动作失败 来源={} 动作={} 错误={}",
                        source, action, err
                    ));
                }
            }
        })
    {
        runtime_log_error(format!(
            "[系统] 调度动作失败 来源={} 动作={} 错误={}",
            source, action, err
        ));
    }
}

// ==================== 运行日志窗口 ====================

const RUNTIME_LOGS_WINDOW_LABEL: &str = "runtime-logs";

fn show_runtime_logs_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(RUNTIME_LOGS_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        ensure_window_visible_after_show(app, RUNTIME_LOGS_WINDOW_LABEL);
        let _ = window.set_focus();
        return Ok(());
    }
    let app_handle = app.clone();
    std::thread::Builder::new()
        .name("runtime-logs-window-create".to_string())
        .spawn(move || {
            if app_handle.get_webview_window(RUNTIME_LOGS_WINDOW_LABEL).is_some() {
                return;
            }
            let window = match attach_webview_data_directory(
                tauri::WebviewWindowBuilder::new(
                    &app_handle,
                    RUNTIME_LOGS_WINDOW_LABEL,
                    tauri::WebviewUrl::App("runtime-logs.html".into()),
                )
                .title("PAI - 运行日志")
                .inner_size(900.0, 600.0)
                .min_inner_size(600.0, 400.0)
                .resizable(true)
                .decorations(false)
                .shadow(true)
                .visible(false),
                webview_data_directory(&app_handle),
            )
            .build()
            {
                Ok(w) => w,
                Err(_) => return,
            };
            let _ = apply_window_layout_before_show(&app_handle, RUNTIME_LOGS_WINDOW_LABEL);
            #[cfg(target_os = "windows")]
            webview_health::attach_webview_process_failed_monitor(&window, &app_handle);
            let _ = window.unminimize();
            let _ = window.show();
            ensure_window_visible_after_show(&app_handle, RUNTIME_LOGS_WINDOW_LABEL);
            let _ = window.set_focus();
            let cloned = window.clone();
            let _ = window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = cloned.hide();
                }
            });
        })
        .map_err(|err| format!("调度创建运行日志窗口失败：{err}"))?;
    Ok(())
}

fn build_tray(app: &AppHandle) -> Result<(), String> {
    let config = MenuItem::with_id(app, "config", "配置", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;
    let chat = MenuItem::with_id(app, "chat", "对话", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;
    let file_reader = MenuItem::with_id(app, "file-reader", "文件浏览器", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;
    let archives = MenuItem::with_id(app, "archives", "归档", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;
    let runtime_logs = MenuItem::with_id(app, "runtime-logs", "运行日志", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)
        .map_err(|err| format!("Create tray menu item failed: {err}"))?;

    let menu = Menu::with_items(app, &[&config, &chat, &file_reader, &archives, &runtime_logs, &quit])
        .map_err(|err| format!("Create tray menu failed: {err}"))?;

    let mut tray = TrayIconBuilder::with_id(MAIN_TRAY_ID).menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    tray.tooltip("P-ai")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                dispatch_tray_action(tray.app_handle(), "left_click", "chat");
            }
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if id == "config" {
                dispatch_tray_action(app, "menu", "config");
            } else if id == "chat" {
                dispatch_tray_action(app, "menu", "chat");
            } else if id == "file-reader" {
                dispatch_tray_action(app, "menu", "file-reader");
            } else if id == "archives" {
                dispatch_tray_action(app, "menu", "archives");
            } else if id == "runtime-logs" {
                dispatch_tray_action(app, "menu", "runtime-logs");
            } else if id == "quit" {
                runtime_log_info(format!("[系统] 收到动作 来源=menu 动作=quit"));
                let reason_state = app.state::<AppState>();
                write_restart_reason(reason_state.inner(), RestartReason::UserExit);
                graceful_exit_app(app, 0);
            }
        })
        .build(app)
        .map_err(|err| format!("Build tray failed: {err}"))?;

    Ok(())
}

/// 为单个窗口注册关闭语义（平台相关）：
/// Windows 关闭即隐藏；Linux/macOS 无托盘环境关闭即优雅退出，避免无法恢复的死锁。
fn install_hide_on_close(window: &tauri::WebviewWindow, app: &AppHandle) {
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        let cloned = window.clone();
        let _ = window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = cloned.hide();
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Linux/macOS 部分桌面环境不显示托盘，隐藏后可能无法恢复窗口；
        // 关闭任一主窗口直接优雅退出，避免无退出途径的死锁。
        let label = window.label().to_string();
        let app_clone = app.clone();
        let _ = window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                runtime_log_info(format!("[系统] {label} 关闭请求，非 Windows 平台直接退出应用"));
                let reason_state = app_clone.state::<AppState>();
                write_restart_reason(reason_state.inner(), RestartReason::UserExit);
                graceful_exit_app(&app_clone, 0);
            }
        });
    }
}

fn hide_on_close(app: &AppHandle) {
    for label in ["main", "chat", "archives"] {
        if let Some(window) = app.get_webview_window(label) {
            install_hide_on_close(&window, app);
        }
    }
}
