//! 浏览器工具执行入口：主 crate 只做名称适配，真正的执行与回执整形都在这里。
//!
//! 覆盖最终工具面 9 条：`browser_operate` + 4 条观察工具 + `browser_set_device`
//! + `browser_pick_element` + `browser_gif_start` / `browser_gif_stop` 演示录制。
//! 所有回包都是 `serde_json::Value`，不依赖主 crate 类型。

use std::path::PathBuf;
use std::sync::Arc;

use llm_browser::{
    BrowserError, ColorScheme, DeviceProfile, NetworkEntry, NetworkResponseBody, PageSession,
    SnapshotFull, INIT_SCRIPT_REMOVE_METHOD, PROFILE_PARSE_METHOD, PROFILE_START_METHOD,
    PROFILE_STOP_METHOD,
};
use serde_json::{json, Value};

use crate::executor::run_script;
use crate::host::{
    profile_dir_from_screenshot_dir, recording_dir_from_screenshot_dir, LlmBrowserHost,
    MISSING_PROFILE_DIR_ERROR, MISSING_RECORDING_DIR_ERROR,
};
use crate::script::{parse_script, Action};

/// 工具执行上下文：脚本内截图落盘目录（由主 crate 按应用数据目录注入）。
#[derive(Debug, Clone, Default)]
pub struct ToolContext {
    pub screenshot_dir: Option<PathBuf>,
    /// 调用方会话 id：截图与 `.cpuprofile` 按它落到该会话自己的附件目录。
    pub conversation_id: Option<String>,
    /// 浏览器实例键（队长会话 id）：主会话取自身、队员会话取队长。缺失即报错，不回落默认实例。
    pub browser_instance_key: Option<String>,
}

/// 缺实例键：没有主会话归属就不允许碰浏览器，防止退化成全进程共用。
pub(crate) const MISSING_INSTANCE_KEY_ERROR: &str =
    "浏览器操作失败：当前会话没有浏览器实例键（只有主会话及其队员会话才分配）。\n下一步：把这条错误原文告诉用户，不要重试；需要浏览器请在主会话或队员会话里操作。";

/// 登记表尚未初始化：启动时序错误，不是可重试的浏览器故障。
pub(crate) const REGISTRY_NOT_INITIALIZED_ERROR: &str =
    "浏览器操作失败：内置浏览器登记表尚未初始化（启动阶段未登记 profile 根目录）。\n下一步：把这条错误原文告诉用户，不要重试。";

pub(crate) fn registry_error(err: llm_browser::BrowserRegistryError) -> String {
    format!(
        "浏览器操作失败：{err}\n下一步：检查会话 id 是否被当成实例键传入；把这条错误原文告诉用户，不要重试。"
    )
}

/// 执行一条浏览器工具，返回回执 `Value`；失败返回三段式可读文本。
pub async fn execute_tool(
    tool_name: &str,
    args: &Value,
    ctx: &ToolContext,
) -> Result<Value, String> {
    match tool_name {
        "browser_operate" => operate(args, ctx).await,
        "browser_snapshot" => snapshot(args, ctx).await,
        "browser_inspect" => inspect(args, ctx).await,
        "browser_console_logs" => console_logs(args, ctx).await,
        "browser_network" => network(args, ctx).await,
        "browser_set_device" => set_device(args, ctx).await,
        "browser_pick_element" => pick_element(args, ctx).await,
        "browser_gif_start" => gif_start(ctx).await,
        "browser_gif_stop" => gif_stop(ctx).await,
        other => Err(format!(
            "未知浏览器工具：{other}\n下一步：按浏览器工具名单调用 browser_operate、browser_snapshot 等。"
        )),
    }
}

async fn operate(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let source = arg_required_string(args, "script", "browser_operate")?;
    let timeout_ms = arg_optional_u64(args, "timeoutMs")?;
    let script = parse_script(&source).map_err(|err| {
        format!(
            "浏览器脚本解析失败：{err}\n下一步：按报错行号修正脚本后重新调用 browser_operate。"
        )
    })?;
    let uses_profile = script
        .steps
        .iter()
        .any(|step| matches!(step.action, Action::ProfileStart | Action::ProfileStop { .. }));
    if uses_profile && profile_dir_from_screenshot_dir(ctx.screenshot_dir.as_deref()).is_none() {
        return Err(MISSING_PROFILE_DIR_ERROR.to_string());
    }
    let host = LlmBrowserHost::connect(
        ctx.screenshot_dir.clone(),
        instance_key(ctx)?,
    )
    .await?;
    let receipt = run_script(&host, &script.steps, timeout_ms).await;
    if receipt.ok {
        Ok(receipt.to_value())
    } else {
        Err(receipt.failure_text())
    }
}

async fn snapshot(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let (selector, uid) = target(args, "selector", "uid", false, "browser_snapshot")?;
    let page = page(ctx).await?;
    let full = match (&selector, &uid) {
        (None, None) => page.snapshot().await,
        _ => page.snapshot_subtree(selector.as_deref(), uid.as_deref()).await,
    }
    .map_err(describe_error)?;
    Ok(snapshot_receipt(&full))
}

