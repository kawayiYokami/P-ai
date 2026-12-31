#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use directories::ProjectDirs;
use futures_util::{future::join_all, future::BoxFuture, StreamExt};
use image::ImageFormat;
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use rmcp::{schemars, ServiceExt};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, PhysicalPosition, Position, State,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use time::{format_description::well_known::Rfc3339, OffsetDateTime, UtcOffset};
use uuid::Uuid;

macro_rules! eprintln {
    ($($arg:tt)*) => {{
        runtime_log_info(format!($($arg)*));
    }};
}

fn bytes_to_lower_hex(bytes: impl AsRef<[u8]>) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = bytes.as_ref();
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

// ==================== 核心领域模型 ====================
include!("features/core/domain.rs");
include!("features/core/time_semantics.rs");
include!("features/core/parallelism.rs");

// 内置浏览器命令薄壳：新功能域走真模块，不再 include! 进单编译单元（R1）。
#[path = "features/browser.rs"]
mod browser;

// 自定义主题只读加载：新功能域走真模块，不再 include! 进单编译单元（R1）。
#[path = "features/theme.rs"]
mod theme;

// ==================== 配置与存储 ====================
include!("features/config/storage_and_stt.rs");
include!("features/config/config_files.rs");
include!("features/config/app_data_layout.rs");
include!("features/config/data_migration.rs");
include!("features/state/mod.rs");
include!("features/chat/message_store/mod.rs");
use easy_call_ai::pai_config_tool;

// ==================== 独立图像生成 ====================
include!("features/image_generation.rs");

// ==================== 对话核心 ====================
include!("features/chat/message_semantics.rs");
include!("features/chat/conversation.rs");
include!("features/chat/message_attachment_projection.rs");
include!("features/chat/prompt_manager.rs");
include!("features/chat/conversation_prompt_service.rs");
include!("features/chat/conversation_service/mod.rs");
include!("features/chat/delta_batcher.rs");
include!("features/chat/model_runtime.rs");
include!("features/chat/scheduler.rs");
include!("features/chat/external_turn.rs");
include!("features/chat/conversation_wheelchair_service.rs");
include!("features/chat/conversation_automation.rs");
include!("features/chat/conversation_activation.rs");
include!("features/remote_im/channel_store.rs");
include!("features/remote_im/markdown_filter.rs");
include!("features/remote_im/onebot_v11_ws.rs");
include!("features/remote_im/dingtalk_stream.rs");
include!("features/remote_im/weixin_oc.rs");
include!("features/remote_im/qq_official.rs");
include!("features/remote_im.rs");
include!("features/remote_im/maintenance.rs");
include!("features/remote_im_adapters.rs");

// ==================== 系统窗口与命令 ====================
include!("features/system/windowing.rs");
// WebView2 进程失败监控只在 Windows 有宿主能力，整块在非 Windows 下不参与编译；
// test 下保留编译，以便校验其中的纯逻辑（失败种类映射与恢复分档）。
#[cfg(any(target_os = "windows", test))]
mod webview_health {
    include!("features/system/webview_health.rs");
}
include!("features/system/record_hotkey_probe.rs");
include!("features/system/windows_job.rs");
include!("features/system/execution.rs");
include!("features/system/local_port_service.rs");
include!("features/system/tools.rs");
include!("features/system/updater.rs");

// ==================== 记忆匹配 ====================
include!("features/memory/store.rs");
include!("features/memory/matcher.rs");
include!("features/memory/chat_history_search.rs");
include!("features/memory/deep_recall.rs");
include!("features/memory/conversation_search.rs");
include!("features/memory/providers.rs");

// ==================== MCP ====================
include!("features/mcp.rs");
include!("features/skill.rs");
include!("features/catalog.rs");
include!("features/goal.rs");
include!("features/timer.rs");
include!("features/question.rs");
include!("features/delegate.rs");
include!("features/kanban.rs");
include!("features/monitor_events.rs");

include!("features/system/commands.rs");
include!("features/system/headless_cli.rs");
include!("features/system/acp_agent_cli.rs");

#[cfg(target_os = "windows")]
fn windows_set_process_app_user_model_id() {
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
            REG_OPTION_NON_VOLATILE, REG_SZ,
        },
        UI::Shell::SetCurrentProcessExplicitAppUserModelID,
    };

    const AUMID: &str = "ai.easycall.app";
    const DISPLAY_NAME: &str = "PAI";

    // 1. 进程级 AUMID：让 toast 发送方身份与插件使用的 identifier 一致
    let aumid_wide: Vec<u16> = AUMID.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe { SetCurrentProcessExplicitAppUserModelID(aumid_wide.as_ptr()) };
    if result != 0 {
        runtime_log_warn(format!(
            "[系统] 通知 设置进程 AppUserModelID 失败: 0x{:X}",
            result
        ));
    }

    // 2. HKCU 注册 AUMID（DisplayName/IconUri）：未打包应用的标准身份来源，
    //    无安装器快捷方式时通知中心也按品牌名+图标显示；幂等，每次启动重写
    let subkey: Vec<u16> = format!(r"Software\Classes\AppUserModelId\{AUMID}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut key_handle: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key_handle,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        runtime_log_warn(format!("[系统] 通知 注册 AUMID 键失败: 0x{:X}", status));
        return;
    }
    let set_value = |name: &str, value: &str| {
        let name_wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let value_wide: Vec<u16> = value.encode_utf16().collect();
        let status = unsafe {
            RegSetValueExW(
                key_handle,
                name_wide.as_ptr(),
                0,
                REG_SZ,
                value_wide.as_ptr() as *const u8,
                (value_wide.len() * 2) as u32,
            )
        };
        if status != ERROR_SUCCESS {
            runtime_log_warn(format!("[系统] 通知 写入 AUMID {name} 失败: 0x{:X}", status));
        }
    };
    set_value("DisplayName", DISPLAY_NAME);
    if let Ok(exe) = std::env::current_exe() {
        set_value("IconUri", &exe.to_string_lossy());
    }
    unsafe {
        RegCloseKey(key_handle);
    }
}

