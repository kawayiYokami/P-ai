//! 交互面：按 selector/uid 寻址的点击与填写（追加的键盘/等待/悬停等在后续笔续写本文件）。
//!
//! 寻址只有一条路：[`PageSession::resolve_target`]。它把盒模型中心经
//! `ViewportScale` 换到帧坐标，派发与光标回显同源；遮挡判断与目标摘要也在这里
//! 一次算齐，结果里带出来让调用方自己判是否点准，不替它猜成功失败。

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::error::BrowserError;
use crate::page::{quad_center, quad_rect, truncate_chars, PageSession};

/// 点击派发回执的等待宽限：正常处理在毫秒内回执；超过宽限基本是页面在
/// 处理函数里开了模态对话框（confirm/alert），Chromium 会把
/// Input.dispatchMouseEvent 的回执一直压到对话框被处理为止（Edge 无头
/// 实测：压满 10 秒直到自动 dismiss 才返回，期间 handle_dialog 根本没
/// 机会被调用）。超时后先返回把弹框留给 handle_dialog；派发字节已进
/// 管道，后续命令在弹框解除后按原序执行，双击的第二组就此放弃。
const INPUT_DISPATCH_GRACE: Duration = Duration::from_millis(300);

/// 一次交互的目标自述：寻址方式、标签、短摘要与两套坐标矩形。
///
/// 坐标口径与 `browser_inspect` 完全一致：`rect` 是 CSS 像素（与页面内
/// `getBoundingClientRect()` 同口径），`frameRect` 是截图帧像素。两个字段并存是硬要求——
/// 都叫 `rect` 却不带单位，在平板档会差出一个缩放系数。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    pub tag: String,
    pub summary: String,
    /// CSS 像素（视口坐标，与 `getBoundingClientRect()` 一致）。
    pub rect: crate::page::ElementRect,
    /// 截图帧像素（与 `browser_screenshot` 的图同坐标系）。
    pub frame_rect: crate::page::ElementRect,
}

/// 合并版点击的回包。`occluded_by` 有值表示落点正上方盖着别的东西，
/// 本次派发仍已发出（事件会落到遮挡物上），是否生效由调用方结合页面反应判断。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickResult {
    pub point: crate::page::CursorPoint,
    pub target: TargetInfo,
    pub double_click: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occluded_by: Option<String>,
}

/// 填写回包：`value` 是填完后回读到的元素值，不是入参的回显。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FillResult {
    pub target: TargetInfo,
    pub value: String,
}

pub(crate) struct ResolvedTarget {
    node_id: u64,
    tag: String,
    attributes: Map<String, Value>,
    info: TargetInfo,
    /// CSS 视口坐标中心（dispatchMouseEvent / getNodeForLocation 吃这一套）。
    center_css: crate::page::CursorPoint,
    /// 帧像素中心（光标回显与回包用这一套）。两套不可互换，见 ViewportScale 注释。
    center_frame: crate::page::CursorPoint,
}

impl ResolvedTarget {
    fn attr(&self, name: &str) -> Option<String> {
        self.attributes
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_string)
    }
}

fn node_attributes(node: &Value) -> Map<String, Value> {
    let mut attributes = Map::new();
    if let Some(pairs) = node.get("attributes").and_then(Value::as_array) {
        let mut iter = pairs.iter();
        while let (Some(name), Some(value)) = (
            iter.next().and_then(Value::as_str),
            iter.next().and_then(Value::as_str),
        ) {
            attributes.insert(name.to_string(), json!(value));
        }
    }
    attributes
}