/// 空串会被回执渲染层整键吞掉（见 `push_tool_value_lines`），空树必须另给一条
/// 明确的说明字段，否则模型只会看到 snapshot 键消失，不知道是「空」还是「没采」。
fn snapshot_receipt(full: &SnapshotFull) -> Value {
    let (text, text_truncated) = truncate_flagged(&full.text, 16_000);
    let mut receipt = json!({
        "url": full.url,
        "title": full.title,
        "nodeCount": full.nodes.len(),
        "snapshotTruncated": full.truncated || text_truncated,
        "snapshot": text,
    });
    if text.trim().is_empty() {
        if let Value::Object(map) = &mut receipt {
            map.insert(
                "snapshotNote".to_string(),
                Value::String(
                    "无障碍树为空：没有采到可读节点（页面可能只有 canvas/图片/iframe，或还没渲染完）。\n下一步：用 browser_operate 的 screenshot 看画面，或改用 eval / browser_pick_element 直接定位；不要对同一页面反复 snapshot。"
                        .to_string(),
                ),
            );
        }
    }
    receipt
}

async fn inspect(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let (selector, uid) = target(args, "selector", "uid", true, "browser_inspect")?;
    let page = page(ctx).await?;
    let result = page
        .inspect(selector.as_deref(), uid.as_deref())
        .await
        .map_err(describe_error)?;
    let mut value = serde_json::to_value(&result).map_err(receipt_serialize_error)?;
    if let Value::Object(map) = &mut value {
        if let Some(truncated) = map.remove("truncated") {
            map.insert("htmlTruncated".to_string(), truncated);
        }
    }
    Ok(value)
}

async fn console_logs(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let level = arg_optional_string(args, "level")?;
    let lines = arg_optional_u64(args, "lines")?
        .map(|n| (n as usize).clamp(1, 500))
        .or(Some(50));
    let page = page(ctx).await?;
    let entries = page.console_logs(level.as_deref(), lines);
    let count = entries.len();
    let entries = serde_json::to_value(&entries).map_err(receipt_serialize_error)?;
    Ok(json!({ "count": count, "entries": entries }))
}

async fn network(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    if let Some(request_id) = arg_optional_string(args, "requestId")? {
        let page = page(ctx).await?;
        let body = page
            .network_response_body(&request_id)
            .await
            .map_err(describe_error)?;
        return Ok(network_body_receipt(body));
    }
    let filter = arg_optional_string(args, "filter")?;
    let url = arg_optional_string(args, "url")?;
    let page = page(ctx).await?;
    let all = filter_network_by_url(page.network_entries(filter.as_deref()), url.as_deref());
    let total = all.len();
    let shown: Vec<_> = all
        .into_iter()
        .skip(total.saturating_sub(100))
        .collect();
    let returned = shown.len();
    let entries = serde_json::to_value(&shown).map_err(receipt_serialize_error)?;
    Ok(json!({ "total": total, "returned": returned, "entries": entries }))
}

/// 空响应体同样会被渲染层吞掉 `body` 键；用一条非空说明 + `bodyChars: 0`
/// 明确告诉模型「是空」而不是「没取到」。
fn network_body_receipt(body: NetworkResponseBody) -> Value {
    let original_chars = body.body.chars().count();
    let mut text = body.body;
    let mut truncated = body.truncated;
    if text.chars().count() > 8_000 {
        text = truncate(&text, 8_000);
        truncated = true;
    }
    let mut receipt = json!({
        "body": text,
        "bodyChars": original_chars,
        "responseTruncated": truncated,
        "base64Encoded": body.base64_encoded,
    });
    if text.trim().is_empty() {
        if let Value::Object(map) = &mut receipt {
            map.insert(
                "bodyNote".to_string(),
                Value::String(
                    "响应体为空：该请求没有返回可显示内容（如 204/304，或响应体已被浏览器丢弃）。\n下一步：看同一条网络清单里的状态码与类型，或换一个 requestId 取；不要对同一 requestId 反复取体。"
                        .to_string(),
                ),
            );
        }
    }
    receipt
}

async fn set_device(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let device = parse_device(args)?;
    let color_scheme = parse_color_scheme(args)?;
    // 模型侧换档保持旧语义：没有实例就先拉起，再改档（前端侧换档只读、不拉起）。
    let key = instance_key(ctx)?;
    let registry = llm_browser::registry().ok_or_else(|| REGISTRY_NOT_INITIALIZED_ERROR.to_string())?;
    let (manager, _page) = registry
        .ensure_running_session(key)
        .await
        .map_err(ensure_running_error)?;
    let viewport = manager
        .set_device_with_scheme(device, color_scheme)
        .await
        .map_err(describe_error)?;
    serde_json::to_value(&viewport).map_err(receipt_serialize_error)
}

async fn pick_element(args: &Value, ctx: &ToolContext) -> Result<Value, String> {
    let (x, x_image) = parse_pick_coordinate(args.get("x"), "x")?;
    let (y, y_image) = parse_pick_coordinate(args.get("y"), "y")?;
    let page = page(ctx).await?;
    let (x, y) = match merge_pick_image_dims(x_image, y_image)? {
        Some((image_width, image_height)) => {
            let (frame_width, frame_height) = page.device_profile().viewport();
            (
                scale_pick_axis(x, image_width, frame_width),
                scale_pick_axis(y, image_height, frame_height),
            )
        }
        None => (x, y),
    };
    match page.pick_element(x, y).await.map_err(describe_error)? {
        Some(picked) => pick_receipt(picked),
        None => {
            let (frame_width, frame_height) = page.device_profile().viewport();
            Ok(json!({
                "picked": false,
                "note": pick_miss_note(x, y, frame_width, frame_height),
            }))
        }
    }
}