fn should_enable_devtools() -> bool {
    // 带了 devtools feature 的构建直接打开，不必再靠环境变量；
    // 常规构建想临时开，仍可用 EASYCALL_DEVTOOLS=1 触发（但没编进 API，只会记一行日志）。
    if cfg!(feature = "devtools") {
        return true;
    }
    if !cfg!(debug_assertions) {
        return false;
    }
    matches!(
        std::env::var("EASYCALL_DEVTOOLS")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("on")
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn unix_extend_process_path_from_login_shell() {
    use users::os::unix::UserExt;
    const PATH_BEGIN: &str = "__PAI_LOGIN_PATH_BEGIN__";
    const PATH_END: &str = "__PAI_LOGIN_PATH_END__";
    let shell = std::env::var_os("SHELL")
        .filter(|path| PathBuf::from(path).is_file())
        .or_else(|| {
            users::get_user_by_uid(users::get_current_uid())
                .map(|user| user.shell().as_os_str().to_os_string())
                .filter(|path| PathBuf::from(path).is_file())
        })
        .unwrap_or_else(|| "/bin/sh".into());
    let mut child = match std::process::Command::new(&shell)
        .args([
            "-ilc",
            "printf '__PAI_LOGIN_PATH_BEGIN__%s__PAI_LOGIN_PATH_END__' \"$PATH\"",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            runtime_log_warn(format!("[系统] 启动 启动登录 shell 失败 错误={err}"));
            return;
        }
    };
    let Some(stdout_pipe) = child.stdout.take() else {
        runtime_log_warn("[系统] 启动 获取登录 shell stdout 失败，跳过环境同步".to_string());
        return;
    };
    // 读线程负责读 stdout 直到 EOF：shell 退出但 rc 启动的后台进程仍持有
    // stdout 写端时，阻塞只发生在子线程，不卡主线程（超时 kill 后由进程退出回收）。
    let (stdout_tx, stdout_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::BufReader::new(stdout_pipe), &mut bytes);
        let _ = stdout_tx.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut stdout = None;
    let status = loop {
        if stdout.is_none() {
            if let Ok(buf) = stdout_rx.try_recv() {
                stdout = Some(buf);
            }
        }
        match child.try_wait() {
            Ok(Some(status)) if stdout.is_some() => break status,
            Ok(_) => {}
            Err(err) => {
                runtime_log_warn(format!("[系统] 启动 等待登录 shell 退出失败 错误={err}"));
                return;
            }
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            runtime_log_warn("[系统] 启动 读取登录 shell PATH 超时，跳过环境同步".to_string());
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let stdout = stdout.unwrap_or_default();
    if !status.success() {
        runtime_log_warn(format!(
            "[系统] 启动 读取登录 shell PATH 失败 退出码={}",
            status.code().unwrap_or(-1)
        ));
        return;
    }
    let Some(path_start) = stdout.rfind(PATH_BEGIN).map(|index| index + PATH_BEGIN.len()) else {
        runtime_log_warn(format!("[系统] 启动 登录 shell 未返回 PATH 标记，跳过环境同步"));
        return;
    };
    let Some(path_end) = stdout[path_start..]
        .find(PATH_END)
        .map(|index| path_start + index)
    else {
        runtime_log_warn(format!("[系统] 启动 登录 shell PATH 标记不完整，跳过环境同步"));
        return;
    };
    let login_path = std::ffi::OsString::from(stdout[path_start..path_end].trim());
    if login_path.is_empty() {
        runtime_log_warn(format!("[系统] 启动 登录 shell PATH 为空，跳过环境同步"));
        return;
    }

    let current_path = std::env::var_os("PATH").unwrap_or_default();
    let mut merged = Vec::<PathBuf>::new();
    for path in std::env::split_paths(&login_path).chain(std::env::split_paths(&current_path)) {
        if !path.as_os_str().is_empty() && !merged.iter().any(|item| item == &path) {
            merged.push(path);
        }
    }
    let Ok(path) = std::env::join_paths(merged) else {
        runtime_log_warn(format!("[系统] 启动 合并登录 shell PATH 失败，跳过环境同步"));
        return;
    };
    std::env::set_var("PATH", path);
    runtime_log_info(format!("[系统] 启动 已同步登录 shell PATH"));
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn unix_extend_process_path_from_login_shell() {}

/// 本进程是否已经占用过 Tauri 异步运行时的设置位。
/// tauri 2 没有公开「运行时是否已初始化」的查询接口（内部 `RUNTIME` 是模块私有），
/// 只能在项目侧自己记账：`async_runtime::set` 第二次进入会 panic，
/// 而 release 是 `panic = "abort"`，那一下就带崩整个进程。
static TAURI_ASYNC_RUNTIME_INSTALLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn claim_tauri_async_runtime_slot() -> Result<(), String> {
    claim_async_runtime_slot(&TAURI_ASYNC_RUNTIME_INSTALLED)
}

/// 抢占运行时设置位；已被占用时返回可读错误，调用方不再碰 `set`。
fn claim_async_runtime_slot(flag: &std::sync::atomic::AtomicBool) -> Result<(), String> {
    if flag.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("Tauri 异步运行时已经设置过，跳过重复设置".to_string());
    }
    Ok(())
}

fn install_tauri_async_runtime() -> Result<tokio::runtime::Runtime, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(8 * 1024 * 1024)
        .build()
        .map_err(|err| format!("创建 Tauri 异步运行时失败: {err}"))?;
    // 先占位再设置：占不到就直接返回，不给 `set` 制造 panic 的机会。
    claim_tauri_async_runtime_slot()?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // 必须在 Tauri Builder 初始化前设置，否则会命中 tauri::async_runtime::set 的已初始化 panic。
        tauri::async_runtime::set(runtime.handle().clone());
    }))
    .map_err(|panic_payload| {
        let panic_text = panic_payload
            .downcast_ref::<&str>()
            .map(|value| (*value).to_string())
            .or_else(|| panic_payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "未知 panic".to_string());
        format!("设置 Tauri 异步运行时失败: {panic_text}")
    })?;
    Ok(runtime)
}

#[tauri::command]
fn demo_restart_app(app: AppHandle) -> Result<(), String> {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        graceful_restart_app(&app);
    });
    Ok(())
}

// Remote IM 命令包装
#[tauri::command]
async fn remote_im_get_channel_status(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<ChannelConnectionStatus, String> {
    remote_im_get_channel_status_inner(state.inner(), channel_id).await
}

#[tauri::command]
async fn remote_im_get_channel_logs(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<ChannelLogEntry>, String> {
    get_remote_im_channel_logs(state.inner(), channel_id).await
}

#[tauri::command]
async fn remote_im_get_contact_logs(
    input: RemoteImContactLogsInput,
    state: State<'_, AppState>,
) -> Result<Vec<ChannelLogEntry>, String> {
    remote_im_get_contact_logs_inner(state.inner(), input).await
}

#[tauri::command]
async fn remote_im_restart_channel(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<ChannelConnectionStatus, String> {
    remote_im_restart_channel_inner(channel_id, state.inner()).await
}

#[tauri::command]
async fn frontend_ready_start_remote_im_services(app: AppHandle) -> Result<bool, String> {
    static BACKGROUND_SERVICES_START_REQUESTED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    let startup_state = app.state::<AppState>().inner().clone();
    require_message_store_migration_completed_for_runtime(
        &startup_state,
        "启动远程 IM 与后台服务",
    )?;
    if BACKGROUND_SERVICES_START_REQUESTED
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        runtime_log_info(format!("[系统] 启动 前端就绪后启动后台服务：已请求过，跳过重复启动"));
        return Ok(false);
    }

    refresh_conversation_meta_after_migration(startup_state.clone()).await;
    runtime_log_info(format!("[系统] 启动 迁移门闩已完成，开始异步启动后台服务"));
    tauri::async_runtime::spawn(async move {
        start_background_services_after_frontend_ready(app, startup_state).await;
    });
    Ok(true)
}

async fn refresh_conversation_meta_after_migration(state: AppState) {
    let started = std::time::Instant::now();
    let result = tokio::task::spawn_blocking(move || {
        let chat_index = collect_chat_index_items_from_storage(&state.data_path)?;
        let mut refreshed = 0usize;
        for item in &chat_index {
            if refresh_conversation_meta_shard_if_needed(&state.data_path, item.id.as_str())? {
                refreshed += 1;
            }
        }
        Ok::<(usize, usize), String>((chat_index.len(), refreshed))
    })
    .await;
    match result {
        Ok(Ok((total, refreshed))) => runtime_log_info(format!(
            "[系统] 启动 完成 任务=迁移后会话meta预热 会话数={} 刷新数={} 耗时={}",
            total,
            refreshed,
            started.elapsed().as_millis()
        )),
        Ok(Err(err)) => runtime_log_warn(format!(
            "[系统] 启动 失败 任务=迁移后会话meta预热 错误={} 耗时={}",
            err,
            started.elapsed().as_millis()
        )),
        Err(err) => runtime_log_warn(format!(
            "[系统] 启动 失败 任务=迁移后会话meta预热 错误={} 耗时={}",
            err,
            started.elapsed().as_millis()
        )),
    }
}

/// 阶段 2 延迟初始化：在 backend_ready 之后异步执行，避免阻塞前端首屏渲染。
async fn run_deferred_setup(app_handle: AppHandle) {
    let app_state = app_handle.state::<AppState>();

    let log_step = |step: &str| {
        runtime_log_info(format!("[系统] 启动延迟 开始: {step}"));
    };

    log_step("注册快捷键");
    if let Err(err) = register_default_hotkey(&app_handle) {
        runtime_log_error(format!("[系统] 启动延迟 注册默认快捷键失败: {err}"));
    }
    log_step("挂载 WebView2 进程失败监控");
    #[cfg(target_os = "windows")]
    webview_health::attach_webview_process_failed_monitors(&app_handle);
    log_step("启动持久化服务");
    if let Err(err) = start_conversation_persist_worker(app_state.inner()) {
        runtime_log_error(format!("[系统] 启动延迟 启动会话后台持久化服务失败: {err}"));
    }
    // 工作区加载（铺 skills、填快照缓存、派发 MCP 探测）只依赖 AppState，与前端无耦合，
    // 因此归入后端阶段 2 启动序列，不再搭前端就绪回调的便车；无头入口走同一条加载。
    // 该函数不等待 MCP 探测（探测是内部 detached spawn），await 段只有同步文件与内存操作，
    // 所以内联 await 不会拖住阶段 2 后续步骤，也保留了「加载先于后续启动步骤」的串行顺序。
    log_step("加载工作区（skill/MCP）");
    match load_workspace(app_state.inner()).await {
        Ok(result) => log_workspace_load_result("工作区加载", &result),
        Err(err) => runtime_log_error(format!("[系统] 工作区加载 状态=失败 错误={err}")),
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let wayland_only =
            cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
        if wayland_only {
            runtime_log_info("[系统] 启动延迟 Wayland 会话不支持按键监听，跳过录音热键探针".to_string());
        } else {
            log_step("启动录音热键探针");
            if let Err(err) = start_record_hotkey_probe(
                app_handle.clone(),
                app_state.config_path.clone(),
            ) {
                runtime_log_error(format!("[系统] 启动延迟 启动录音热键探针失败: {err}"));
            }
        }
    }
    log_step("加载会话自动化清单");
    // 启动时无条件读一遍全部会话的 automations.json，读到什么就起什么。
    if let Err(err) = conversation_automation_reload_all(app_state.inner()) {
        runtime_log_error(format!("[自动化] 失败 任务=启动加载全部自动化清单 原因={err}"));
    }
    log_step("初始化记忆存储");
    if let Err(err) = memory_store_open(&app_state.data_path) {
        runtime_log_error(format!("[系统] 启动延迟 初始化记忆存储失败: {err}"));
    }
    // 启动期记忆向量增量同步: 复用 memory_store_sync_provider_index 的差集逻辑
    // (补未向量化的记忆、清孤儿 chunk)。异步执行, 不阻塞启动; 失败由日志记录,
    // 因记忆增删也会触发增量, 下次启动会再次兜底。
    let sync_data_path = app_state.data_path.clone();
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let result = tokio::task::spawn_blocking(move || {
            memory_sync_vectors_on_startup(&sync_data_path)
        })
        .await;
        match result {
            Ok(Ok(report)) => {
                runtime_log_info(format!(
                    "[记忆] 向量同步 完成 任务=启动期同步 状态={} 删除数={} 新增数={} 耗时毫秒={}",
                    report.status,
                    report.deleted,
                    report.added,
                    started.elapsed().as_millis(),
                ));
            }
            Ok(Err(err)) => {
                runtime_log_warn(format!(
                    "[记忆] 向量同步 失败 任务=启动期同步 异常={} 耗时毫秒={}",
                    err,
                    started.elapsed().as_millis(),
                ));
            }
            Err(err) => {
                runtime_log_warn(format!(
                    "[记忆] 向量同步 失败 任务=启动期同步 异常=线程异常 详情={} 耗时毫秒={}",
                    err,
                    started.elapsed().as_millis(),
                ));
            }
        }
    });
    // 定时器与全局状态同库（`state/state.sqlite` 的 `timers` 表），建表由 `state_db_open`
    // 幂等保证，启动期这里不再单独初始化一个存储入口。
    log_step("初始化委托存储");
    if let Err(err) = delegate_store_open(&app_state.data_path) {
        runtime_log_error(format!("[系统] 启动延迟 初始化委托存储失败：{err}"));
    } else {
        if let Err(err) = delegate_snapshot_cache_ensure_loaded(&app_state.data_path) {
            runtime_log_error(format!("[系统] 启动延迟 初始化委托快照失败：{err}"));
        }
    }
    let ide_context_runtime = app_handle.state::<IdeContextRuntime>().inner().clone();
    start_web_access_server(
        app_handle.clone(),
        app_state.inner().clone(),
        ide_context_runtime,
    )
    .await;
    let _ = sync_default_tray_icon(&app_handle);
    // 意外重启恢复：崩溃前还挂着的调度在这里重新拉起。起独立 worker，不阻塞启动。
    schedule_interrupted_dispatch_recovery(app_state.inner());
    if should_enable_devtools() {
        #[cfg(feature = "devtools")]
        {
            for (label, window) in app_handle.webview_windows() {
                window.open_devtools();
                runtime_log_info(format!("[系统] 启动延迟 已打开 devtools 窗口={label}"));
            }
        }
        #[cfg(not(feature = "devtools"))]
        {
            runtime_log_info(format!("[系统] 启动延迟 检测到 devtools 开关已开启，但当前构建未启用 open_devtools API，跳过打开 devtools"));
        }
    }
    runtime_log_info(format!("[系统] 启动延迟 阶段 2 初始化完成"));
}