impl PageSession {
    /// selector/uid 二选一地定位目标：滚动进视口、取盒模型、换帧坐标、做摘要。
    /// 没有可见盒模型（display:none 等）直接回结构化错误，不拿 (0,0) 硬点。
    pub(crate) async fn resolve_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<ResolvedTarget, BrowserError> {
        let node_id = self.resolve_node_id(selector, uid).await?;
        // 滚进视口是尽力而为：滚不动（已在视口外且页面不可滚）不该掩盖后面的盒模型错误。
        if let Err(err) = self
            .call("DOM.scrollIntoViewIfNeeded", json!({ "nodeId": node_id }))
            .await
        {
            log::warn!(
                "[LLM 浏览器] 跳过 任务=目标滚动进视口 节点号={node_id} 原因={err}"
            );
        }
        let box_model = self
            .call("DOM.getBoxModel", json!({ "nodeId": node_id }))
            .await
            .map_err(|err| BrowserError::Cdp {
                method: "DOM.getBoxModel".to_string(),
                message: format!("目标没有可见盒模型（可能 display:none 或已不在文档中）：{err}"),
            })?;
        let content = box_model
            .get("model")
            .and_then(|model| model.get("content"))
            .and_then(Value::as_array)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.getBoxModel".to_string(),
                message: "返回缺少 content 四边形".to_string(),
            })?;
        let scale = self.viewport_scale().await?;
        // 与 inspect 同一处换算：rect 留 CSS 像素，frameRect 才乘缩放。
        let (rect, frame_rect) =
            crate::page::split_viewport_and_frame_rect(quad_rect(content), scale);
        let (layout_x, layout_y) = quad_center(content);
        let center_css = crate::page::CursorPoint {
            x: layout_x,
            y: layout_y,
            visible: true,
        };
        let center_frame = scale.point_to_frame(center_css);
        let node = self.describe_node(node_id).await?;
        let tag = node
            .get("nodeName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase();
        let attributes = node_attributes(&node);
        let backend_id = node
            .get("backendDOMNodeId")
            .and_then(Value::as_i64)
            .filter(|id| *id > 0);
        let summary = match self
            .call("DOM.getOuterHTML", json!({ "nodeId": node_id }))
            .await
        {
            Ok(outer) => {
                let raw = outer.get("outerHTML").and_then(Value::as_str).unwrap_or_default();
                let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                truncate_chars(&collapsed, 160).0
            }
            Err(_) => String::new(),
        };
        Ok(ResolvedTarget {
            node_id,
            tag: tag.clone(),
            attributes: attributes.clone(),
            center_css,
            center_frame,
            info: TargetInfo {
                selector: selector.map(str::to_string),
                uid: backend_id.map(crate::page::uid_for_backend),
                tag,
                summary,
                rect,
                frame_rect,
            },
        })
    }

    /// 发一个鼠标事件（CSS 视口坐标，dispatchMouseEvent 只认这一套）。
    /// `button` 为 None 时不带按钮字段（mouseMoved 用）。
    pub(crate) async fn dispatch_mouse(
        &self,
        event_type: &str,
        point: crate::page::CursorPoint,
        button: Option<&str>,
        buttons: i64,
        click_count: u32,
        modifiers: u32,
    ) -> Result<(), BrowserError> {
        let mut params = json!({
            "type": event_type,
            "x": point.x,
            "y": point.y,
            "buttons": buttons,
            "clickCount": click_count,
        });
        if let Some(button) = button {
            params["button"] = json!(button);
        }
        if modifiers != 0 {
            params["modifiers"] = json!(modifiers);
        }
        self.call("Input.dispatchMouseEvent", params).await?;
        Ok(())
    }

    /// 在落点做一次（或双击的两次）press/release，并记光标。
    /// 派发用 CSS 点、光标回显用帧点，两套坐标在 [`ResolvedTarget`] 里已分开存。
    /// 回执超过 [`INPUT_DISPATCH_GRACE`] 视为弹框挂起，先返回不干等。
    pub(crate) async fn click_frame_point(
        &self,
        css_point: crate::page::CursorPoint,
        frame_point: crate::page::CursorPoint,
        double_click: bool,
    ) -> Result<(), BrowserError> {
        let counts: &[u32] = if double_click { &[1, 2] } else { &[1] };
        let sequence = async {
            for &count in counts {
                self.dispatch_mouse("mousePressed", css_point, Some("left"), 1, count, 0)
                    .await?;
                self.dispatch_mouse("mouseReleased", css_point, Some("left"), 0, count, 0)
                    .await?;
            }
            Ok::<(), BrowserError>(())
        };
        match tokio::time::timeout(INPUT_DISPATCH_GRACE, sequence).await {
            Ok(result) => result?,
            Err(_) => log::info!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=点击派发等待 原因=回执超时未回（疑似页面模态对话框挂起），弹框留待 handle_dialog 处理"
            ),
        }
        self.record_cursor(frame_point);
        Ok(())
    }

    /// 发键盘事件。modifiers 位值对齐 CDP：Alt=1、Ctrl=2、Meta=4、Shift=8。
    pub(crate) async fn dispatch_key_event(
        &self,
        event_type: &str,
        key: &str,
        code: &str,
        windows_virtual_key_code: i64,
        modifiers: u32,
        text: Option<&str>,
    ) -> Result<(), BrowserError> {
        let mut params = json!({ "type": event_type, "key": key });
        if !code.is_empty() {
            params["code"] = json!(code);
        }
        if windows_virtual_key_code != 0 {
            params["windowsVirtualKeyCode"] = json!(windows_virtual_key_code);
        }
        if modifiers != 0 {
            params["modifiers"] = json!(modifiers);
        }
        if let Some(text) = text {
            params["text"] = json!(text);
        }
        self.call("Input.dispatchKeyEvent", params).await?;
        Ok(())
    }

    /// 落点正上方最顶层节点若不是目标本身（且目标不是它的祖先），回它的自述。
    /// 子元素盖住父容器是常态（点击照样冒泡命中），所以只有真被无关元素盖住才报。
    async fn occluded_by(&self, target: &ResolvedTarget) -> Option<String> {
        // getNodeForLocation 吃**文档** CSS 坐标：视口坐标要补上滚动量，
        // 否则页面一滚动就会拿上方另一个元素当「遮挡物」误报。
        let scroll = self.viewport_geometry().await.ok()?.scroll;
        let document_point = scroll.to_document(target.center_css);
        let (layout_x, layout_y) = (document_point.x, document_point.y);
        let found = self
            .call(
                "DOM.getNodeForLocation",
                json!({
                    "x": layout_x.round() as i64,
                    "y": layout_y.round() as i64,
                    "includeUserAgentShadowDOM": false,
                }),
            )
            .await
            .ok()?;
        let top_node_id = found.get("nodeId").and_then(Value::as_u64).filter(|id| *id != 0)?;
        if top_node_id == target.node_id {
            return None;
        }
        // 沿顶层节点的祖先链找目标：找到说明是「子元素盖父容器」，不算遮挡。
        let mut current = top_node_id;
        for _ in 0..32 {
            let node = self.describe_node(current).await.ok()?;
            match node.get("parentId").and_then(Value::as_u64) {
                Some(parent_id) if parent_id == target.node_id => return None,
                Some(parent_id) if parent_id != 0 => current = parent_id,
                _ => break,
            }
        }
        let top = self.describe_node(top_node_id).await.ok()?;
        let top_attrs = node_attributes(&top);
        let top_tag = top
            .get("nodeName")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_lowercase();
        Some(match top_attrs.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => format!("{top_tag}#{id}"),
            _ => top_tag,
        })
    }

    /// 合并版点击：selector 或 uid 寻址，可选双击；返回落点、目标与遮挡情况。
    pub async fn click_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
        double_click: bool,
    ) -> Result<ClickResult, BrowserError> {
        let target = self.resolve_target(selector, uid).await?;
        let occluded_by = self.occluded_by(&target).await;
        let point = target.center_frame;
        self.click_frame_point(target.center_css, point, double_click).await?;
        Ok(ClickResult {
            point,
            target: target.info,
            double_click,
            occluded_by,
        })
    }

    /// 填写：input/textarea 走真实键盘路径（点击聚焦→全选→insertText），
    /// select 没有键盘填值路径，走设值加 input/change 事件。填完回读实际值自报。
    pub async fn fill_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
        value: &str,
    ) -> Result<FillResult, BrowserError> {
        let target = self.resolve_target(selector, uid).await?;
        let input_type = target.attr("type").unwrap_or_default();
        let readback = if target.tag == "select" {
            let read = self
                .call_function_on(
                    target.node_id,
                    "function(v){ this.value = v; this.dispatchEvent(new Event('input', { bubbles: true })); this.dispatchEvent(new Event('change', { bubbles: true })); return this.value; }",
                    // `Runtime.callFunctionOn` 的 arguments 是 CallArgument 对象数组；
                    // 直接传裸字符串会被协议拒掉，必须包成 `{"value": ...}`。
                    vec![json!({ "value": value })],
                )
                .await?;
            read.as_str().unwrap_or_default().to_string()
        } else if target.tag == "textarea"
            || (target.tag == "input"
                && !matches!(
                    input_type.as_str(),
                    "checkbox" | "radio" | "file" | "submit" | "button" | "image" | "reset"
                        | "hidden"
                ))
        {
            self.click_frame_point(target.center_css, target.center_frame, false).await?;
            // 全选后 insertText 整段替换；派发失败让上层看见，不静默当填好。
            self.dispatch_key_event("keyDown", "a", "KeyA", 65, 2, None)
                .await?;
            self.dispatch_key_event("keyUp", "a", "KeyA", 65, 2, None)
                .await?;
            self.call("Input.insertText", json!({ "text": value })).await?;
            let read = self
                .call_function_on(
                    target.node_id,
                    "function(){ return typeof this.value === 'string' ? this.value : ''; }",
                    Vec::new(),
                )
                .await?;
            read.as_str().unwrap_or_default().to_string()
        } else {
            return Err(BrowserError::Cdp {
                method: "browser_fill".to_string(),
                message: format!(
                    "目标不是可填写元素（input/textarea/select）：tag={} type={}",
                    target.tag, input_type
                ),
            });
        };
        Ok(FillResult {
            target: target.info,
            value: readback,
        })
    }
}