/// 未命中不是错误，但必须给出「这次用的坐标在哪个范围」——模型下一枪才知道往哪偏。
fn pick_miss_note(x: f64, y: f64, frame_width: u32, frame_height: u32) -> String {
    format!(
        "帧坐标 ({}, {}) 上没有元素。坐标是帧像素、左上角为原点；当前帧 {}x{}，有效范围 x∈[0,{}] y∈[0,{}]。\n下一步：换一个位置再点一次；或先 browser_snapshot 找到该元素的 uid，再用 browser_inspect 看它的位置尺寸。",
        x.round() as i64,
        y.round() as i64,
        frame_width,
        frame_height,
        frame_width.saturating_sub(1),
        frame_height.saturating_sub(1),
    )
}

/// pick 命中回执。`details` 抓不到时整个键不出现——空对象会被模型当成
/// 「元素没有任何结构信息」，和「这项检查没做」是两回事。
fn pick_receipt(picked: llm_browser::PickedElement) -> Result<Value, String> {
    let rect = serde_json::to_value(&picked.rect).map_err(receipt_serialize_error)?;
    let (html, html_truncated) = truncate_flagged(&picked.outer_html, 500);
    let mut receipt = json!({
        "picked": true,
        "uid": picked.uid,
        "frameRect": rect,
        "frameRectUnit": "帧像素（左上角为原点），与 screenshot 截图同坐标系",
        "htmlTruncated": picked.truncated || html_truncated,
        "outerHtml": html,
    });
    if let Some(details) = &picked.details {
        let details = serde_json::to_value(details).map_err(receipt_serialize_error)?;
        if let Value::Object(map) = &mut receipt {
            map.insert("details".to_string(), details);
        }
    }
    Ok(receipt)
}

/// 开始演示录制：产物目录与截图目录同级（`browser-recordings/`），参数固定走
/// manager 默认值（10fps、最长 15 秒），本工具不接受帧率或时长入参。
async fn gif_start(ctx: &ToolContext) -> Result<Value, String> {
    let output_dir = recording_dir_from_screenshot_dir(ctx.screenshot_dir.as_deref())
        .ok_or_else(|| MISSING_RECORDING_DIR_ERROR.to_string())?;
    let key = instance_key(ctx)?;
    let registry =
        llm_browser::registry().ok_or_else(|| REGISTRY_NOT_INITIALIZED_ERROR.to_string())?;
    let (manager, _page) = registry
        .ensure_running_session(key)
        .await
        .map_err(ensure_running_error)?;
    manager.touch_activity().await;
    let started = manager
        .start_recording(output_dir)
        .await
        .map_err(describe_error)?;
    Ok(json!({
        "recordingId": started.id,
        "fps": started.fps,
        "maxDurationMs": started.max_duration_ms,
        "note": format!(
            "从开始起最长 {}ms 到点自动停止并落盘；之后仍要调 browser_gif_stop 取文件（产物只交一次），并把 path 写进正文告诉用户。",
            started.max_duration_ms
        ),
    }))
}

/// 停止录制并编码落盘。只读登记表，不拉起浏览器：没有实例就没有可停的录制。
async fn gif_stop(ctx: &ToolContext) -> Result<Value, String> {
    let key = instance_key(ctx)?;
    let registry =
        llm_browser::registry().ok_or_else(|| REGISTRY_NOT_INITIALIZED_ERROR.to_string())?;
    let manager = registry.get(key).ok_or_else(|| {
        "浏览器 GIF 录制停止失败：当前会话还没有浏览器实例，没有可停止的录制。\n下一步：先调 browser_gif_start 开始录制；只做页面操作不需要动画时不要调用本工具。".to_string()
    })?;
    manager.touch_activity().await;
    let gif = manager.stop_recording().await.map_err(describe_error)?;
    serde_json::to_value(&gif).map_err(receipt_serialize_error)
}

fn receipt_serialize_error(err: serde_json::Error) -> String {
    format!("浏览器回执序列化失败：{err}\n下一步：把这条错误原文告诉用户，不要重试。")
}

// ── 参数读取 ────────────────────────────────────────────────────────────

fn param_error(what: &str, next: &str) -> String {
    format!("参数错误：{what}。\n下一步：{next}")
}

fn arg_string(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn arg_required_string(args: &Value, key: &str, hint: &str) -> Result<String, String> {
    arg_string(args, key).ok_or_else(|| {
        param_error(
            &format!("缺少必填参数 {key}"),
            &format!("补上 {key} 后重新调用 {hint}；键名与类型见该工具的参数表。"),
        )
    })
}

fn arg_optional_string(args: &Value, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(match text.trim() {
            "" => None,
            trimmed => Some(trimmed.to_string()),
        }),
        Some(_) => Err(param_error(
            &format!("参数 {key} 类型不对（必须是字符串）"),
            &format!("把 {key} 改成字符串后重新调用；键缺失时直接不传该键。"),
        )),
    }
}

fn arg_optional_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| {
            param_error(
                &format!("参数 {key} 类型不对（必须是整数）"),
                &format!("把 {key} 改成整数后重新调用；键缺失时直接不传该键。"),
            )
        }),
    }
}