async fn start_background_services_after_frontend_ready(
    app_handle: AppHandle,
    startup_state: AppState,
) {
    start_timer_scheduler(startup_state.clone());
    tauri::async_runtime::spawn({
        let probe_state = startup_state.clone();
        async move {
            probe_release_source_once(&probe_state).await;
        }
    });
    // 工作区加载已移到后端阶段 2（run_deferred_setup），此处只负责远程 IM 等
    // 确实需要等前端就绪的服务，不再顺带加载 skill/MCP。
    start_remote_im_services_after_frontend_ready(app_handle.clone()).await;
}

async fn start_remote_im_services_after_frontend_ready(app_handle: AppHandle) {
    let app_state = app_handle.state::<AppState>();
    let config = match state_read_config_cached(&app_state) {
        Ok(mut config) => {
            if let Err(err) =
                remote_im_migrate_channel_private_states(app_state.inner(), &mut config)
                    .and_then(|changed| {
                        if changed {
                            state_write_config_cached(app_state.inner(), &config)?;
                        }
                        Ok(())
                    })
            {
                runtime_log_error(format!("[系统] 启动 远程 IM 私有状态迁移失败，继续按现有配置启动: {}", err));
            }
            config
        }
        Err(err) => {
            runtime_log_warn(format!("[系统] 启动 前端就绪后读取远程 IM 配置失败，跳过启动: {}", err));
            return;
        }
    };
    let event_state = app_handle.state::<AppState>().inner().clone();

    let napcat_channels: Vec<_> = config
        .remote_im_channels
        .iter()
        .filter(|ch| ch.enabled && ch.platform == RemoteImPlatform::OnebotV11)
        .cloned()
        .collect();
    let mut started_napcat_channels = Vec::new();
    for channel in &napcat_channels {
        onebot_v11_ws_manager()
            .add_log(&channel.id, "info", "[系统] 启动 前端就绪，准备启动 OneBot v11 WS 服务")
            .await;
        let effective_channel =
            match remote_im_channel_with_effective_credentials(&event_state, channel) {
                Ok(value) => value,
                Err(err) => {
                    onebot_v11_ws_manager()
                        .add_log(
                            &channel.id,
                            "error",
                            "[系统] 启动 OneBot v11 渠道私有状态读取失败，详情请查看后端诊断日志",
                        )
                        .await;
                    runtime_log_error(format!(
                        "[系统] 启动 OneBot v11 渠道私有状态读取失败 渠道={} 错误={}",
                        channel.id, err
                    ));
                    continue;
                }
            };
        match onebot_v11_ws_server_start(effective_channel).await {
            Ok(()) => {
                started_napcat_channels.push(channel.clone());
            }
            Err(err) => {
                onebot_v11_ws_manager()
                    .add_log(
                        &channel.id,
                        "error",
                        &format!("[系统] 启动 OneBot v11 WS 服务启动失败: {}", err),
                    )
                    .await;
                runtime_log_error(format!(
                    "[系统] 启动 前端就绪后启动 OneBot v11 WS 服务失败 渠道={} 错误={}",
                    channel.id, err
                ));
            }
        }
    }
    for channel in started_napcat_channels {
        let channel_id = channel.id.clone();
        let state_clone = event_state.clone();
        if let Err(err) = onebot_v11_ws_manager()
            .start_event_consumer(channel_id.clone(), state_clone)
            .await
        {
            onebot_v11_ws_manager()
                .add_log(
                    &channel_id,
                    "error",
                    &format!("[系统] 启动 OneBot v11 事件消费器启动失败: {}", err),
                )
                .await;
            runtime_log_error(format!(
                "[系统] 启动 前端就绪后启动 OneBot v11 事件消费器失败 渠道={} 错误={}",
                channel_id, err
            ));
        }
    }

    let dingtalk_channels: Vec<_> = config
        .remote_im_channels
        .iter()
        .filter(|ch| ch.enabled && ch.platform == RemoteImPlatform::Dingtalk)
        .cloned()
        .collect();
    for channel in dingtalk_channels {
        let state_clone = event_state.clone();
        let manager = dingtalk_stream_manager();
        tauri::async_runtime::spawn(async move {
            let channel_id = channel.id.clone();
            manager
                .add_log(&channel_id, "info", "[系统] 启动 前端就绪，准备启动钉钉 Stream 渠道")
                .await;
            let effective_channel =
                match remote_im_channel_with_effective_credentials(&state_clone, &channel) {
                    Ok(value) => value,
                    Err(err) => {
                        manager
                            .add_log(
                                &channel_id,
                                "error",
                                "[系统] 启动 钉钉渠道私有状态读取失败，详情请查看后端诊断日志",
                            )
                            .await;
                        runtime_log_error(format!(
                            "[系统] 启动 钉钉渠道私有状态读取失败 渠道={} 错误={}",
                            channel_id, err
                        ));
                        return;
                    }
                };
            if let Err(err) = manager.start_channel(effective_channel, state_clone).await {
                manager
                    .add_log(
                        &channel_id,
                        "error",
                        &format!("[系统] 启动 钉钉 Stream 渠道启动失败: {}", err),
                    )
                    .await;
                runtime_log_error(format!(
                    "[系统] 启动 前端就绪后启动钉钉 Stream 渠道失败 渠道={} 错误={}",
                    channel_id, err
                ));
            }
        });
    }

    let qq_official_channels: Vec<_> = config
        .remote_im_channels
        .iter()
        .filter(|ch| ch.enabled && ch.platform == RemoteImPlatform::QqOfficial)
        .cloned()
        .collect();
    for channel in qq_official_channels {
        let state_clone = event_state.clone();
        tauri::async_runtime::spawn(async move {
            let channel_id = channel.id.clone();
            qq_official_manager()
                .add_log(
                    &channel_id,
                    "info",
                    "[系统] 启动 前端就绪，准备启动 QQ 官方机器人渠道",
                )
                .await;
            let effective_channel =
                match remote_im_channel_with_effective_credentials(&state_clone, &channel) {
                    Ok(value) => value,
                    Err(err) => {
                        qq_official_manager()
                            .add_log(
                                &channel_id,
                                "error",
                                "[系统] 启动 QQ 官方机器人渠道私有状态读取失败，详情请查看后端诊断日志",
                            )
                            .await;
                        runtime_log_error(format!(
                            "[系统] 启动 QQ 官方机器人渠道私有状态读取失败 渠道={} 错误={}",
                            channel_id, err
                        ));
                        return;
                    }
                };
            if let Err(err) = qq_official_manager()
                .reconcile_channel_runtime(&effective_channel, state_clone)
                .await
            {
                qq_official_manager()
                    .add_log(
                        &channel_id,
                        "error",
                        "[系统] 启动 QQ 官方机器人渠道启动失败，详情请查看后端诊断日志",
                    )
                    .await;
                runtime_log_error(format!(
                    "[系统] 启动 前端就绪后启动 QQ 官方机器人渠道失败 渠道={} 错误={}",
                    channel_id, err
                ));
            }
        });
    }

    let weixin_channels: Vec<_> = config
        .remote_im_channels
        .iter()
        .filter(|ch| ch.enabled && ch.platform == RemoteImPlatform::WeixinOc)
        .cloned()
        .collect();
    for channel in weixin_channels {
        let state_clone = event_state.clone();
        tauri::async_runtime::spawn(async move {
            weixin_oc_manager()
                .add_log(&channel.id, "info", "[系统] 启动 前端就绪，准备启动个人微信渠道")
                .await;
            if let Err(err) = weixin_oc_manager()
                .reconcile_channel_runtime(&channel, state_clone)
                .await
            {
                weixin_oc_manager()
                    .add_log(
                        &channel.id,
                        "error",
                        "[系统] 启动 个人微信渠道启动失败，详情请查看后端诊断日志",
                    )
                    .await;
                runtime_log_error(format!(
                    "[系统] 启动 前端就绪后启动个人微信渠道失败 渠道={} 错误={}",
                    channel.id, err
                ));
            }
        });
    }
}