// ---------------------------------------------------------------------------
// 对话框 / 文件上传
// ---------------------------------------------------------------------------

/// 对话框处理回包：处理了哪个弹框、最终接受还是拒绝。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogResult {
    pub accepted: bool,
    pub dialog_type: String,
    pub message: String,
    pub url: String,
}

/// 上传回包。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadResult {
    pub files: Vec<String>,
    pub target: TargetInfo,
}

/// 上传路径校验：非空、绝对路径、存在且是文件。任何一条命不中都明确拒绝，不带病执行。
pub fn validate_upload_paths(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("至少需要一个文件路径".to_string());
    }
    for raw in paths {
        let path = std::path::Path::new(raw);
        if !path.is_absolute() {
            return Err(format!("路径必须是绝对路径：{raw}"));
        }
        if !path.exists() {
            return Err(format!("文件不存在：{raw}"));
        }
        if !path.is_file() {
            return Err(format!("路径不是文件（目录不能上传）：{raw}"));
        }
    }
    Ok(())
}

impl PageSession {
    /// 处理当前挂起的 JS 对话框（alert/confirm/prompt/beforeunload）。
    /// 没有挂起的弹框时明确报错，不假装处理了；处理调用失败时把弹框放回去，
    /// 让重试或超时自动 dismiss 还有机会处理它。
    pub async fn handle_dialog(
        &self,
        accept: bool,
        prompt_text: Option<&str>,
    ) -> Result<DialogResult, BrowserError> {
        let pending = self
            .pending_dialog
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        let Some(pending) = pending else {
            return Err(BrowserError::Cdp {
                method: "Page.handleJavaScriptDialog".to_string(),
                message: "当前没有待处理的对话框（可能已被自动关闭，或页面没有弹框）".to_string(),
            });
        };
        let mut params = json!({ "accept": accept });
        if let Some(prompt_text) = prompt_text {
            params["promptText"] = json!(prompt_text);
        }
        match self.call("Page.handleJavaScriptDialog", params).await {
            Ok(_) => Ok(DialogResult {
                accepted: accept,
                dialog_type: pending.dialog_type,
                message: pending.message,
                url: pending.url,
            }),
            Err(err) => {
                if let Ok(mut guard) = self.pending_dialog.lock() {
                    guard.get_or_insert(pending);
                }
                Err(err)
            }
        }
    }