fn target(
    args: &Value,
    selector_key: &str,
    uid_key: &str,
    required: bool,
    hint: &str,
) -> Result<(Option<String>, Option<String>), String> {
    let selector = arg_optional_string(args, selector_key)?;
    let uid = arg_optional_string(args, uid_key)?;
    match (&selector, &uid) {
        (Some(_), Some(_)) => Err(param_error(
            &format!("{selector_key} 与 {uid_key} 不能同时给，只能二选一"),
            &format!("删掉其中一个再调 {hint}。"),
        )),
        (None, None) if required => Err(param_error(
            &format!("缺少目标：{selector_key} 与 {uid_key} 必须给一个"),
            &format!("先调 browser_snapshot 拿元素 uid，或给出 selector，再调 {hint}。"),
        )),
        _ => Ok((selector, uid)),
    }
}

fn parse_device(args: &Value) -> Result<DeviceProfile, String> {
    let raw = arg_required_string(args, "device", "browser_set_device")?;
    match raw.as_str() {
        "desktop" => Ok(DeviceProfile::Desktop),
        "phone" => Ok(DeviceProfile::Phone),
        "tablet" => Ok(DeviceProfile::Tablet),
        other => Err(param_error(
            &format!("device 取值非法：{other}"),
            "device 只能是 desktop、phone、tablet 三选一，改对后重试。",
        )),
    }
}

fn parse_color_scheme(args: &Value) -> Result<Option<ColorScheme>, String> {
    match arg_optional_string(args, "colorScheme")? {
        None => Ok(None),
        Some(raw) => match raw.as_str() {
            "light" => Ok(Some(ColorScheme::Light)),
            "dark" => Ok(Some(ColorScheme::Dark)),
            "noPreference" => Ok(Some(ColorScheme::NoPreference)),
            other => Err(param_error(
                &format!("colorScheme 取值非法：{other}"),
                "colorScheme 只能是 light、dark、noPreference，改对后重试。",
            )),
        },
    }
}

/// 解析 pick 坐标：数字＝帧像素原样使用；字符串可带 `@图宽x图高` 后缀，
/// 表示「模型在图上看到的坐标 + 这张图的宽高」，由服务端换算到当前视口。
fn parse_pick_coordinate(
    value: Option<&Value>,
    key: &str,
) -> Result<(f64, Option<(f64, f64)>), String> {
    let Some(value) = value else {
        return Err(param_error(
            &format!("缺少必填参数 {key}（帧坐标）"),
            &format!(
                "补上 {key}（数字，或 \"像素@图宽x图高\" 字符串）后重新调用 browser_pick_element；先 browser_snapshot 确认元素位置。"
            ),
        ));
    };
    if let Some(number) = value.as_f64() {
        return Ok((number, None));
    }
    let Some(text) = value.as_str().map(str::trim).filter(|text| !text.is_empty()) else {
        return Err(param_error(
            &format!("参数 {key} 类型不对（必须是数字或坐标字符串）"),
            &format!("把 {key} 改成数字，或 \"像素@图宽x图高\" 字符串（如 \"450@1024x768\"）后重新调用。"),
        ));
    };
    let Some((coordinate, image)) = text.split_once('@') else {
        return text.parse::<f64>().map(|number| (number, None)).map_err(|_| {
            param_error(
                &format!("参数 {key} 格式不对：{text}"),
                "坐标字符串必须写成 \"像素@图宽x图高\"（如 \"450@1024x768\"）；不带 @ 时直接传数字。",
            )
        });
    };
    let coordinate: f64 = coordinate.trim().parse().map_err(|_| {
        param_error(
            &format!("参数 {key} 的坐标不是数字：{text}"),
            "把 @ 前的部分改成数字（如 \"450@1024x768\"）。",
        )
    })?;
    let image = image.trim();
    let (width, height) = match image.split_once(|ch| ch == 'x' || ch == 'X' || ch == ',') {
        Some((width, height)) => (width.trim(), height.trim()),
        None => {
            return Err(param_error(
                &format!("参数 {key} 的图尺寸不是宽x高：{text}"),
                "把 @ 后写成 \"宽x高\"（如 \"1024x768\"），也接受逗号分隔。",
            ))
        }
    };
    let parse_dim = |raw: &str, axis: &str| -> Result<f64, String> {
        raw.parse::<f64>()
            .ok()
            .filter(|dim| dim.is_finite() && *dim > 0.0)
            .ok_or_else(|| {
                param_error(
                    &format!("参数 {key} 的图{axis}不是正数：{text}"),
                    "把 @ 后改成 \"宽x高\"，两维都必须是正数（如 \"1024x768\"）。",
                )
            })
    };
    let width = parse_dim(width, "宽")?;
    let height = parse_dim(height, "高")?;
    if !coordinate.is_finite() {
        return Err(param_error(
            &format!("参数 {key} 的坐标无效：{text}"),
            "把 @ 前的部分改成有限数字。",
        ));
    }
    Ok((coordinate, Some((width, height))))
}

fn merge_pick_image_dims(
    x_image: Option<(f64, f64)>,
    y_image: Option<(f64, f64)>,
) -> Result<Option<(f64, f64)>, String> {
    match (x_image, y_image) {
        (Some(x), Some(y)) if x != y => Err(param_error(
            "x 与 y 的 @图宽x图高 不一致",
            "两处写了不同的图尺寸；只在一处写 @ 后缀，或把两处改成同一张图的宽高。",
        )),
        (Some(dims), _) | (_, Some(dims)) => Ok(Some(dims)),
        _ => Ok(None),
    }
}