const APP_SHUTDOWN_STATE_IDLE: u8 = 0;
const APP_SHUTDOWN_STATE_RUNNING: u8 = 1;
const APP_SHUTDOWN_STATE_DONE: u8 = 2;
const BACKGROUND_SHUTDOWN_TIMEOUT_SECS: u64 = 60;

static APP_SHUTDOWN_STATE: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(APP_SHUTDOWN_STATE_IDLE);

fn show_background_shutdown_timeout_dialog(app: &AppHandle) {
    let message = "自动关闭失败，请手动关闭应用重启";
    runtime_log_info(format!("[系统] 退出 {message}"));
    app.dialog()
        .message(message)
        .title("自动关闭失败")
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

fn show_background_shutdown_timeout_dialog_then_exit(app: &AppHandle, code: i32) {
    let message = "自动关闭失败，请手动关闭应用重启";
    runtime_log_info(format!("[系统] 退出 {message}"));
    let app_handle = app.clone();
    app.dialog()
        .message(message)
        .title("自动关闭失败")
        .kind(MessageDialogKind::Error)
        .show(move |_| {
            app_handle.exit(code);
        });
}

async fn graceful_shutdown_background_services(app: &AppHandle) {
    let shutdown_started = APP_SHUTDOWN_STATE.compare_exchange(
        APP_SHUTDOWN_STATE_IDLE,
        APP_SHUTDOWN_STATE_RUNNING,
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
    );
    if shutdown_started.is_err() {
        while APP_SHUTDOWN_STATE.load(std::sync::atomic::Ordering::SeqCst)
            == APP_SHUTDOWN_STATE_RUNNING
        {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        runtime_log_info(format!("[系统] 退出 已等待进行中的后台服务优雅停机完成"));
        return;
    }

    let state = app.state::<AppState>().inner().clone();
    let started_at = std::time::Instant::now();
    runtime_log_info(format!("[系统] 退出 开始优雅停机后台服务"));

    let config = match state_read_config_cached(&state) {
        Ok(config) => Some(config),
        Err(err) => {
            runtime_log_warn(format!("[系统] 退出 读取配置失败，继续按兜底方式停机: {err}"));
            None
        }
    };

    if let Some(config) = config.as_ref() {
        let mut shutdown_futures = Vec::<BoxFuture<'static, ()>>::new();
        for channel in &config.remote_im_channels {
            let channel_id = channel.id.trim().to_string();
            if channel_id.is_empty() {
                continue;
            }
            match channel.platform {
                RemoteImPlatform::OnebotV11 => shutdown_futures.push(Box::pin(async move {
                    let stop_started = std::time::Instant::now();
                    match onebot_v11_ws_manager().stop_channel(&channel_id).await {
                        Ok(()) => runtime_log_info(format!(
                            "[系统] 退出 OneBot 渠道已停止 渠道={} 耗时={}",
                            channel_id,
                            stop_started.elapsed().as_millis()
                        )),
                        Err(err) => runtime_log_error(format!(
                            "[系统] 退出 OneBot 渠道停止异常，底层已执行强制清理 渠道={} 耗时={} 错误={}",
                            channel_id,
                            stop_started.elapsed().as_millis(),
                            err
                        )),
                    }
                })),
                RemoteImPlatform::Dingtalk => shutdown_futures.push(Box::pin(async move {
                    let stop_started = std::time::Instant::now();
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(10),
                        dingtalk_stream_manager().stop_channel(&channel_id),
                    )
                    .await
                    {
                        Ok(()) => runtime_log_info(format!(
                            "[系统] 退出 钉钉渠道已停止 渠道={} 耗时={}",
                            channel_id,
                            stop_started.elapsed().as_millis()
                        )),
                        Err(_) => runtime_log_error(format!(
                            "[系统] 退出 钉钉渠道停止超时 渠道={} 超时=10000",
                            channel_id
                        )),
                    }
                })),
                RemoteImPlatform::WeixinOc => shutdown_futures.push(Box::pin(async move {
                    let stop_started = std::time::Instant::now();
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(10),
                        weixin_oc_manager().stop_channel(&channel_id),
                    )
                    .await
                    {
                        Ok(()) => runtime_log_info(format!(
                            "[系统] 退出 个人微信渠道已停止 渠道={} 耗时={}",
                            channel_id,
                            stop_started.elapsed().as_millis()
                        )),
                        Err(_) => runtime_log_error(format!(
                            "[系统] 退出 个人微信渠道停止超时 渠道={} 超时=10000",
                            channel_id
                        )),
                    }
                })),
                RemoteImPlatform::QqOfficial => shutdown_futures.push(Box::pin(async move {
                    let stop_started = std::time::Instant::now();
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(10),
                        qq_official_manager().stop_channel(&channel_id),
                    )
                    .await
                    {
                        Ok(()) => runtime_log_info(format!(
                            "[系统] 退出 QQ 官方机器人渠道已停止 渠道={} 耗时={}",
                            channel_id,
                            stop_started.elapsed().as_millis()
                        )),
                        Err(_) => runtime_log_error(format!(
                            "[系统] 退出 QQ 官方机器人渠道停止超时 渠道={} 超时=10000",
                            channel_id
                        )),
                    }
                })),
                RemoteImPlatform::Feishu => {}
            }
        }
        join_all(shutdown_futures).await;
    }

    // 兜底广播关闭，确保仍持有 shutdown receiver 的旧渠道尽快退出 accept 循环。
    onebot_v11_ws_manager().shutdown().await;

    let ide_bridge_started_at = std::time::Instant::now();
    shutdown_web_access_server().await;
    runtime_log_info(format!(
        "[系统] 退出 Web 访问服务已停止 耗时={}",
        ide_bridge_started_at.elapsed().as_millis()
    ));

    // 会话自动化脚本的进程树必须在应用退出前收干净，不留孤儿进程。
    conversation_automation_stop_all();

    match load_workspace_mcp_servers(&state) {
        Ok(servers) => {
            let shutdown_futures = servers
                .into_iter()
                .filter_map(|server| {
                    let server_id = server.id.trim().to_string();
                    if server_id.is_empty() {
                        return None;
                    }
                    Some(Box::pin(async move {
                        let disconnect_started = std::time::Instant::now();
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(10),
                            mcp_disconnect_cached_client(&server_id),
                        )
                        .await
                        {
                            Ok(()) => runtime_log_info(format!(
                                "[系统] 退出 MCP 已断开 服务={} 耗时={}",
                                server_id,
                                disconnect_started.elapsed().as_millis()
                            )),
                            Err(_) => runtime_log_error(format!(
                                "[系统] 退出 MCP 断开超时 服务={} 超时=10000",
                                server_id
                            )),
                        }
                    }) as BoxFuture<'static, ()>)
                })
                .collect::<Vec<BoxFuture<'static, ()>>>();
            join_all(shutdown_futures).await;
        }
        Err(err) => {
            runtime_log_warn(format!("[系统] 退出 读取 MCP 工作区失败，跳过逐个断开: {err}"));
        }
    }

    // 退出前同步排空持久化队列：后台 worker 采用 120ms 去抖，
    // 落在该窗口内的会话/应用数据写入若不在此 flush，会随进程退出丢失。
    let persist_flush_started_at = std::time::Instant::now();
    match flush_pending_persists_blocking(&state) {
        Ok(wrote) => runtime_log_info(format!(
            "[系统] 退出 持久化队列已排空 写入数={} 耗时={}",
            wrote,
            persist_flush_started_at.elapsed().as_millis()
        )),
        Err(err) => runtime_log_error(format!(
            "[系统] 退出 持久化队列排空失败，可能丢失最后一次写入 耗时={} 错误={}",
            persist_flush_started_at.elapsed().as_millis(),
            err
        )),
    }

    runtime_log_info(format!(
        "[系统] 退出 后台服务优雅停机完成 耗时={}",
        started_at.elapsed().as_millis()
    ));
    APP_SHUTDOWN_STATE.store(APP_SHUTDOWN_STATE_DONE, std::sync::atomic::Ordering::SeqCst);
}