    /// 上传文件到目标 file input（DOM.setFileInputFiles）。路径先过
    /// [`validate_upload_paths`]，目标不是 file input 直接拒绝。
    pub async fn file_upload(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
        paths: &[String],
    ) -> Result<UploadResult, BrowserError> {
        validate_upload_paths(paths).map_err(|message| BrowserError::Cdp {
            method: "browser_file_upload".to_string(),
            message,
        })?;
        let target = self.resolve_target(selector, uid).await?;
        let input_type = target.attr("type").unwrap_or_default();
        if target.tag != "input" || input_type != "file" {
            return Err(BrowserError::Cdp {
                method: "DOM.setFileInputFiles".to_string(),
                message: format!(
                    "目标不是文件上传框（input[type=file]）：tag={} type={}",
                    target.tag, input_type
                ),
            });
        }
        self.call(
            "DOM.setFileInputFiles",
            json!({ "nodeId": target.node_id, "files": paths }),
        )
        .await?;
        Ok(UploadResult {
            files: paths.to_vec(),
            target: target.info,
        })
    }
}

// ---------------------------------------------------------------------------
// 悬停 / 勾选 / 拖拽
// ---------------------------------------------------------------------------

/// 悬停回包（落点即目标中心帧坐标，光标随之移动）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverResult {
    pub point: crate::page::CursorPoint,
    pub target: TargetInfo,
}

/// 勾选回包：`checked` 是操作后回读的实际状态，`already` 表示本来就已在目标状态未发点击。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub checked: bool,
    pub already: bool,
    pub target: TargetInfo,
}

/// 拖拽回包：起止落点与实际发出的移动步数。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragResult {
    pub from_point: crate::page::CursorPoint,
    pub to_point: crate::page::CursorPoint,
    pub steps: u32,
    pub from_target: TargetInfo,
    pub to_target: TargetInfo,
}

/// 拖拽步数钳制：缺省 10，范围 1–50。
pub fn clamp_drag_steps(steps: Option<u32>) -> u32 {
    steps.unwrap_or(10).clamp(1, 50)
}

/// 拖拽移动点序列（不含起点、含终点），等距插值；`steps` 为移动事件个数。
pub fn drag_path(from: (f64, f64), to: (f64, f64), steps: u32) -> Vec<(f64, f64)> {
    if steps == 0 {
        return vec![to];
    }
    (1..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            (
                from.0 + (to.0 - from.0) * t,
                from.1 + (to.1 - from.1) * t,
            )
        })
        .collect()
}

impl PageSession {
    /// 悬停：鼠标移动到目标中心（buttons=0 的纯 move，触发 mouseover/hover 样式）。
    pub async fn hover_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<HoverResult, BrowserError> {
        let target = self.resolve_target(selector, uid).await?;
        let point = target.center_frame;
        self.dispatch_mouse("mouseMoved", target.center_css, None, 0, 0, 0).await?;
        self.record_cursor(point);
        Ok(HoverResult {
            point,
            target: target.info,
        })
    }

    async fn read_checked(&self, node_id: u64) -> Result<Option<bool>, BrowserError> {
        let value = self
            .call_function_on(
                node_id,
                "function(){ return typeof this.checked === 'boolean' ? this.checked : null; }",
                Vec::new(),
            )
            .await?;
        Ok(value.as_bool())
    }

    /// 勾选/取消勾选，幂等：已在目标状态时不发点击直接回 `already=true`；
    /// 单选钮只能选中不能取消（浏览器语义），取消单选回明确错误而不是假成功。
    pub async fn check_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
        want_checked: bool,
    ) -> Result<CheckResult, BrowserError> {
        let target = self.resolve_target(selector, uid).await?;
        let input_type = target.attr("type").unwrap_or_default();
        if target.tag != "input" || !matches!(input_type.as_str(), "checkbox" | "radio") {
            return Err(BrowserError::Cdp {
                method: "browser_check".to_string(),
                message: format!(
                    "目标不是勾选框（input checkbox/radio）：tag={} type={}",
                    target.tag, input_type
                ),
            });
        }
        let current = self.read_checked(target.node_id).await?.ok_or_else(|| {
            BrowserError::Cdp {
                method: "browser_check".to_string(),
                message: "读不到目标的 checked 状态".to_string(),
            }
        })?;
        if current == want_checked {
            return Ok(CheckResult {
                checked: current,
                already: true,
                target: target.info,
            });
        }
        if input_type == "radio" && !want_checked {
            return Err(BrowserError::Cdp {
                method: "browser_uncheck".to_string(),
                message: "单选钮无法直接取消选中：请选中同组其他单选钮".to_string(),
            });
        }
        self.click_frame_point(target.center_css, target.center_frame, false).await?;
        let after = self.read_checked(target.node_id).await?.ok_or_else(|| {
            BrowserError::Cdp {
                method: "browser_check".to_string(),
                message: "点击后读不到目标的 checked 状态".to_string(),
            }
        })?;
        Ok(CheckResult {
            checked: after,
            already: false,
            target: target.info,
        })
    }

    /// 拖拽：按下起点 → 沿等距路径多次 move（buttons=1）→ 在终点释放。
    pub async fn drag_targets(
        &self,
        from_selector: Option<&str>,
        from_uid: Option<&str>,
        to_selector: Option<&str>,
        to_uid: Option<&str>,
        steps: Option<u32>,
    ) -> Result<DragResult, BrowserError> {
        let from = self.resolve_target(from_selector, from_uid).await?;
        let to = self.resolve_target(to_selector, to_uid).await?;
        // 路径插值与派发在 CSS 空间做；回包落点是帧像素（from_point/to_point）。
        let from_point = from.center_frame;
        let to_point = to.center_frame;
        let step_count = clamp_drag_steps(steps);
        let path = drag_path(
            (from.center_css.x, from.center_css.y),
            (to.center_css.x, to.center_css.y),
            step_count,
        );
        self.dispatch_mouse("mousePressed", from.center_css, Some("left"), 1, 1, 0)
            .await?;
        for (x, y) in &path {
            self.dispatch_mouse(
                "mouseMoved",
                crate::page::CursorPoint {
                    x: *x,
                    y: *y,
                    visible: true,
                },
                Some("left"),
                1,
                0,
                0,
            )
            .await?;
        }
        // 释放处理函数若开模态弹框，回执会压到弹框被处理为止（同
        // INPUT_DISPATCH_GRACE 的口径）；超时先返回，弹框留给 handle_dialog。
        match tokio::time::timeout(
            INPUT_DISPATCH_GRACE,
            self.dispatch_mouse("mouseReleased", to.center_css, Some("left"), 0, 1, 0),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => log::info!(
                "[LLM 浏览器] 跳过 任务=拖拽释放等待 原因=回执超时未回（疑似页面模态对话框挂起），弹框留待 handle_dialog 处理"
            ),
        }
        self.record_cursor(to_point);
        Ok(DragResult {
            from_point,
            to_point,
            steps: path.len() as u32,
            from_target: from.info,
            to_target: to.info,
        })
    }
}