fn scale_pick_axis(value: f64, image: f64, frame: u32) -> f64 {
    value / image * f64::from(frame)
}

// ── 页面 / 错误 ─────────────────────────────────────────────────────────

fn instance_key(ctx: &ToolContext) -> Result<&str, String> {
    ctx.browser_instance_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| MISSING_INSTANCE_KEY_ERROR.to_string())
}

pub(crate) fn ensure_running_error(err: llm_browser::EnsureRunningError) -> String {
    match err {
        llm_browser::EnsureRunningError::Registry(err) => registry_error(err),
        llm_browser::EnsureRunningError::Browser(err) => describe_error(err),
    }
}

async fn page(ctx: &ToolContext) -> Result<Arc<PageSession>, String> {
    let key = instance_key(ctx)?;
    let registry = llm_browser::registry().ok_or_else(|| REGISTRY_NOT_INITIALIZED_ERROR.to_string())?;
    registry
        .ensure_running_session(key)
        .await
        .map(|(_manager, page)| page)
        .map_err(ensure_running_error)
}

pub(crate) fn describe_error(err: BrowserError) -> String {
    match &err {
        BrowserError::NoBrowserFound { searched } => {
            let paths: Vec<String> = searched.iter().map(|p| p.display().to_string()).collect();
            format!(
                "浏览器操作失败：本机没有找到可用的 Edge/WebView2 浏览器。\n已搜索：{}\n下一步：把上面的搜索路径原文告诉用户，请用户确认浏览器安装；不要换参数反复重试。",
                paths.join("；")
            )
        }
        BrowserError::AllCandidatesFailed { reasons } => format!(
            "浏览器启动失败。\n原因：{}\n下一步：重新执行一次操作尝试拉起浏览器；仍失败就把原因原文告诉用户。",
            reasons.join("；")
        ),
        BrowserError::UnsupportedPlatform => {
            "浏览器操作失败：当前平台没有内置浏览器的启动路径。\n下一步：告诉用户此平台不支持内置浏览器，不要重试。".to_string()
        }
        BrowserError::Closed => {
            "浏览器连接已关闭。\n下一步：重新执行一次操作即可重新拉起浏览器。".to_string()
        }
        BrowserError::NotRunning => {
            "内置浏览器未在运行。\n下一步：重新执行一次操作即可重新拉起浏览器。".to_string()
        }
        BrowserError::Timeout { operation } => format!(
            "浏览器操作超时：{operation}。\n下一步：先调 browser_snapshot 确认页面当前状态再决定下一步；不要在未确认状态时重复执行点击/提交类操作。"
        ),
        BrowserError::Cdp { method, message } => format!(
            "浏览器协议操作失败（{method}）：{message}\n下一步：{}",
            cdp_error_next_step(method)
        ),
        BrowserError::Viewport {
            device,
            expected,
            actual,
        } => format!(
            "设备档 {device} 未生效：截图尺寸期望 {expected}，实际 {actual}（已重设 emulation 多次仍未跟随）。\n下一步：换一个档位重试一次；仍不生效就告诉用户「内置浏览器的设备档切换没生效」，不要再切档。"
        ),
        BrowserError::NavigationNotStarted { reason } => format!(
            "导航未发出：页面保持原样（原因：{reason}）。\n下一步：直接重试一次导航；仍失败就把这条原因原文告诉用户，不要改调 browser_snapshot 换 uid——页面没变，换 uid 解决不了这个问题。"
        ),
        BrowserError::Launch { path, reason } => format!(
            "浏览器启动失败（{}）：{reason}\n下一步：重新执行一次操作尝试拉起浏览器；仍失败就把原因原文告诉用户。",
            path.display()
        ),
        BrowserError::Pipe { reason } => format!(
            "浏览器通信管道异常：{reason}\n下一步：把这条错误原文告诉用户，不要静默重试。"
        ),
        BrowserError::Profile { reason } => format!(
            "浏览器配置目录准备失败：{reason}\n下一步：把这条错误原文告诉用户，不要静默重试。"
        ),
    }
}