async fn graceful_shutdown_background_services_with_timeout(app: &AppHandle) -> bool {
    match tokio::time::timeout(
        std::time::Duration::from_secs(BACKGROUND_SHUTDOWN_TIMEOUT_SECS),
        graceful_shutdown_background_services(app),
    )
    .await
    {
        Ok(()) => true,
        Err(_) => {
            APP_SHUTDOWN_STATE.store(
                APP_SHUTDOWN_STATE_IDLE,
                std::sync::atomic::Ordering::SeqCst,
            );
            runtime_log_error(format!("[系统] 退出 后台服务自动关闭超过 {} 秒", BACKGROUND_SHUTDOWN_TIMEOUT_SECS));
            false
        }
    }
}

fn graceful_shutdown_background_services_blocking(app: &AppHandle) -> bool {
    tauri::async_runtime::block_on(graceful_shutdown_background_services_with_timeout(app))
}

fn graceful_exit_app(app: &AppHandle, code: i32) {
    if graceful_shutdown_background_services_blocking(app) {
        app.exit(code);
    } else {
        show_background_shutdown_timeout_dialog_then_exit(app, code);
    }
}

fn graceful_restart_app(app: &AppHandle) {
    if graceful_shutdown_background_services_blocking(app) {
        app.restart();
    } else {
        show_background_shutdown_timeout_dialog(app);
    }
}

#[tauri::command(rename = "grok_auth_login")]
async fn grok_auth_login_command(app: AppHandle, input: GrokProviderInput) -> Result<GrokAuthStatus, String> {
    grok_auth_login(app, input).await
}

#[tauri::command(rename = "grok_auth_refresh")]
async fn grok_auth_refresh_command(app: AppHandle, input: GrokProviderInput) -> Result<GrokAuthStatus, String> {
    grok_auth_refresh(app, input).await
}

// 凭证和账号选择文件使用同步文件 IO，交给阻塞线程池处理。
async fn run_grok_file_task(
    task: impl FnOnce() -> Result<GrokAuthStatus, String> + Send + 'static,
) -> Result<GrokAuthStatus, String> {
    // 保持原先三个命令的串行顺序，避免并发读改写同一份账号选择文件。
    static FILE_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let guard = FILE_GATE.lock().await;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        task()
    })
    .await
    .map_err(|err| format!("Grok 凭证文件任务失败：{err}"))?
}

#[tauri::command(rename = "grok_auth_logout")]
async fn grok_auth_logout_command(app: AppHandle, input: GrokProviderInput) -> Result<GrokAuthStatus, String> {
    run_grok_file_task(move || grok_auth_logout(app, input)).await
}

#[tauri::command(rename = "grok_auth_status")]
async fn grok_auth_status_command(app: AppHandle, input: GrokProviderInput) -> Result<GrokAuthStatus, String> {
    run_grok_file_task(move || grok_auth_status(app, input)).await
}

#[tauri::command(rename = "grok_auth_import")]
async fn grok_auth_import_command(app: AppHandle, input: GrokImportInput) -> Result<GrokAuthStatus, String> {
    run_grok_file_task(move || grok_auth_import(app, input)).await
}

/// 窗口事件路由的日志落点：路由 crate 不认识应用的运行时日志，由这里注入，
/// 让「事件未声明受众」这类提示照样进应用内日志面板与落盘文件。
fn route_window_event_log(level: window_event_routing::RouteLogLevel, message: &str) {
    match level {
        window_event_routing::RouteLogLevel::Warn => runtime_log_warn(message.to_string()),
        window_event_routing::RouteLogLevel::Debug => runtime_log_debug(message.to_string()),
    }
}