// ---------------------------------------------------------------------------
// 键盘：单键/组合键与逐字符输入
// ---------------------------------------------------------------------------

/// 按键回包：`key` 是调用方给的原始写法（如 `Control+a`），原样回显便于对账。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyResult {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetInfo>,
}

/// 逐字符输入回包。`value` 是目标为 input/textarea 时回读到的值，其余情况不带。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeSequentialResult {
    pub chars: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// 解析后的按键：CDP 的 key/code/vk/modifiers/text 五件套。
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedKey {
    pub modifiers: u32,
    pub key: String,
    pub code: String,
    pub windows_virtual_key_code: i64,
    pub text: Option<String>,
}

fn key_info(part: &str, modifiers: u32) -> Result<ParsedKey, String> {
    let build = |key: &str, code: &str, vk: i64, text: Option<String>| ParsedKey {
        modifiers,
        key: key.to_string(),
        code: code.to_string(),
        windows_virtual_key_code: vk,
        text,
    };
    match part.to_lowercase().as_str() {
        "enter" => return Ok(build("Enter", "Enter", 13, None)),
        "tab" => return Ok(build("Tab", "Tab", 9, None)),
        "escape" | "esc" => return Ok(build("Escape", "Escape", 27, None)),
        "backspace" => return Ok(build("Backspace", "Backspace", 8, None)),
        "delete" | "del" => return Ok(build("Delete", "Delete", 46, None)),
        "insert" => return Ok(build("Insert", "Insert", 45, None)),
        "home" => return Ok(build("Home", "Home", 36, None)),
        "end" => return Ok(build("End", "End", 35, None)),
        "pageup" => return Ok(build("PageUp", "PageUp", 33, None)),
        "pagedown" => return Ok(build("PageDown", "PageDown", 34, None)),
        "arrowup" | "up" => return Ok(build("ArrowUp", "ArrowUp", 38, None)),
        "arrowdown" | "down" => return Ok(build("ArrowDown", "ArrowDown", 40, None)),
        "arrowleft" | "left" => return Ok(build("ArrowLeft", "ArrowLeft", 37, None)),
        "arrowright" | "right" => return Ok(build("ArrowRight", "ArrowRight", 39, None)),
        "space" => return Ok(build(" ", "Space", 32, Some(" ".to_string()))),
        _ => {}
    }
    let lower = part.to_lowercase();
    if let Some(number) = lower.strip_prefix('f') {
        if let Ok(n) = number.parse::<i64>() {
            if (1..=12).contains(&n) {
                return Ok(build(
                    &part.to_uppercase(),
                    &part.to_uppercase(),
                    111 + n,
                    None,
                ));
            }
        }
    }
    let mut chars = part.chars();
    let first = chars.next().ok_or_else(|| "按键不能为空".to_string())?;
    if chars.next().is_some() {
        return Err(format!(
            "不支持的按键：{part}（单字符或 Enter/Tab/Escape/Backspace/Delete/方向键/Home/End/PageUp/PageDown/F1-F12）"
        ));
    }
    let code = if first.is_ascii_alphabetic() {
        format!("Key{}", first.to_ascii_uppercase())
    } else if first.is_ascii_digit() {
        format!("Digit{first}")
    } else {
        match first {
            '-' => "Minus",
            '=' => "Equal",
            '[' => "BracketLeft",
            ']' => "BracketRight",
            ';' => "Semicolon",
            '\'' => "Quote",
            ',' => "Comma",
            '.' => "Period",
            '/' => "Slash",
            '\\' => "Backslash",
            '`' => "Backquote",
            ' ' => "Space",
            _ => "",
        }
        .to_string()
    };
    let vk = if first.is_ascii_graphic() || first == ' ' {
        first.to_ascii_uppercase() as i64
    } else {
        0
    };
    // 带 Ctrl/Alt/Meta 的组合是快捷键，不产生文本输入；Shift 单独不拦截文本。
    let text = if modifiers & (1 | 2 | 4) != 0 {
        None
    } else {
        Some(first.to_string())
    };
    Ok(build(&first.to_string(), &code, vk, text))
}