fn cdp_error_next_step(method: &str) -> &'static str {
    match method {
        "Page.navigateToHistoryEntry" | "Page.getNavigationHistory" => {
            "停手改调 navigate 打开目标地址；没有历史页时不要反复 back/forward。"
        }
        "Runtime.evaluate" => {
            "按上面的页面异常原文判断：expression 写错就改写后重试，页面上下文已销毁就等页面稳定后重试；不要原样重复执行。"
        }
        "browser_press_key" | "browser_press_sequentially" => {
            "按合法写法改写 key（如 Enter、Control+a、Shift+Tab）后重试；不要原样重发。"
        }
        "browser_file_upload" => "按 message 把上传路径改成存在文件的绝对路径后重试；目录不能当文件。",
        "DOM.setFileInputFiles" => {
            "目标必须是 input[type=file]：先 browser_snapshot 确认后改选文件框，再按 message 检查路径。"
        }
        "Page.handleJavaScriptDialog" => {
            "弹框已被自动 dismiss 或已处理完，按页面已继续理解，不要重试。"
        }
        "browser_check" | "browser_uncheck" => {
            "radio 不能取消或目标不是 checkbox/radio：改选同组其它钮，或先 browser_snapshot 确认控件类型。"
        }
        "browser_fill" => "目标不是可填元素：先 browser_snapshot 换一个 input/textarea/select 再填。",
        "browser_wait_for" => "按 message 修正等待条件后重试。",
        method if method == PROFILE_START_METHOD => {
            "已在采样中：先执行 profile stop 取回结果，再重新 profile start。"
        }
        method if method == PROFILE_STOP_METHOD => {
            "当前没有进行中的采样：先执行 profile start 再执行 profile stop，不要单独调用 profile stop。"
        }
        method if method == PROFILE_PARSE_METHOD => {
            "浏览器返回的 .cpuprofile 结构异常，无法汇总热点；重新运行一次 profile start/stop，仍失败就把原文告诉用户。"
        }
        method if method == INIT_SCRIPT_REMOVE_METHOD => {
            "指定的注入脚本标识不存在：改用 clear_init_scripts 一次性清空全部首屏注入脚本。"
        }
        "Profiler.stop" => {
            "采样停止未返回 profile 对象：重新执行一次 profile start/stop；若页面崩溃请先 browser_snapshot。"
        }
        "Page.addScriptToEvaluateOnNewDocument" => {
            "首屏注入登记失败：检查 JS 语法与页面状态，确认无误后重试。"
        }
        "Page.navigate" => {
            "按 message 修正 url（必须带协议头，如 https://example.com）后重试；不要换 uid。"
        }
        "Emulation.setDeviceMetricsOverride" => {
            "若 message 指名录制中不能换档，先 browser_gif_stop 停止录制再切；否则换一个档位重试一次；仍不生效把原因告诉用户，按当前截图尺寸继续。"
        }
        "browser_recording_start" => {
            "已有一次 GIF 录制在进行：先 browser_gif_stop 取走产物，再重新 browser_gif_start；同一实例不要并发开多路录制。"
        }
        "browser_recording_stop" => {
            "当前没有进行中的录制：先 browser_gif_start 再 stop；页面操作不需要动画时不要调用 stop。"
        }
        "GIF 编码" => {
            "重新录制一次（browser_gif_start → browser_gif_stop）；仍失败就把原因原文告诉用户。"
        }
        "Page.captureScreenshot" => {
            "先 browser_snapshot 确认页面仍在，再决定是否重试截图；不要连续抓帧。"
        }
        "DOM.getBoxModel"
        | "DOM.querySelector"
        | "DOM.resolveNode"
        | "DOM.getDocument"
        | "Runtime.callFunctionOn"
        | "browser_target"
        | "browser_uid" => {
            "页面结构可能已变化：先 browser_snapshot 拿新 uid，再按新 uid 或选择器重试。"
        }
        _ => {
            "按 message 原文排查原因，不要用原参数重试；需要确认页面现状时再 browser_snapshot。"
        }
    }
}

fn truncate_flagged(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    (out, true)
}

fn truncate(text: &str, max_chars: usize) -> String {
    truncate_flagged(text, max_chars).0
}