fn main() {
    // 记录主线程（OS 消息循环线程）：`offload_blocking` 的运行时守卫靠它判定。
    // 必须最先做——任何一次迁移错漏都要能在 debug 构建里当场报出命令名。
    record_main_thread();
    // rustls 0.23 在 ring 与 aws-lc-rs 双 provider 编译进进程时无法自动抉择默认，
    // 首次 TLS 建连即 panic（`Could not automatically determine the process-level CryptoProvider`）。
    // 进程启动即固定用 ring，后续所有 reqwest / tungstenite 共用该默认，不再走自动推导分支。
    let _ = rustls::crypto::ring::default_provider().install_default();
    // 用 args_os 兜住非 UTF-8 参数：std::env::args 在迭代时会 panic，会绕开退出码约定。
    let argv: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    if headless_cli_invocation(&argv) {
        let parsed = match parse_headless_cli_args(&argv) {
            Ok(parsed) => parsed,
            Err(err) => std::process::exit(headless_cli_fail(&err)),
        };
        headless_cli_enter_mode(parsed.minimal_tools);
        std::process::exit(run_headless_cli(parsed));
    }
    // ACP agent 入口：被编辑器以子进程拉起，走 stdio JSON-RPC。
    // 与无头 CLI 同层，不影响不带参数启动的桌面路径。
    if acp_cli_invocation(&argv) {
        std::process::exit(run_acp_agent_cli());
    }

    #[cfg(target_os = "windows")]
    windows_set_process_app_user_model_id();
    // 日志写入层是 tauri-plugin-log：桌面路径的 logger 在 app 构建期安装，
    // 这里只装 panic hook。启动期日志先进内存队列，setup 里 flush 并画启动分隔线。
    install_runtime_log_panic_hook();
    // 窗口事件路由的日志落点尽早装好：任何一次投递都可能用到它。
    window_event_routing::install_log_sink(route_window_event_log);
    unix_extend_process_path_from_login_shell();

    if argv.iter().any(|arg| arg.as_str() == MCP_SCREENSHOT_SERVER_FLAG) {
        // 这条分支不构建 Tauri app，插件装不上：先用 CLI logger 把积压日志落盘。
        runtime_log_switch_to_cli_file_logger();
        if let Err(err) = run_desktop_screenshot_mcp_server() {
            runtime_log_error(format!("[系统] 截图服务 启动失败 错误={err}"));
        }
        return;
    }
    match maybe_run_portable_update_helper_from_args() {
        Ok(true) => {
            runtime_log_switch_to_cli_file_logger();
            return;
        }
        Ok(false) => {}
        Err(err) => {
            runtime_log_error(format!("[系统] 自动更新 便携版 helper 启动失败: {err}"));
            runtime_log_switch_to_cli_file_logger();
            return;
        }
    }

    let _tauri_runtime = match install_tauri_async_runtime() {
        Ok(runtime) => runtime,
        Err(err) => {
            runtime_log_error(format!("[系统] 启动 初始化 Tokio 运行时失败: {err}"));
            runtime_log_switch_to_cli_file_logger();
            return;
        }
    };

    let state = match AppState::new() {
        Ok(state) => state,
        Err(err) => {
            runtime_log_error(format!("[系统] 启动 初始化应用状态失败: {err}"));
            runtime_log_switch_to_cli_file_logger();
            return;
        }
    };
    if let Err(err) = cleanup_portable_update_temp_artifacts_for_current_runtime() {
        runtime_log_error(format!("[系统] 自动更新 清理便携版更新临时文件失败: {err}"));
    }
    if let Err(err) = run_state_migration_if_needed(&state) {
        runtime_log_error(format!("[系统] 启动 执行 state 迁移失败: {err}"));
    }
    // 短 ID 基建：历史数据一次性补号 + 游标校准。只处理还没号的实体，
    // 已分配的号原样保留，重跑幂等。
    if let Err(err) = run_global_short_id_bootstrap(&state) {
        runtime_log_error(format!("[系统] 启动 执行短 ID 迁移失败: {err}"));
    }
    init_last_panic_snapshot_slot(state.last_panic_snapshot.clone());
    {
        let panic_slot = state.last_panic_snapshot.clone();
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            let location = info
                .location()
                .map(|loc| format!("{}:{}", loc.file(), loc.line()))
                .unwrap_or_else(|| "unknown location".to_string());
            let thread_name = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let snapshot = format!(
                "{} thread={} payload={}",
                location.trim(),
                thread_name.trim(),
                payload.trim()
            );
            if let Ok(mut slot) = panic_slot.lock() {
                *slot = Some(snapshot);
            }
            previous_hook(info);
        }));
    }

    let builder = tauri::Builder::default();
    let builder = if cfg!(debug_assertions) {
        runtime_log_info(format!("[系统] 单实例 当前为调试构建，跳过单实例拦截"));
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // 开机自启拉起被单实例拦下时保持静默，不替用户弹窗
            if args.iter().any(|arg| arg.as_str() == AUTOSTART_LAUNCH_FLAG) {
                runtime_log_info("[系统] 单实例 检测到开机自启拉起，已有实例在运行，保持静默".to_string());
                return;
            }
            let chat_is_visible = app
                .get_webview_window("chat")
                .and_then(|window| window.is_visible().ok())
                .unwrap_or(false);
            let target = if chat_is_visible {
                "chat"
            } else {
                match state_read_config_cached(app.state::<AppState>().inner()) {
                    Ok(mut config) => {
                        normalize_app_config(&mut config);
                        startup_window_label_for_config(&config)
                    }
                    Err(err) => {
                        runtime_log_error(format!("[系统] 单实例 读取启动窗口配置失败: {err}"));
                        "chat"
                    }
                }
            };
            if let Err(err) = show_window(app, target) {
                runtime_log_error(format!(
                    "[系统] 单实例 激活已有实例失败 目标窗口={} 错误={}",
                    target, err
                ));
            } else {
                runtime_log_info(format!("[系统] 单实例 已拦截重复启动并激活现有实例 目标窗口={}", target));
            }
        }))
    };

    let ide_context_runtime = IdeContextRuntime::new();

    // 开机自启拉起时，本次启动静默驻留托盘，不弹窗
    let launched_by_autostart = argv.iter().any(|arg| arg.as_str() == AUTOSTART_LAUNCH_FLAG);

    builder
        .plugin(runtime_log_plugin_builder().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_LAUNCH_FLAG]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(state)
        .manage(ide_context_runtime)
        .manage(browser::StateSubscriptions::default())
        .on_page_load(|webview, payload| {
            // 刷新不会销毁窗口，但上一份文档的 JS Channel 已全部失效。
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                webview.state::<browser::StateSubscriptions>().remove_window(webview.label());
                // 上一份文档登记的仓库监听订阅同样作废：旧文档不会再来 stop
                git_panel_watch_release_window(webview.label());
            }
        })
        // 窗口销毁即退订推流：进程与页面保留，最后一个订阅者离开才停 screencast。
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let label = window.label().to_string();
                window.state::<browser::StateSubscriptions>().remove_window(&label);
                git_panel_watch_release_window(&label);
                if let Some(registry) = llm_browser::registry() {
                    tauri::async_runtime::spawn(async move {
                        for manager in registry.managers() {
                            manager.unsubscribe(&label).await;
                        }
                    });
                }
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();
            // 日志插件的 logger 在插件 setup 阶段已装好：先把启动期积压的日志补写出去，
            // 再画启动分隔线（它是区分两次启动的判据）。
            runtime_log_flush_pending();
            runtime_log_write_startup_banner();
            // 在创建任何 WebView 窗口前检查 WebView2 运行时：前端拉不起来时也能收到原生提示。
            #[cfg(target_os = "windows")]
            webview_health::check_webview2_version_at_startup(&app_handle);
            // 执行层 crate 的告警接到同一条日志出口，进程组/作业对象清理失败才有记录。
            pai_exec::set_warn_handler(|message| runtime_log_warn(message.to_string()));
            // 执行层的观测点走信息级，并与停止链用同一时间基准，便于直接相减。
            pai_exec::set_trace_handler(|message| {
                runtime_log_info(format!(
                    "[聊天][停止观测] {} trace_ms={}",
                    message,
                    stop_trace_ms()
                ))
            });
            match app_handle.state::<AppState>().app_handle.lock() {
                Ok(mut handle_slot) => {
                    *handle_slot = Some(app_handle.clone());
                }
                Err(e) => {
                    runtime_log_error(format!("[系统] 启动 写入应用句柄槽位失败: {e}"));
                }
            }
            if let Err(err) = build_tray(&app_handle) {
                runtime_log_error(format!("[系统] 启动 构建托盘失败: {err}"));
            } else {
                runtime_log_info(format!("[系统] 启动 构建托盘完成"));
            }

            // 主窗口由 tauri.conf.json 声明但带 create: false，必须在这里建：
            // 只有建窗器能指定 WebView2 数据目录，内置创建路径不接受该参数。
            if let Err(err) = create_configured_windows(&app_handle) {
                runtime_log_error(format!("[系统] 启动 创建主窗口失败: {err}"));
            }

            // 系统通知的点击处理器：没有这一处注册，点击通知只是一个无人接收的事件，
            // 窗口不会跳出来、也切不到对应会话。窗口已建好，处理器随时可用。
            install_native_notification_action_handler(&app_handle);

            // ========== 阶段 1：最小启动，尽快让前端可见 ==========
            let app_state = app_handle.state::<AppState>();
            // 旧配置键（`assistantDepartmentApiConfigId`）现在由 V11 迁移步骤收口，
            // 不再在启动序列里单独抢救：迁移入口 `run_app_data_migrations_with_state`
            // 就是它唯一的调用方。
            initialize_window_layout_store(&app_handle);
            attach_window_layout_persistence(&app_handle);
            hide_on_close(&app_handle);
            // 已开启自启时按当前可执行文件路径刷新注册项，便携版挪目录后自愈
            refresh_autostart_target(&app_handle);
            // Python 执行器缓存：用户手填或已探测过都直接用记下的路径，从未探测过才探一次并写回配置。
            let python_probe_state = app_handle.state::<AppState>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                python_executor_ensure_ready_at_startup(&python_probe_state);
            });
            let startup_window_label = match state_read_config_cached(app_state.inner()) {
                Ok(mut config) => {
                    normalize_app_config(&mut config);
                    startup_window_label_for_config(&config)
                }
                Err(err) => {
                    runtime_log_error(format!("[系统] 启动 读取启动窗口配置失败: {err}"));
                    "chat"
                }
            };
            if launched_by_autostart {
                runtime_log_info(format!(
                    "[系统] 启动 开机自启拉起，静默驻留托盘，不显示窗口（原启动窗口={startup_window_label}）"
                ));
            } else if let Err(err) = show_window(&app_handle, startup_window_label) {
                runtime_log_error(format!("[系统] 启动 显示启动窗口失败 目标窗口={startup_window_label} 错误={err}"));
                if let Some(window) = app_handle.get_webview_window(startup_window_label) {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            // 消息存储迁移：版本不足时先标记等待（前端轮询可见），再后台自动开跑
            let migration_state = app_handle.state::<AppState>().inner().clone();
            match prepare_message_store_migration_runtime(&migration_state) {
                Ok(true) => {
                    runtime_log_info(format!("[系统] 启动 检测到消息存储待迁移，后台自动开始"));
                    spawn_message_store_migration_task(migration_state);
                }
                Ok(false) => {}
                Err(err) => {
                    runtime_log_error(format!("[系统] 启动 消息存储迁移版本预判失败：{err}"));
                    message_store_migration_runtime_mark_failed(err);
                }
            }
            app_handle
                .state::<AppState>()
                .backend_ready
                .store(true, std::sync::atomic::Ordering::Release);
            runtime_log_info(format!("[系统] 启动 后端已就绪（阶段 1 完成）"));

            // 内置浏览器登记共享 profile 根目录；全应用只拉起一个 Chromium 进程，
            // 每个主会话在其中各自打开自己的页面，退出时统一优雅关闭。
            let browser_profile_root = app_layout_browser_instance_root(
                &app_handle.state::<AppState>().data_path,
            );
            let browser_registry = llm_browser::init(browser_profile_root.clone());
            let browser_bindings = app_handle.state::<browser::StateSubscriptions>().inner().clone();
            let browser_notify_state = app_handle.state::<AppState>().inner().clone();
            browser_registry.set_state_sink(std::sync::Arc::new(move |event| {
                browser::notify_subscribers(&browser_notify_state, &browser_bindings, event);
            }));
            // 会话页面数量上限与关闭通知都由主 crate 注入：`llm-browser` 不反向依赖调度与队列。
            // 上限与调度/记忆 worker 共用同一份进程级并发口径。
            browser_registry.set_process_limit(cpu_concurrency_limit());
            let closed_notice_state = app_handle.state::<AppState>().inner().clone();
            browser_registry.set_on_instance_closed(std::sync::Arc::new(move |notice| {
                let state = closed_notice_state.clone();
                // 提醒入队会碰会话队列与历史落盘，放到阻塞线程池，不占异步 worker。
                tauri::async_runtime::spawn_blocking(move || {
                    browser::deliver_instance_closed_notice(&state, &notice);
                });
            }));
            runtime_log_info(format!(
                "[系统] 启动 内置浏览器实例根目录已登记={}",
                browser_profile_root.display()
            ));
            // 后台维护：逐实例清理超时订阅者（面板无人可见）并回收空闲进程。
            tauri::async_runtime::spawn(browser_registry.clone().run_maintenance());

            // PAI 工具的 HTTP MCP 端点：进程内起、只监听回环，坐标登记后供外部智能体那一轮拼 URL。
            // 起不来只影响队伍工具挂载，不阻断启动，所以单独一个任务、失败只记日志。
            let pai_mcp_state = app_handle.state::<AppState>().inner().clone();
            tauri::async_runtime::spawn(async move {
                pai_mcp_start(pai_mcp_state).await;
            });

            // 一次性清掉历史遗留的 PAI codex 外部会话。当前只巡检并打 dry-run 清单。
            // 默认不随启动执行：扫用户 codex 库这件事要先经用户点头，入口留在管理命令里按需调用。

            start_github_auto_update_worker(app_handle.clone());

            // ========== 阶段 2：异步完成剩余初始化 ==========
            let deferred_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                run_deferred_setup(deferred_handle).await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            show_main_window,
            show_chat_window,
            hide_current_window,
            toggle_current_window_maximize,
            start_current_window_drag,
            set_chat_window_side_expanded,
            set_chat_window_active,
            get_github_update_state,
            check_github_update,
            start_github_update,
            cancel_github_update,
            apply_prepared_github_update,
            get_portable_pending_manual_replace,
            dismiss_portable_pending_manual_replace,
            retry_portable_pending_manual_replace,
            open_portable_pending_dir,
            fetch_project_changelog_markdown,
            get_app_version,
            get_app_runtime_info,
            get_project_repository_url,
            set_github_update_method,
            set_skipped_github_update_version,
            set_ui_language,
            get_autostart_enabled,
            set_autostart_enabled,
            load_config,
            generate_image,
            test_image_to_video,
            check_message_store_migration,
            run_message_store_migration,
            get_message_store_migration_runtime_status,
            confirm_message_store_migration_summary,
            get_storage_usage_overview,
            refresh_storage_usage_overview,
            get_usage_overview,
            refresh_usage_overview,
            get_usage_trail,
            open_storage_usage_item_directory,
            cleanup_storage_legacy_items,
            load_app_bootstrap_snapshot,
            is_backend_ready,
            list_system_fonts,
            list_genai_chat_adapters,
            list_client_user_agents,
            update_record_hotkey,
            update_record_background_wake,
            save_config,
            load_agents,
            load_agents_diagnostics,
            save_agents,
            set_external_agent_enabled,
            get_agent_private_memory_count,
            set_agent_private_memory_enabled,
            set_agent_memory_recall_mode,
            export_agent_private_memories,
            disable_agent_private_memory,
            import_agent_memories,
            load_chat_settings,
            save_chat_settings,
            patch_chat_settings,
            save_agent_avatar,
            clear_agent_avatar,
            read_avatar_data_url,
            generate_agent_avatar,
            list_agent_memes,
            add_agent_meme,
            get_quick_phrases,
            save_quick_phrases,
            delete_agent_meme,
            rename_agent_meme,
            read_chat_image_data_url,
            sync_tray_icon,
            save_conversation_api_settings,
            patch_conversation_api_settings,
            set_agent_primary_api_config,
            get_chat_snapshot,
            list_unarchived_conversations,
            list_unarchived_conversations_changed_since,
            get_conversation_section_orders,
            set_active_unarchived_conversation,
            switch_active_conversation_snapshot,
            get_foreground_conversation_light_snapshot,
            get_foreground_conversation_freshness_snapshot,
            list_transport_conversations,
            list_conversation_create_options,
            get_conversation_workspace_permission,
            select_conversation_workspace_permission,
            save_conversation_workspace_layout,
            list_conversation_workspaces,
            record_conversation_workspace_branch,
            mark_conversation_read,
            set_conversation_plan_mode,
            reset_draft_team_members,
            team_recruit_conversation,
            set_conversation_wheelchair_mode,
            dismiss_conversation_wheelchair_suggestion,
            set_conversation_preferred_model,
            set_conversation_auto_push_remote_contact,
            create_unarchived_conversation,
            open_draft_conversation,
            update_draft_conversation,
            clear_chat_error,
            create_side_chat_conversation,
            create_conversation_branch_from_message,
            branch_unarchived_conversation_from_current,
            export_conversation_share_json,
            import_conversation_share_from_file,
            branch_unarchived_conversation_from_selection,
            forward_unarchived_conversation_selection,
            forward_selection_to_remote_im_contact,
            rename_unarchived_conversation,
            rebind_unarchived_conversation_recipient,
            toggle_unarchived_conversation_pin,
            save_conversation_section_order,
            get_unarchived_conversation_messages,
            get_unarchived_conversation_block_page,
            get_unarchived_conversation_recent_block_messages,
            get_unarchived_conversation_recent_messages,
            get_unarchived_conversation_message_by_id,
            get_tool_result_content,
            list_delegate_conversations,
            read_delegate_messages_after,
            read_delegate_process_messages,
            list_conversation_delegate_statuses,
            list_conversation_background_shell_tasks,
            terminate_conversation_background_shell_task,
            abort_delegate_conversation,
            get_delegate_conversation_messages,
            get_delegate_conversation_block_page,
            delete_delegate_conversation,
            delete_unarchived_conversation,
            get_active_conversation_messages,
            get_active_conversation_messages_before,
            get_active_conversation_messages_after,
            get_active_conversation_compaction_segment_before,
            get_active_conversation_messages_until,
            list_tool_review_batches,
            get_tool_review_current_turn_batch,
            list_tool_review_reports,
            delete_tool_review_report,
            list_tool_review_commit_options,
            get_tool_review_item_detail,
            get_tool_review_batch_details,
            run_tool_review_for_call,
            set_tool_review_item_user_decision,
            run_tool_review_for_batch,
            submit_tool_review_code,
            request_conversation_messages_after_async,
            preview_rewind_conversation_from_message,
            rewind_conversation_from_message,
            get_conversation_storage_health,
            repair_conversation_storage,
            get_prompt_preview,
            get_system_prompt_preview,
            list_archives,
            list_memories,
            delete_memory,
            export_memories,
            preview_export_memories,
            export_memories_to_file,
            export_memories_to_path,
            import_memories,
            preview_import_angel_memories,
            import_angel_memories,
            write_utf8_text_file_to_path,
            write_base64_file_to_path,
            search_memories_mixed,
            search_memories_recall,
            search_chat_history_slices,
            search_conversation_messages,
            sync_memory_embedding_provider,
            test_memory_embedding_provider,
            test_memory_rerank_provider,
            get_memory_provider_bindings,
            get_memory_embedding_sync_progress,
            save_memory_embedding_binding,
            save_memory_rerank_binding,
            memory_rebuild_indexes,
            memory_health_check,
            memory_backup_db,
            memory_restore_db,
            get_archive_messages,
            get_archive_block_page,
            delete_archive,
            unarchive_archive,
            export_archive_to_file,
            import_archives_from_json,
            open_external_url,
            open_workspace_file,
            read_plan_file_content,
            confirm_plan_and_continue,
            submit_chat_message,
            send_chat_message,
            automation_list_tasks,
            send_user_mention_message,
            submit_user_async_delegate,
            bind_active_chat_view_stream,
            unbind_active_chat_view_stream,
            clear_window_chat_view_stream_bindings_command,
            probe_active_chat_view_stream,
             stop_chat_message,
             get_chat_queue_snapshot,
             get_conversation_fast_request_turns,
             recall_chat_queue_event,
             mark_chat_queue_event_guided,
             set_chat_queue_event_held,
             chat_queue_move,
             interrupt_conversation_runtime,
             get_main_session_state_snapshot,
             get_conversation_runtime_snapshot,
            read_local_binary_file,
            queue_local_file_attachment,
            queue_inline_file_attachment,
            attachment_transfer_begin,
            attachment_transfer_chunk,
            attachment_transfer_complete,
            attachment_transfer_abort,
            attachment_ingest_local_path,
            read_local_chat_image_thumbnail,
            read_local_chat_image_original,
            clipboard_write_text,
            clipboard_write_image,
            save_local_chat_image_as,
            stt_transcribe,
            archive_conversation,
            batch_archive_conversations,
            compact_conversation,
            refresh_models,
            codex_get_builtin_models,
            catalog_list_sources,
            catalog_search,
            catalog_install,
            catalog_icon_data_url,
            catalog_skill_descriptions,
            commands::skill_set_enabled,
            commands::skill_remove,
            quick_genai_chat,
            test_embedding_connection,
            test_rerank_connection,
            test_voice_connection,
            resolve_model_adapter_kind,
            fetch_model_metadata,
            export_config_migration_package,
            preview_import_config_migration_package,
            apply_import_config_migration_package,
            codex_get_auth_status,
            codex_get_rate_limits,
            codex_consume_rate_limit_reset_credit,
            codex_start_oauth_login,
            codex_logout,
            grok_auth_status_command,
            grok_auth_login_command,
            grok_auth_refresh_command,
            grok_auth_logout_command,
            grok_auth_import_command,
            check_tools_status,
            list_tool_catalog,
            list_permission_catalog,
            get_image_text_cache_stats,
            clear_image_text_cache,
            list_recent_llm_round_logs,
            get_recent_llm_round_log_section,
            clear_recent_llm_round_logs,
            list_schedule_runs,
            list_recent_runtime_logs,
            list_runtime_logs_since,
            clear_recent_runtime_logs,
            append_runtime_log_probe,
            dump_memory_cache_stats,
            remote_im_list_channels,
            remote_im_list_contacts,
            download_chat_remote_media,
            remote_im_get_contact_conversation_model,
            remote_im_subscribe_contact_dashboard,
            remote_im_sync_contact_dashboard,
            remote_im_unsubscribe_contact_dashboard,
            remote_im_get_default_group_response_guidance,
            remote_im_update_contact_allow_send,
            remote_im_update_contact_allow_send_files,
            remote_im_update_contact_allow_receive,
            remote_im_update_contact_blocked_message_prefixes,
            remote_im_update_contact_behavior,
            remote_im_reconfigure_channel_behavior,
            remote_im_patch_contact_settings,
            remote_im_list_contact_groups,
            remote_im_create_contact_group,
            remote_im_rename_contact_group,
            remote_im_delete_contact_group,
            remote_im_set_contact_group,
            remote_im_batch_patch_contact_settings,
            remote_im_update_contact_activation,
            remote_im_update_contact_remark,
            remote_im_update_contact_route_mode,
            remote_im_update_contact_agent_binding,
            remote_im_update_contact_processing_mode,
            remote_im_update_contact_workspace,
            remote_im_delete_contact,
            remote_im_clear_contact_conversation,
            remote_im_enqueue_message,
            remote_im_list_contact_conversations,
            remote_im_get_contact_conversation_messages,
            remote_im_get_contact_conversation_block_page,
            remote_im_get_channel_status,
            remote_im_get_channel_logs,
            remote_im_get_contact_logs,
            remote_im_restart_channel,
            frontend_ready_start_remote_im_services,
            remote_im_weixin_oc_start_login,
            remote_im_weixin_oc_get_login_status,
            remote_im_weixin_oc_sync_contacts,
            remote_im_weixin_oc_logout,
            qq_official_bind_start,
            qq_official_sync_channel_contacts,
            qq_official_list_guild_boards,
            qq_official_scene_status,
            qq_official_bind_poll,
            qq_official_bind_cancel,
            desktop_screenshot,
            scan_external_agents,
            list_external_agent_models,
            refresh_external_agent_models,
            update_external_agent_cli,
            set_external_agent_model,
            set_conversation_external_model,
            clear_external_agent_context,
            xcap,
            demo_send_native_notification,
            demo_restart_app,
            get_host_runtime_prerequisites,
            install_host_runtime_prerequisite,
            terminal_self_check,
            list_terminal_shell_candidates,
            open_chat_shell_workspace_dir,
            reset_chat_shell_workspace,
            migrate_shell_workspace_directory,
            get_default_chat_shell_workspace_path,
            get_chat_shell_workspace,
            check_git_workspace_root,
            update_chat_shell_workspace_layout,
            upsert_ide_context_snapshot,
            query_ide_context_references,
            get_web_access_info,
            timer_list_timers,
            timer_list_active,
            timer_create_timer,
            timer_update_timer,
            timer_delete_timer,
            kanban::kanban_get_board,
            kanban::kanban_approve_issue,
            theme::commands::pai_theme_load_custom,
            theme::commands::pai_theme_open_dir,
            question_answer,
            question_reject,
            goal_get_current,
            goal_create_goal,
            goal_cancel_goal,
            resolve_terminal_approval,
            approve_terminal_approval_for_session,
            approve_terminal_approval_for_workspace,
            list_pending_terminal_approvals,
            open_file_reader_window_command,
            read_file_reader_file,
            read_file_reader_file_block,
            stat_file_reader_file,
            list_file_reader_directory,
            create_file_reader_directory,
            create_workspace_project,
            list_file_reader_directory_open_targets,
            update_file_reader_watch_targets,
            open_file_reader_directory_target,
            open_file_reader_directory_shell,
            open_local_file_directory,
            open_file_with_default_program,
            open_file_in_vscode,
            save_local_file_as,
            git_panel_repos,
            git_panel_detect,
            git_panel_watch_start,
            git_panel_watch_stop,
            git_panel_discover,
            git_panel_worktrees,
            git_panel_worktree_add,
            git_panel_remember_repo,
            git_panel_status,
            git_panel_head_state,
            git_panel_branch,
            git_panel_diff,
            git_panel_stage,
            git_panel_unstage,
            git_panel_commit,
            git_panel_discard,
            git_panel_stash_list,
            git_panel_stash_create,
            git_panel_stash_apply,
            git_panel_stash_pop,
            git_panel_stash_drop,
            git_panel_stash_files,
            git_panel_branch_list,
            git_panel_branch_create,
            git_panel_branch_delete,
            git_panel_checkout,
            git_panel_checkout_check,
            git_panel_reset_soft,
            git_panel_remote_list,
            git_panel_fetch,
            git_panel_pull,
            git_panel_push,
            git_panel_sync,
            git_panel_log,
            git_panel_show,
            git_panel_commit_files,
            mcp_list_servers,
            mcp_validate_definition,
            mcp_save_server,
            mcp_fix_definition,
            mcp_remove_server,
            mcp_deploy_server,
            mcp_undeploy_server,
            mcp_oauth_login,
            mcp_oauth_cancel,
            mcp_oauth_status,
            mcp_oauth_clear_credentials,
            mcp_list_server_tools,
            mcp_list_server_tools_cached,
            mcp_set_tool_enabled,
            commands::mcp_refresh_mcp_and_skills,
            commands::mcp_list_skills,
            mcp_open_workspace_dir,
            python_executor_get_detected_path,
            open_mcp_get_status,
            open_mcp_set_enabled,
            commands::skill_open_workspace_dir,
            commands::skill_open_item_dir,
            commands::mcp_save_skill,
            commands::mcp_read_skill_file,
            browser::browser_stream_start,
            browser::browser_stream_stop,
            browser::browser_stream_heartbeat,
            browser::browser_stream_set_device,
            browser::browser_get_state,
            browser::browser_unsubscribe_state,
            browser::browser_pick_element,
            browser::browser_hover_element,
            browser::browser_click_point,
            browser::browser_click,
            browser::browser_fill,
            browser::browser_set_device,
            browser::browser_press_key,
            browser::browser_press_sequentially,
            browser::browser_wait_for,
            browser::browser_hover,
            browser::browser_check,
            browser::browser_uncheck,
            browser::browser_drag,
            browser::browser_handle_dialog,
            browser::browser_file_upload,
            browser::browser_recording_start,
            browser::browser_recording_stop,
            browser::browser_open_url,
            browser::browser_navigate_back,
            browser::browser_navigate_forward,
            browser::browser_reload,
            browser::browser_snapshot,
            browser::browser_inspect,
            browser::browser_screenshot,
            browser::browser_console_logs,
            browser::browser_network,
            browser::browser_network_response,
            browser::browser_eval
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|err| {
            // 插件 setup 没跑，pending 里的启动日志和这句错误本来都会随进程退出蒸发。
            runtime_log_switch_to_cli_file_logger();
            runtime_log_error(format!("[系统] 启动 运行 Tauri 应用失败: {err}"));
            std::process::exit(1);
        })
        .run(|_app_handle, event| {
            // 自绘关闭按钮只隐藏窗口。点击 Dock 时复用托盘的异步唤回路径。
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = &event
            {
                dispatch_tray_action(_app_handle, "macOS Dock", "chat");
            }

            // 先 Browser.close 等它自行退出，超时才由作业对象兜底；硬杀会让 profile 弹恢复页。
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(llm_browser::shutdown_all());
            }
        });
}

#[cfg(test)]
mod tests {
    include!("features/tests.rs");
}

#[cfg(test)]
mod startup_runtime_slot_tests {
    use super::*;

    #[test]
    fn claim_async_runtime_slot_should_reject_second_install() {
        let flag = std::sync::atomic::AtomicBool::new(false);
        claim_async_runtime_slot(&flag).expect("第一次占位应成功");
        let err = claim_async_runtime_slot(&flag).expect_err("第二次占位必须被拒，而不是再调 set");
        assert!(
            err.contains("已经设置过"),
            "错误信息应让人看懂发生了什么，实际: {err}"
        );
    }
}