/// 解析按键写法：单键（`Enter`、`a`）或组合（`Control+a`、`Shift+Tab`）。
pub fn parse_key_combo(input: &str) -> Result<ParsedKey, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("按键不能为空".to_string());
    }
    if trimmed == "+" {
        return key_info("+", 0);
    }
    let parts: Vec<&str> = trimmed.split('+').collect();
    let (modifiers, key_part) = parts.split_at(parts.len() - 1);
    let mut mask: u32 = 0;
    for modifier in modifiers {
        match modifier.trim().to_lowercase().as_str() {
            "ctrl" | "control" => mask |= 2,
            "alt" => mask |= 1,
            "shift" => mask |= 8,
            "meta" | "cmd" | "command" | "super" => mask |= 4,
            other => {
                return Err(format!(
                    "未知修饰键：{other}（支持 Ctrl/Alt/Shift/Meta）"
                ))
            }
        }
    }
    key_info(key_part[0].trim(), mask)
}

/// 等待条件。`TimeoutOnly` 是纯等待（给页面留时间），不校验任何页面状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitCondition {
    TextPresent,
    TextAbsent,
    UrlContains,
    TimeoutOnly,
}

pub fn parse_wait_condition(input: &str) -> Result<WaitCondition, String> {
    match input.trim() {
        "text_present" => Ok(WaitCondition::TextPresent),
        "text_absent" => Ok(WaitCondition::TextAbsent),
        "url_contains" => Ok(WaitCondition::UrlContains),
        "timeout" => Ok(WaitCondition::TimeoutOnly),
        other => Err(format!(
            "未知等待条件：{other}（支持 text_present/text_absent/url_contains/timeout）"
        )),
    }
}

/// 等待超时钳制：缺省 10 秒，范围 100ms–30s。
pub fn clamp_wait_timeout_ms(timeout_ms: Option<u64>) -> u64 {
    timeout_ms.unwrap_or(10_000).clamp(100, 30_000)
}

pub fn wait_condition_met(condition: WaitCondition, haystack: &str, needle: &str) -> bool {
    match condition {
        WaitCondition::TextPresent | WaitCondition::UrlContains => haystack.contains(needle),
        WaitCondition::TextAbsent => !haystack.contains(needle),
        WaitCondition::TimeoutOnly => true,
    }
}

/// 等待回包。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitResult {
    pub condition: String,
    pub elapsed_ms: u64,
    pub url: String,
}

impl PageSession {
    async fn focus_target_best_effort(&self, target: &ResolvedTarget) {
        if let Err(err) = self
            .call("DOM.focus", json!({ "nodeId": target.node_id }))
            .await
        {
            log::warn!(
                "[LLM 浏览器] 跳过 任务=聚焦目标 节点号={} 原因={err}",
                target.node_id
            );
        }
    }