/// 与 `filter` 取交集：先按资源类型/失败筛选，再按 URL 子串收窄。
fn filter_network_by_url(entries: Vec<NetworkEntry>, needle: Option<&str>) -> Vec<NetworkEntry> {
    match needle {
        None => entries,
        Some(needle) => entries
            .into_iter()
            .filter(|entry| entry.url.contains(needle))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdp_history_missing_should_point_to_navigate_not_snapshot() {
        let text = describe_error(BrowserError::Cdp {
            method: "Page.navigateToHistoryEntry".to_string(),
            message: "没有上一页".to_string(),
        });
        assert!(text.contains("没有上一页"));
        assert!(text.contains("navigate"));
        assert!(!text.contains("browser_snapshot"));
    }

    #[test]
    fn unknown_tool_is_rejected() {
        let err = futures_block_on(execute_tool("browser_nope", &json!({}), &ToolContext::default()))
            .unwrap_err();
        assert!(err.contains("未知浏览器工具"));
    }

    #[test]
    fn target_requires_exactly_one_addressing() {
        let err = target(
            &json!({ "selector": "#a", "uid": "@n1" }),
            "selector",
            "uid",
            true,
            "browser_inspect",
        )
        .unwrap_err();
        assert!(err.contains("二选一"));
        let err = target(&json!({}), "selector", "uid", true, "browser_inspect").unwrap_err();
        assert!(err.contains("缺少目标"));
    }

    #[test]
    fn network_url_filter_should_keep_only_matching_entries() {
        let entry = |url: &str| NetworkEntry {
            request_id: url.to_string(),
            method: "GET".to_string(),
            url: url.to_string(),
            status: None,
            status_text: None,
            entry_type: None,
            mime_type: None,
            network_failed: false,
            http_failed: false,
            error_text: None,
        };
        let entries = vec![
            entry("https://x.test/api/users"),
            entry("https://x.test/schema.yaml"),
            entry("data:image/svg+xml;base64,AAAA"),
            entry("https://x.test/api/orders"),
        ];
        let filtered = filter_network_by_url(entries.clone(), Some("/api/"));
        let urls: Vec<&str> = filtered.iter().map(|item| item.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://x.test/api/users", "https://x.test/api/orders"]
        );
        assert_eq!(filter_network_by_url(entries, None).len(), 4);
    }

    #[test]
    fn pick_coordinates_should_scale_image_units_to_viewport() {
        // 模型只报「图上看到的坐标 + 图宽高」，服务端换成当前帧像素。
        let (x, x_image) = parse_pick_coordinate(Some(&json!("225@450x300")), "x").unwrap();
        let (y, y_image) = parse_pick_coordinate(Some(&json!("150@450x300")), "y").unwrap();
        let dims = merge_pick_image_dims(x_image, y_image).unwrap();
        assert_eq!(dims, Some((450.0, 300.0)));
        let (image_width, image_height) = dims.unwrap();
        assert_eq!(scale_pick_axis(x, image_width, 900), 450.0, "2 倍放大");
        assert_eq!(scale_pick_axis(y, image_height, 600), 300.0);

        // 图与视口同尺寸时坐标不变；逗号分隔的图尺寸同样接受。
        let (x, image) = parse_pick_coordinate(Some(&json!("450@900,600")), "x").unwrap();
        let (image_width, _) = image.unwrap();
        assert_eq!(scale_pick_axis(x, image_width, 900), 450.0);
    }

    #[test]
    fn pick_coordinates_without_image_dims_stay_frame_pixels() {
        let (x, x_image) = parse_pick_coordinate(Some(&json!(120.5)), "x").unwrap();
        let (y, y_image) = parse_pick_coordinate(Some(&json!("300")), "y").unwrap();
        assert_eq!(x, 120.5);
        assert_eq!(y, 300.0);
        assert_eq!(merge_pick_image_dims(x_image, y_image).unwrap(), None);
    }

    #[test]
    fn pick_coordinates_reject_malformed_image_suffix() {
        for raw in ["450@", "450@1024", "a@1024x768", "450@ax768", "450@0x768"] {
            let err = parse_pick_coordinate(Some(&json!(raw)), "x").unwrap_err();
            assert!(err.contains("参数 x"), "{raw} → {err}");
        }
        let err = parse_pick_coordinate(None, "x").unwrap_err();
        assert!(err.contains("缺少必填参数 x"));
        let err = merge_pick_image_dims(Some((1024.0, 768.0)), Some((800.0, 600.0))).unwrap_err();
        assert!(err.contains("不一致"));
    }

    #[test]
    fn operate_rejects_bad_script_with_line_number() {
        let err = futures_block_on(operate(
            &json!({ "script": "click \"#a\"\nfrobnicate\n" }),
            &ToolContext::default(),
        ))
        .unwrap_err();
        assert!(err.contains("第 2 行"), "{err}");
    }

    #[test]
    fn pick_receipt_should_carry_details_verbatim() {
        let details = llm_browser::PickedElementDetails {
            tag: "button".to_string(),
            id: "submit".to_string(),
            classes: vec!["btn".to_string(), "primary".to_string()],
            path: "form > button#submit".to_string(),
            styles: vec![
                ("width".to_string(), "120px".to_string()),
                ("display".to_string(), "inline-block".to_string()),
            ],
            siblings: vec!["input#name".to_string()],
        };
        let receipt = pick_receipt(picked_element(Some(details))).expect("回执应可序列化");
        let carried = receipt.get("details").expect("details 必须出现");
        assert_eq!(carried["tag"], "button");
        assert_eq!(carried["id"], "submit");
        assert_eq!(carried["classes"], json!(["btn", "primary"]));
        assert_eq!(carried["path"], "form > button#submit");
        assert_eq!(
            carried["styles"],
            json!([["width", "120px"], ["display", "inline-block"]]),
            "styles 必须保持固定键序与 (键, 值) 形状"
        );
        assert_eq!(carried["siblings"], json!(["input#name"]));
    }

    #[test]
    fn pick_receipt_should_omit_details_key_when_absent() {
        let receipt = pick_receipt(picked_element(None)).expect("回执应可序列化");
        let map = receipt.as_object().expect("回执必须是对象");
        assert!(
            !map.contains_key("details"),
            "抓不到详情时不许给空对象或 null，整个键都不出现：{receipt}"
        );
        assert_eq!(receipt["picked"], true);
        assert_eq!(receipt["uid"], "n12");
        assert_eq!(receipt["outerHtml"], "<button>提交</button>");
    }

    #[test]
    fn pick_receipt_should_expose_frame_rect_without_legacy_rect_key() {
        let receipt = pick_receipt(picked_element(None)).expect("回执应可序列化");
        let map = receipt.as_object().expect("回执必须是对象");
        assert!(
            !map.contains_key("rect"),
            "回执只给 frameRect，旧的 rect 键必须消失：{receipt}"
        );
        assert_eq!(receipt["frameRect"]["x"], 1.0);
        assert_eq!(receipt["frameRect"]["y"], 2.0);
        assert_eq!(receipt["frameRect"]["width"], 30.0);
        assert_eq!(receipt["frameRect"]["height"], 40.0);
        let unit = receipt["frameRectUnit"].as_str().unwrap_or_default();
        assert!(unit.contains("帧像素") && unit.contains("左上角"), "{receipt}");
    }

    #[test]
    fn network_body_receipt_should_flag_empty_body_explicitly() {
        let receipt = network_body_receipt(NetworkResponseBody {
            request_id: "req-1".to_string(),
            body: String::new(),
            truncated: false,
            base64_encoded: false,
        });
        let note = receipt["bodyNote"].as_str().unwrap_or_default();
        assert!(note.contains("响应体为空"), "空体必须给显式文案：{receipt}");
        assert!(note.contains("204") && note.contains("requestId"), "{note}");
        assert_eq!(receipt["bodyChars"], 0, "零长度也要有数字信号：{receipt}");
    }

    #[test]
    fn network_body_receipt_should_stay_quiet_when_body_present() {
        let receipt = network_body_receipt(NetworkResponseBody {
            request_id: "req-2".to_string(),
            body: "{\"ok\":true}".to_string(),
            truncated: false,
            base64_encoded: false,
        });
        assert!(receipt.get("bodyNote").is_none(), "{receipt}");
        assert_eq!(receipt["body"], "{\"ok\":true}");
        assert_eq!(receipt["bodyChars"], 11);
    }

    #[test]
    fn snapshot_receipt_should_flag_empty_tree_explicitly() {
        let receipt = snapshot_receipt(&SnapshotFull {
            url: "https://x.test/".to_string(),
            title: "canvas".to_string(),
            nodes: Vec::new(),
            text: String::new(),
            truncated: false,
        });
        let note = receipt["snapshotNote"].as_str().unwrap_or_default();
        assert!(note.contains("无障碍树为空"), "空树必须给显式文案：{receipt}");
        assert!(note.contains("screenshot") && note.contains("eval"), "{note}");
        assert_eq!(receipt["nodeCount"], 0);
    }

    #[test]
    fn snapshot_receipt_should_stay_quiet_when_tree_present() {
        let receipt = snapshot_receipt(&SnapshotFull {
            url: "https://x.test/".to_string(),
            title: "ok".to_string(),
            nodes: Vec::new(),
            text: "- button \"提交\" [n1]".to_string(),
            truncated: false,
        });
        assert!(receipt.get("snapshotNote").is_none(), "{receipt}");
        assert_eq!(receipt["snapshot"], "- button \"提交\" [n1]");
    }

    #[test]
    fn pick_miss_note_should_carry_frame_size_and_valid_range() {
        let note = pick_miss_note(640.4, 799.6, 1280, 800);
        assert!(note.contains("(640, 800)"), "保留本次使用的坐标：{note}");
        assert!(note.contains("1280x800"), "给出当前帧尺寸：{note}");
        assert!(note.contains("x∈[0,1279]"), "给出有效 x 范围：{note}");
        assert!(note.contains("y∈[0,799]"), "给出有效 y 范围：{note}");
        assert!(note.contains("左上角"), "写明原点：{note}");
        assert!(note.contains("browser_snapshot"), "给可执行的替代路径：{note}");
        assert!(note.contains("browser_inspect"), "给可执行的替代路径：{note}");
    }

    #[test]
    fn operate_rejects_profile_without_attachment_dir_before_launch() {
        let err = futures_block_on(execute_tool(
            "browser_operate",
            &json!({ "script": "profile start\nclick \"#a\"\nprofile stop" }),
            &ToolContext::default(),
        ))
        .unwrap_err();
        assert!(err.contains("缺少会话附件目录"), "{err}");
        assert!(err.contains(".cpuprofile"), "{err}");
        assert!(err.contains("下一步："), "{err}");
    }

    #[test]
    fn gif_start_rejects_missing_attachment_dir_before_launch() {
        let err = futures_block_on(execute_tool(
            "browser_gif_start",
            &json!({}),
            &ToolContext::default(),
        ))
        .unwrap_err();
        assert!(err.contains("缺少会话附件目录"), "{err}");
        assert!(err.contains(".gif"), "{err}");
        assert!(err.contains("browser_gif_start") || err.contains("browser_operate"), "{err}");
        assert!(err.contains("下一步："), "{err}");
    }

    #[test]
    fn gif_stop_rejects_missing_instance_key_without_launch() {
        let err = futures_block_on(execute_tool(
            "browser_gif_stop",
            &json!({}),
            &ToolContext::default(),
        ))
        .unwrap_err();
        assert!(err.contains("实例键"), "{err}");
        assert!(err.contains("下一步："), "{err}");
    }

    #[test]
    fn recording_cdp_failures_should_point_to_gif_stop_and_start() {
        let start_busy = describe_error(BrowserError::Cdp {
            method: "browser_recording_start".to_string(),
            message: "已在录制中，请先停止当前录制".to_string(),
        });
        assert!(start_busy.contains("browser_gif_stop"), "{start_busy}");
        assert!(start_busy.contains("browser_gif_start"), "{start_busy}");

        let stop_empty = describe_error(BrowserError::Cdp {
            method: "browser_recording_stop".to_string(),
            message: "当前没有进行中的录制".to_string(),
        });
        assert!(stop_empty.contains("browser_gif_start"), "{stop_empty}");

        let device_locked = describe_error(BrowserError::Cdp {
            method: "Emulation.setDeviceMetricsOverride".to_string(),
            message: "GIF 录制中不能换设备档，请先停止录制".to_string(),
        });
        assert!(device_locked.contains("browser_gif_stop"), "{device_locked}");
    }

    fn picked_element(
        details: Option<llm_browser::PickedElementDetails>,
    ) -> llm_browser::PickedElement {
        llm_browser::PickedElement {
            node_id: 12,
            uid: Some("n12".to_string()),
            outer_html: "<button>提交</button>".to_string(),
            truncated: false,
            rect: llm_browser::ElementRect {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 40.0,
            },
            details,
        }
    }

    fn futures_block_on<F: std::future::Future>(future: F) -> F::Output {
        use std::task::{Context, Poll};
        let waker = std::task::Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut future = Box::pin(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }
}