    /// 按一次键（可带组合修饰，给了目标时先聚焦目标）。`Control+a` 这类组合走 modifiers。
    pub async fn press_key(
        &self,
        key: &str,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<KeyResult, BrowserError> {
        let parsed = parse_key_combo(key).map_err(|message| BrowserError::Cdp {
            method: "browser_press_key".to_string(),
            message,
        })?;
        let target_info = match (selector, uid) {
            (None, None) => None,
            _ => {
                let target = self.resolve_target(selector, uid).await?;
                self.focus_target_best_effort(&target).await;
                Some(target.info)
            }
        };
        self.dispatch_key_event(
            "keyDown",
            &parsed.key,
            &parsed.code,
            parsed.windows_virtual_key_code,
            parsed.modifiers,
            parsed.text.as_deref(),
        )
        .await?;
        self.dispatch_key_event(
            "keyUp",
            &parsed.key,
            &parsed.code,
            parsed.windows_virtual_key_code,
            parsed.modifiers,
            None,
        )
        .await?;
        Ok(KeyResult {
            key: key.to_string(),
            target: target_info,
        })
    }

    /// 逐字符输入：每字符一次 keyDown（带 text）+ keyUp，事件序列与真实打字一致；
    /// 与 fill 的区别是 fill 负责整段赋值并回读，这里负责「像人一样敲」的过程。
    pub async fn press_sequentially(
        &self,
        text: &str,
        selector: Option<&str>,
        uid: Option<&str>,
        delay_ms: Option<u64>,
    ) -> Result<TypeSequentialResult, BrowserError> {
        let delay = std::time::Duration::from_millis(delay_ms.unwrap_or(0).min(1000));
        let mut resolved: Option<ResolvedTarget> = None;
        if selector.is_some() || uid.is_some() {
            let target = self.resolve_target(selector, uid).await?;
            self.focus_target_best_effort(&target).await;
            resolved = Some(target);
        }
        let mut chars = 0usize;
        for ch in text.chars() {
            let parsed = key_info(&ch.to_string(), 0).map_err(|message| BrowserError::Cdp {
                method: "browser_press_sequentially".to_string(),
                message: format!("字符 {ch} 无法映射为按键：{message}"),
            })?;
            self.dispatch_key_event(
                "keyDown",
                &parsed.key,
                &parsed.code,
                parsed.windows_virtual_key_code,
                0,
                Some(&ch.to_string()),
            )
            .await?;
            self.dispatch_key_event(
                "keyUp",
                &parsed.key,
                &parsed.code,
                parsed.windows_virtual_key_code,
                0,
                None,
            )
            .await?;
            chars += 1;
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
        let (target_info, value) = match resolved {
            Some(target) => {
                let value = if matches!(target.tag.as_str(), "input" | "textarea") {
                    self.call_function_on(
                        target.node_id,
                        "function(){ return typeof this.value === 'string' ? this.value : ''; }",
                        Vec::new(),
                    )
                    .await
                    .ok()
                    .and_then(|read| read.as_str().map(str::to_string))
                } else {
                    None
                };
                (Some(target.info), value)
            }
            None => (None, None),
        };
        Ok(TypeSequentialResult {
            chars,
            target: target_info,
            value,
        })
    }

    /// 等待条件满足（文本出现/消失、URL 包含）或纯等待后返回；超时回结构化 Timeout 错误。
    pub async fn wait_for(
        &self,
        condition: &str,
        text: Option<&str>,
        url_contains: Option<&str>,
        timeout_ms: Option<u64>,
    ) -> Result<WaitResult, BrowserError> {
        let parsed = parse_wait_condition(condition).map_err(|message| BrowserError::Cdp {
            method: "browser_wait_for".to_string(),
            message,
        })?;
        let needle = match parsed {
            WaitCondition::TextPresent | WaitCondition::TextAbsent => {
                let text = text.filter(|value| !value.is_empty()).ok_or_else(|| {
                    BrowserError::Cdp {
                        method: "browser_wait_for".to_string(),
                        message: format!("{condition} 需要非空 text 参数"),
                    }
                })?;
                text.to_string()
            }
            WaitCondition::UrlContains => {
                let url = url_contains.filter(|value| !value.is_empty()).ok_or_else(|| {
                    BrowserError::Cdp {
                        method: "browser_wait_for".to_string(),
                        message: "url_contains 需要非空 url_contains 参数".to_string(),
                    }
                })?;
                url.to_string()
            }
            WaitCondition::TimeoutOnly => String::new(),
        };
        let budget_ms = clamp_wait_timeout_ms(timeout_ms);
        let started = tokio::time::Instant::now();
        if parsed == WaitCondition::TimeoutOnly {
            tokio::time::sleep(std::time::Duration::from_millis(budget_ms)).await;
            let url = self
                .current_location()
                .await
                .map(|location| location.url)
                .unwrap_or_default();
            return Ok(WaitResult {
                condition: condition.to_string(),
                elapsed_ms: budget_ms,
                url,
            });
        }
        loop {
            let state = self
                .eval("({ href: location.href, text: document.body ? document.body.innerText : '' })")
                .await?;
            let haystack = if parsed == WaitCondition::UrlContains {
                state.get("href").and_then(Value::as_str).unwrap_or_default()
            } else {
                state.get("text").and_then(Value::as_str).unwrap_or_default()
            };
            if wait_condition_met(parsed, haystack, &needle) {
                let url = state
                    .get("href")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                return Ok(WaitResult {
                    condition: condition.to_string(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    url,
                });
            }
            if started.elapsed() >= std::time::Duration::from_millis(budget_ms) {
                return Err(BrowserError::Timeout {
                    operation: format!(
                        "wait_for {condition} 超时（{budget_ms}ms 内未满足，目标：{needle}）"
                    ),
                });
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_info_should_expose_css_and_frame_rect() {
        // 复审 P2-5：click/fill 回执的 target 与 inspect 必须同一套双字段口径。
        // 把 rect 改回帧像素（或删掉 frameRect）这条就红。
        let info = TargetInfo {
            selector: Some("#pickbox".to_string()),
            uid: None,
            tag: "div".to_string(),
            summary: "<div id=\"pickbox\">".to_string(),
            rect: crate::page::ElementRect {
                x: 29.0,
                y: 1017.0,
                width: 200.0,
                height: 80.0,
            },
            frame_rect: crate::page::ElementRect {
                x: 11.54,
                y: 404.72,
                width: 79.59,
                height: 31.84,
            },
        };
        let value = serde_json::to_value(&info).expect("TargetInfo 应可序列化");
        let rect = value.get("rect").expect("必须带 rect（CSS 像素）");
        assert_eq!(rect.get("x").and_then(Value::as_f64), Some(29.0), "rect 应是 CSS 像素原值");
        assert_eq!(rect.get("width").and_then(Value::as_f64), Some(200.0));
        let frame = value
            .get("frameRect")
            .expect("必须带 frameRect（帧像素），否则平板档会差一个缩放系数");
        assert!((frame.get("width").and_then(Value::as_f64).unwrap_or(0.0) - 79.59).abs() < 0.01);
    }

    #[test]
    fn parse_key_combo_should_cover_named_keys_and_chords() {
        let enter = parse_key_combo("Enter").expect("Enter 应可解析");
        assert_eq!(enter.key, "Enter");
        assert_eq!(enter.windows_virtual_key_code, 13);
        assert_eq!(enter.modifiers, 0);

        let chord = parse_key_combo("Control+a").expect("组合键应可解析");
        assert_eq!(chord.modifiers, 2, "Ctrl 位值是 2");
        assert_eq!(chord.key, "a");
        assert_eq!(chord.code, "KeyA");
        assert!(chord.text.is_none(), "Ctrl 组合不产生文本");

        let shift_tab = parse_key_combo("Shift+Tab").expect("Shift+Tab 应可解析");
        assert_eq!(shift_tab.modifiers, 8, "Shift 位值是 8");
        assert_eq!(shift_tab.key, "Tab");

        let single = parse_key_combo("a").expect("单字符应可解析");
        assert_eq!(single.text.as_deref(), Some("a"));

        let f5 = parse_key_combo("F5").expect("F5 应可解析");
        assert_eq!(f5.windows_virtual_key_code, 116);

        assert!(parse_key_combo("").is_err(), "空按键要拒");
        assert!(parse_key_combo("Hyper+a").is_err(), "未知修饰键要拒");
        assert!(parse_key_combo("Foobar").is_err(), "未知多字符键名要拒");
    }

    #[test]
    fn wait_helpers_should_clamp_and_match_four_conditions() {
        assert_eq!(clamp_wait_timeout_ms(None), 10_000, "缺省 10 秒");
        assert_eq!(clamp_wait_timeout_ms(Some(0)), 100, "下限 100ms");
        assert_eq!(clamp_wait_timeout_ms(Some(999_999)), 30_000, "上限 30 秒");
        assert_eq!(clamp_wait_timeout_ms(Some(2_500)), 2_500);

        assert!(wait_condition_met(WaitCondition::TextPresent, "hello world", "world"));
        assert!(!wait_condition_met(WaitCondition::TextPresent, "hello", "world"));
        assert!(wait_condition_met(WaitCondition::TextAbsent, "hello", "world"));
        assert!(!wait_condition_met(WaitCondition::TextAbsent, "hello world", "world"));
        assert!(wait_condition_met(
            WaitCondition::UrlContains,
            "https://x.test/path?q=1",
            "/path"
        ));
        assert!(wait_condition_met(WaitCondition::TimeoutOnly, "", ""));

        assert_eq!(
            parse_wait_condition("text_present").expect("合法条件应解析"),
            WaitCondition::TextPresent
        );
        assert!(parse_wait_condition("exists").is_err(), "未知条件要拒");
    }

    #[test]
    fn drag_path_should_include_endpoint_and_stay_monotonic() {
        assert_eq!(clamp_drag_steps(None), 10, "缺省 10 步");
        assert_eq!(clamp_drag_steps(Some(0)), 1, "下限 1 步");
        assert_eq!(clamp_drag_steps(Some(999)), 50, "上限 50 步");

        let path = drag_path((0.0, 0.0), (100.0, 50.0), 4);
        assert_eq!(path.len(), 4, "steps 就是移动事件个数");
        assert_eq!(path[0], (25.0, 12.5), "第一步是四分之一处，不含起点");
        assert_eq!(path[3], (100.0, 50.0), "最后一步落在终点");
        assert!(
            path.windows(2).all(|pair| pair[1].0 > pair[0].0),
            "x 坐标单调递增：{path:?}"
        );
        assert_eq!(drag_path((1.0, 1.0), (2.0, 2.0), 0), vec![(2.0, 2.0)]);
    }

    #[test]
    fn validate_upload_paths_should_reject_relative_missing_and_directory() {
        let temp_root = std::env::temp_dir();
        let probe = temp_root.join(format!(
            "pai-upload-probe-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("系统时间早于 UNIX 纪元")
                .as_millis()
        ));
        std::fs::write(&probe, "probe").expect("写入探针文件应成功");
        let probe_text = probe.to_string_lossy().to_string();
        let missing = temp_root
            .join("pai-upload-probe-definitely-missing-3f9a1c.txt")
            .to_string_lossy()
            .to_string();

        let accepted = validate_upload_paths(&[probe_text.clone()]);
        let _ = std::fs::remove_file(&probe);
        assert!(accepted.is_ok(), "真实存在的绝对文件路径应通过：{accepted:?}");

        let relative = validate_upload_paths(&["relative-probe.txt".to_string()])
            .expect_err("相对路径必须被拒");
        assert!(relative.contains("绝对路径"), "拒绝原因要点名相对路径：{relative}");

        let missing_err = validate_upload_paths(&[missing]).expect_err("不存在的路径必须被拒");
        assert!(missing_err.contains("不存在"), "拒绝原因要点名不存在：{missing_err}");

        let dir_err = validate_upload_paths(&[temp_root.to_string_lossy().to_string()])
            .expect_err("目录必须被拒");
        assert!(dir_err.contains("不是文件"), "拒绝原因要点名是目录：{dir_err}");

        assert!(validate_upload_paths(&[]).is_err(), "空列表必须被拒");
    }

    #[test]
    fn backend_id_for_uid_should_parse_snapshot_shape_only() {
        use crate::page::backend_id_for_uid;
        assert_eq!(backend_id_for_uid("n42").expect("合法 uid 应解析"), 42);
        for bad in ["", "42", "n", "n0", "n-1", "ax-3", "nx"] {
            assert!(backend_id_for_uid(bad).is_err(), "非法 uid 应被拒：{bad}");
        }
    }
}
