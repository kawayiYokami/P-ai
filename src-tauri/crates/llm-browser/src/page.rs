//! 页面会话：target 创建、导航、加载等待、DOM 读取与坐标点击。
//!
//! 点击使用 `Input.dispatchMouseEvent`，DOM 读取使用
//! `DOM.getDocument` / `DOM.getOuterHTML` / `DOM.getBoxModel`；只有取当前
//! URL/标题用一条只读 `Runtime.evaluate`，不靠它实现页面功能。

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::cpu_profile::{InitScriptRegistry, ProfilerControl};
use crate::error::BrowserError;
use crate::observe::{ConsoleEntry, NetworkEntry, PendingDialog};
use crate::stream::DeviceProfile;
use crate::transport::{CdpConnection, CdpEvent};

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// 导航等待里「主动问一次文档身份」的间隔：事件沉默时靠它兜住 bfcache 恢复。
const NAVIGATION_POLL_INTERVAL: Duration = Duration::from_millis(150);
/// 导航等待超时的 operation 文案（三处超时分支共用同一口径）。
const NAVIGATION_WAIT_OPERATION: &str = "等待页面加载";
/// 取导航基线的**总预算**：从第一拍探测到放弃不超过它。
///
/// 先前按「次数 × 单次探测超时」算账（3 次 × 20s = 60s），最坏再叠加导航命令与落定等待
/// 就顶穿工具超时，用户看到的是一句超时而不是真实错误（三审 P2-A）。
const BASELINE_BUDGET: Duration = Duration::from_secs(2);
const BASELINE_RETRY_INTERVAL: Duration = Duration::from_millis(120);
/// 整条导航命令的总预算：基线探测、导航命令本身、落定等待、落点回读全在里面。
///
/// 各步分别计价最坏是 2s + 20s + 30s + 20s ≈ 72s（历史后退再加一条 20s 命令到 92s），
/// 逼近工具 120s 超时不安全；统一按 60s 算，任何一步都受剩余时间约束。
const NAVIGATION_BUDGET: Duration = Duration::from_secs(60);
/// 元素选取返回的 `outerHtml` 上限：节点可能整页，回传模型前先截断。
const PICKED_OUTER_HTML_MAX_CHARS: usize = 4000;
/// 结构化详情的页面内取值脚本：`this` 是命中的元素，按固定表收六项。
/// 路径父在前最多 6 层；兄弟只取前 6 个，有 id 优先，否则退到文本前 20 字符。
const PICK_DETAILS_JS: &str = r##"function () {
  const tagOf = (node) => (node.tagName ? node.tagName.toLowerCase() : "");
  const styleNames = ["width", "height", "background-color", "border-radius", "border", "color", "font-size", "display"];
  const computed = getComputedStyle(this);
  const classes = Array.from(this.classList || []).slice(0, 4);

  const pathParts = [];
  let node = this;
  while (node && node.nodeType === 1 && pathParts.length < 6) {
    const tag = tagOf(node);
    if (node.id) {
      pathParts.unshift(tag + "#" + node.id);
    } else {
      const layers = Array.from(node.classList || []).slice(0, 2);
      pathParts.unshift(layers.length ? tag + "." + layers.join(".") : tag);
    }
    node = node.parentElement;
  }

  const siblings = [];
  const parent = this.parentElement;
  if (parent) {
    for (const sibling of parent.children) {
      if (sibling === this) continue;
      if (siblings.length >= 6) break;
      const tag = tagOf(sibling);
      if (sibling.id) {
        siblings.push(tag + "#" + sibling.id);
      } else {
        const text = (sibling.textContent || "").replace(/\s+/g, " ").trim().slice(0, 20);
        siblings.push(text ? tag + " \"" + text + "\"" : tag);
      }
    }
  }

  return {
    tag: tagOf(this),
    id: this.id || "",
    classes: classes,
    path: pathParts.join(" > "),
    styles: styleNames.map((name) => [name, computed.getPropertyValue(name)]),
    siblings: siblings
  };
}"##;
/// CDP 对「这个位置没有布局节点」的回答方式：不是回 `nodeId: -1`，而是带这句文案的协议错误。
/// 只有这一层知道这条约定，所以只在这里翻译成 `None`，上层不解析文案。
const NO_NODE_AT_LOCATION: &str = "No node found at given location";

/// 帧坐标上的一个点：与截图帧同坐标系（设备档宽高），
/// 不是前端面板像素：前端显示时按 `面板宽度 / 帧宽` 换算。
/// 从页面布局坐标（`DOM.getBoxModel` 等的口径）到这里的换算走
/// [`ViewportScale`]，调用方不自己乘比例。
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorPoint {
    pub x: f64,
    pub y: f64,
    /// 点过即为 `true`；「从没点过」用整个字段为 `null` 表达，不造 `false`。
    pub visible: bool,
}

/// 矩形，单位同 [`CursorPoint`] 的帧坐标。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// CSS 视口坐标 → 截图帧像素的换算比例。
///
/// 两套坐标系必须分清（真机实测，手机档无 meta viewport 页面）：
/// - `DOM.getBoxModel` / `DOM.getNodeForLocation` / `Input.dispatchMouseEvent`
///   吃的都是 CSS 视口坐标（布局宽 980 那套）；
/// - 截图帧与前端面板坐标是帧像素（设备宽 402 那套），光标回显与 pick 返回的
///   rect 都在这一套里。
/// 比例是 `cssVisualViewport.scale`（980→402 时约为 0.410，桌面与带 meta viewport
/// 的页面为 1），取自 `Page.getLayoutMetrics`。切记不能用两个视口的
/// clientWidth 相除：手机档下两者都是 980，比值恒为 1，永远换算不到帧像素。
/// `scale` 字段拿不到时才退回宽高比兜底（桌面场景两者一致）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportScale {
    pub x: f64,
    pub y: f64,
}

impl ViewportScale {
    /// 由视觉视口的缩放比构造（双轴同比，pinch 缩放本就是均匀的）。
    /// 无效（0/负/NaN/无穷）时回 `None`，让调用方退回宽高比兜底。
    pub fn from_visual_scale(scale: f64) -> Option<Self> {
        if scale > 0.0 && scale.is_finite() {
            Some(Self { x: scale, y: scale })
        } else {
            None
        }
    }

    /// 由布局视口与帧（视觉视口）宽高构造；任一维无效（0/负/NaN）时该维比例为 1。
    pub fn from_layout_frame(layout_width: f64, layout_height: f64, frame_width: f64, frame_height: f64) -> Self {
        fn axis(layout: f64, frame: f64) -> f64 {
            if layout > 0.0 && frame > 0.0 && layout.is_finite() && frame.is_finite() {
                frame / layout
            } else {
                1.0
            }
        }
        Self {
            x: axis(layout_width, frame_width),
            y: axis(layout_height, frame_height),
        }
    }

    pub fn point_to_frame(&self, point: CursorPoint) -> CursorPoint {
        CursorPoint {
            x: point.x * self.x,
            y: point.y * self.y,
            visible: point.visible,
        }
    }

    pub fn rect_to_frame(&self, rect: ElementRect) -> ElementRect {
        ElementRect {
            x: rect.x * self.x,
            y: rect.y * self.y,
            width: rect.width * self.x,
            height: rect.height * self.y,
        }
    }

    /// 帧坐标 → 布局坐标（取元素入参用）。
    ///
    /// `scroll` 是页面已滚动的偏移（CSS 像素）：`DOM.getNodeForLocation` 吃的是
    /// **文档坐标**，而帧/视口坐标都从视口左上角算起，两者差一整个滚动量。
    /// 漏掉这一步的后果是「滚动过的页面里点到的是上方另一个元素」，实测复现过。
    pub fn point_to_layout(&self, frame_x: f64, frame_y: f64, scroll: ScrollOffset) -> (f64, f64) {
        (
            frame_x / self.x + scroll.x,
            frame_y / self.y + scroll.y,
        )
    }

    /// 帧坐标 → CSS 视口坐标（`Input.dispatchMouseEvent` 的入参）。
    ///
    /// 与 [`Self::point_to_layout`] 的唯一区别：**不加滚动量**。鼠标事件按视口坐标派发，
    /// 加上滚动偏移会把点击落到页面上别的元素上。
    pub fn point_to_viewport(&self, frame_x: f64, frame_y: f64) -> (f64, f64) {
        (frame_x / self.x, frame_y / self.y)
    }
}

/// 页面滚动偏移（CSS 像素），取自 `Page.getLayoutMetrics` 的 `cssVisualViewport.pageX/pageY`。
///
/// 它是「视口坐标 → 文档坐标」这一步的唯一来源：`DOM.getBoxModel` 给视口坐标，
/// `DOM.getNodeForLocation` 要文档坐标。两个口径之间就差这一个量。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollOffset {
    pub x: f64,
    pub y: f64,
}

impl ScrollOffset {
    /// 视口坐标 → 文档坐标。
    pub fn to_document(&self, point: CursorPoint) -> CursorPoint {
        CursorPoint {
            x: point.x + self.x,
            y: point.y + self.y,
            visible: point.visible,
        }
    }
}

/// 一次`scroll` 动作的落点：滚到了谁、滚到哪、可滚动空间多大。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollResult {
    pub target: String,
    pub scroll_top: i64,
    pub scroll_height: i64,
    pub client_height: i64,
}

/// 一次取到的坐标换算全部要素：比例 + 滚动偏移。
///
/// 分开取会各查一次 `Page.getLayoutMetrics`，两次之间页面若滚动就会得到互相矛盾的
/// 一对数，所以一次取齐、一起用。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportGeometry {
    pub scale: ViewportScale,
    pub scroll: ScrollOffset,
}

/// 导航等待的判据基线：当前文档的 URL 与时间原点。
///
/// 两个字段任一变化都说明「文档身份变了」：URL 变了是换页，`timeOrigin` 变了是
/// 重建了文档（reload、同 URL 重新导航）。后退/前进取 bfcache 时通常 URL 变，
/// 原地 reload 通常只有 `timeOrigin` 变，所以两个都要看。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentStamp {
    pub url: String,
    pub time_origin: f64,
    /// `document.readyState`：只有 `complete` 才算这次导航真正到岸。
    pub ready_state: String,
}

impl DocumentStamp {
    /// 基线是否可用：URL 与时间原点都得是真值。
    ///
    /// 空基线对任何真实文档都算「变了」，拿它做基线等于把第一拍探测直接判成到岸。
    pub fn is_usable(&self) -> bool {
        !self.url.is_empty() && self.time_origin > 0.0
    }

    /// 相对 `before` 是否已经换过文档。相同 URL 相同时间原点 = 还是原来那一份文档。
    pub fn changed_from(&self, before: &Self) -> bool {
        self.url != before.url
            || (self.time_origin - before.time_origin).abs() > f64::EPSILON
    }

    /// 导航是否已到岸：基线可用、文档换过了、而且新文档已 `complete`。
    ///
    /// 三条缺一不可：
    /// - 基线不可用（`Default`/探测失败）时「变了」恒真，会伪造到岸；
    /// - 只看「文档换了」会把「URL 已提交但资源还在加载」误判成完成；
    /// - 不看 `complete` 时慢资源页面被当成成功，导航命令提前返回。
    pub fn arrived_from(&self, before: &Self) -> bool {
        before.is_usable() && self.changed_from(before) && self.ready_state == "complete"
    }
}

/// 等待导航时的一拍：没事件、来了本会话事件（只当唤醒）、或连接断了。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavTick {
    Idle,
    Event,
    Closed,
}

/// 导航等待的事件来源。真机走 CDP 广播；单测用 `Silent` / `AlwaysEvent` 构造
/// 「事件沉默」「每拍都来迟到事件」两种最容易被判错的形态。
pub(crate) enum NavEventSource<'a> {
    Events(&'a mut broadcast::Receiver<CdpEvent>),
    /// 只给单测用：事件永远沉默。
    #[cfg(test)]
    Silent,
    /// 只给单测用：每拍都来一个（迟到的）会话事件。
    #[cfg(test)]
    AlwaysEvent,
}

type ProbeFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<DocumentStamp, BrowserError>> + Send + 'a>>;

/// 导航等待的核心循环：每拍先等一下事件（当唤醒用），再探一次文档身份。
///
/// 判据只有一条：`document_stamp().arrived_from(before)`。事件从不单独作为到岸证据——
/// 订阅在命令之前建立，上一次导航迟到的 `loadEventFired` 会把这一次直接伪装成完成。
/// 每一拍的事件等待与文档探测都受同一个 `timeout` 约束（探测是 CDP 请求，单条上限 20s，
/// 不并进总预算就会出现「30s 总超时、50s 才返回」）。
///
/// 探测函数与事件源都以参数传入，是为了让「探测失败不许算到岸」「迟到事件不许算到岸」
/// 这两条能被普通（非真机）单测咬住。
pub(crate) async fn await_navigation<'a, P>(
    before: &DocumentStamp,
    timeout: Duration,
    mut probe: P,
    mut source: NavEventSource<'_>,
) -> Result<(), BrowserError>
where
    P: FnMut() -> ProbeFuture<'a>,
{
    let timeout_error = || BrowserError::Timeout {
        operation: NAVIGATION_WAIT_OPERATION.to_string(),
    };
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(timeout_error());
        }
        let slice = remaining.min(NAVIGATION_POLL_INTERVAL);
        let tick = match &mut source {
            NavEventSource::Events(receiver) => {
                match tokio::time::timeout(slice, receiver.recv()).await {
                    Err(_) => NavTick::Idle,
                    Ok(Ok(event)) if event.session_id.is_some() => NavTick::Event,
                    Ok(Ok(_)) => NavTick::Idle,
                    Ok(Err(broadcast::error::RecvError::Lagged(_))) => NavTick::Idle,
                    Ok(Err(broadcast::error::RecvError::Closed)) => NavTick::Closed,
                }
            }
            #[cfg(test)]
            NavEventSource::Silent => {
                tokio::time::sleep(slice).await;
                NavTick::Idle
            }
            #[cfg(test)]
            NavEventSource::AlwaysEvent => {
                tokio::time::sleep(slice.min(Duration::from_millis(10))).await;
                NavTick::Event
            }
        };
        match tick {
            NavTick::Closed => return Err(BrowserError::Closed),
            // 事件只是唤醒：不管来的是 load 还是别的，都靠下面的文档探测定性。
            NavTick::Idle | NavTick::Event => {}
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(timeout_error());
        }
        match tokio::time::timeout(remaining, probe()).await {
            Err(_) => return Err(timeout_error()),
            Ok(Ok(stamp)) if stamp.arrived_from(before) => return Ok(()),
            Ok(Ok(_)) => {}
            Ok(Err(BrowserError::Closed)) => return Err(BrowserError::Closed),
            Ok(Err(err)) => {
                log::debug!("[LLM 浏览器] 跳过 任务=导航文档身份探测 原因={err}");
            }
        }
    }
}

/// 取一条**可用**的文档基线；取不到就失败，绝不拿 `Default` 顶替。
///
/// 总时长受 `budget` 约束（墙钟），不按「次数 × 单次超时」累加：
/// 每次探测都吃掉剩余时间，超预算立即放弃并回最后一次真实错误（三审 P2-A）。
///
/// 探测函数由调用方注入，好让「探测恒失败必须 Err」「空基线必须 Err」这两条
/// 在普通单测里真的跑过生产路径（三审 P3-F）。
pub(crate) async fn probe_baseline<'a, P>(
    budget: Duration,
    mut probe: P,
) -> Result<DocumentStamp, BrowserError>
where
    P: FnMut() -> ProbeFuture<'a>,
{
    let deadline = tokio::time::Instant::now() + budget;
    let mut last: Option<BrowserError> = None;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, probe()).await {
            // 探测自己把预算吃光：按超时收口，不把「没探到」说成「文档没变」。
            Err(_) => {
                last = Some(BrowserError::Timeout {
                    operation: "文档身份探测".to_string(),
                });
                break;
            }
            Ok(Ok(stamp)) if stamp.is_usable() => return Ok(stamp),
            Ok(Ok(_)) => {
                last = Some(BrowserError::Cdp {
                    method: "Runtime.evaluate".to_string(),
                    message: "文档身份探测返回空值（URL 与 performance.timeOrigin 都不可用）"
                        .to_string(),
                });
            }
            Ok(Err(BrowserError::Closed)) => return Err(BrowserError::Closed),
            Ok(Err(err)) => last = Some(err),
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        tokio::time::sleep(BASELINE_RETRY_INTERVAL.min(remaining)).await;
    }
    Err(last.unwrap_or(BrowserError::Cdp {
        method: "Runtime.evaluate".to_string(),
        message: "文档身份探测失败".to_string(),
    }))
}

/// 基线失败 → 对外错误：连接关闭保持原样（要重连），其余包成「导航未发出」。
///
/// 包成专门变体的理由：故障点在命令发出之前，页面与元素 uid 都没变，
/// 下一步是直接重试导航，不是去 snapshot 换 uid（三审 P2-C）。
fn baseline_failure_error(err: BrowserError) -> BrowserError {
    match err {
        BrowserError::Closed => BrowserError::Closed,
        other => BrowserError::NavigationNotStarted {
            reason: other.to_string(),
        },
    }
}

/// 取 URL 与标题的只读求值参数：当前落点回读的两条路径（无预算 / 受导航预算）共用一份。
fn location_eval_params() -> Value {
    json!({
        "expression": "({url: location.href, title: document.title || ''})",
        "returnByValue": true,
    })
}

/// 把 `Runtime.evaluate` 的回包读成 [`NavResult`]；字段缺失按空串，不按失败。
fn parse_location(result: &Value) -> NavResult {
    let value = result.get("result").and_then(|item| item.get("value"));
    NavResult {
        url: value
            .and_then(|item| item.get("url"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        title: value
            .and_then(|item| item.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    }
}

/// 直接滚目标元素：负的 delta 就是向上，不做绝对值截断。
/// target 自述带 `#id`，没有 id 时取前两个类名——回执要能认出容器，不能只剩泛化的 `div`。
const SCROLL_ELEMENT_FUNCTION: &str = "function(delta){this.scrollBy(0, delta); return {target: this.tagName.toLowerCase() + (this.id ? '#' + this.id : (this.classList && this.classList.length ? '.' + Array.prototype.slice.call(this.classList,0,2).join('.') : '')), scrollTop: Math.round(this.scrollTop), scrollHeight: this.scrollHeight, clientHeight: this.clientHeight};}";

/// `Runtime.callFunctionOn` 的 `arguments` 是 `CallArgument[]`，每项必须是 `{ value }` 对象；
/// 塞裸数字会被协议层判 `Invalid parameters`（定向滚动曾因此整条不可用）。
fn scroll_call_arguments(delta: i64) -> Vec<Value> {
    vec![json!({ "value": delta })]
}

/// 无目标时从焦点元素向上找第一个可滚动祖先；找不到才退回整页滚动。
const SCROLL_FOCUSED_FUNCTION: &str = "(function(delta){function canScroll(el){var style=getComputedStyle(el);return (style.overflowY==='auto'||style.overflowY==='scroll'||style.overflowY==='overlay')&&el.scrollHeight>el.clientHeight+1;}var el=document.activeElement;if(!el||el===document.body||el===document.documentElement){el=document.elementFromPoint(window.innerWidth/2, window.innerHeight/2);}while(el&&el!==document.body&&el!==document.documentElement){if(canScroll(el)){el.scrollBy(0,delta);return {target: el.tagName.toLowerCase()+(el.id?'#'+el.id:(el.classList&&el.classList.length?'.'+Array.prototype.slice.call(el.classList,0,2).join('.'):'')), scrollTop: Math.round(el.scrollTop), scrollHeight: el.scrollHeight, clientHeight: el.clientHeight};}el=el.parentElement;}window.scrollBy(0,delta);return {target:'document', scrollTop: Math.round(window.scrollY), scrollHeight: document.documentElement.scrollHeight, clientHeight: window.innerHeight};})";

fn parse_scroll_result(value: &Value) -> ScrollResult {
    ScrollResult {
        target: value
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string(),
        scroll_top: value.get("scrollTop").and_then(Value::as_i64).unwrap_or(0),
        scroll_height: value
            .get("scrollHeight")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        client_height: value
            .get("clientHeight")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    }
}

/// 导航目标与当前 URL 的关系，决定是否需要等文档事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavigationPlan {
    /// 完全同址：`Page.navigate` 不会产生新文档事件，改为 reload。
    Reload,
    /// 只有 hash 不同：同文档导航，命令发完即成功，不等待。
    SameDocument,
    /// 换文档：正常导航并等待。
    FreshDocument,
}

fn strip_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

fn navigation_plan(current: &str, target: &str) -> NavigationPlan {
    // 裸 `#/route` 由浏览器解析为「当前文档 + 新 hash」，先按同一口径展开再比较。
    let target = if let Some(fragment) = target.strip_prefix('#') {
        format!("{}#{fragment}", strip_fragment(current))
    } else {
        target.to_string()
    };
    if target == current {
        NavigationPlan::Reload
    } else if strip_fragment(&target) == strip_fragment(current) {
        NavigationPlan::SameDocument
    } else {
        NavigationPlan::FreshDocument
    }
}

/// 一次导航的落点：当前 URL 与标题（标题拿不到时为空串，不算失败）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NavResult {
    pub url: String,
    pub title: String,
}

/// 元素选取结果；`rect` 已归一到帧坐标。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedElement {
    /// 命中节点的 backend 节点号；前端消费的是 `uid`，这里只为兼容保留。
    pub node_id: u64,
    /// a11y 快照口径的句柄（`n<后端节点号>`）；拿不到后端节点号时是 `null`，
    /// 前端标注照常工作，模型则用选择器寻址。
    pub uid: Option<String>,
    /// 已截断到 [`PICKED_OUTER_HTML_MAX_CHARS`] 字符。
    pub outer_html: String,
    pub truncated: bool,
    pub rect: ElementRect,
    /// 结构化详情；抓取失败时为 `None`，不影响 pick 本身（fail-open）。
    pub details: Option<PickedElementDetails>,
}

/// pick 的结构化详情：标签、DOM 路径、关键样式、兄弟元素。
///
/// `styles` 是固定键表的 `(CSS 属性名, 值)` 对，顺序不能随页面变。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedElementDetails {
    pub tag: String,
    /// 空串表示元素没有 id。
    pub id: String,
    /// 最多前 4 个。
    pub classes: Vec<String>,
    /// 如 `div.card > div.row > input#t1`，父在前，最多 6 层。
    pub path: String,
    pub styles: Vec<(String, String)>,
    /// 最多前 6 个，形如 `input#t2` 或 `button "提交"`。
    pub siblings: Vec<String>,
}

/// 捕获模式的悬停预览：帧坐标高亮矩形 + 元素名标签（如 `div.card`）。
///
/// 与 [`PickedElement`] 的分工：这里不带 outerHTML，只服务高频悬停（约 80ms 一次）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverElement {
    /// 帧坐标系，与 [`PickedElement::rect`] 同口径。
    pub rect: ElementRect,
    /// 形如 `div.card`；无 class 或首个 class 过长时只有 tag。
    pub label: String,
}

#[derive(Clone)]
pub struct PageSession {
    connection: Arc<CdpConnection>,
    target_id: String,
    session_id: String,
    /// 最近一次点击落点；随截图帧回传，让用户看得见 LLM 的鼠标在哪里。
    cursor: Arc<Mutex<Option<CursorPoint>>>,
    /// 控制台环形缓冲（上限在 observe 层定）；后台事件任务写入，命令读取。
    pub(crate) console_entries: Arc<Mutex<VecDeque<ConsoleEntry>>>,
    /// 网络条目缓冲（按 requestId upsert）；同上一个写入者。
    pub(crate) network_entries: Arc<Mutex<VecDeque<NetworkEntry>>>,
    /// 待处理的 JS 对话框；事件任务暂存，`handle_dialog` 消费，超时自动 dismiss。
    pub(crate) pending_dialog: Arc<Mutex<Option<PendingDialog>>>,
    /// 当前设备档（manager 经 apply_device 写入）；截图/GIF 尺寸自报以它为准。
    device_profile: Arc<Mutex<DeviceProfile>>,
    /// 截图互斥：推流、单帧截图、GIF 录制共用这一把锁，同一时刻只许一个
    /// `Page.captureScreenshot` 在飞，绝不让两个定时器互抢同一条 CDP 管道。
    capture_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) profiler: Arc<ProfilerControl>,
    pub(crate) init_scripts: Arc<InitScriptRegistry>,
}

type PickFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, BrowserError>> + Send + 'a>>;

/// `pick_element` 的 CDP 注入面：单测用它模拟「命中测试回 backendNodeId」的响应，
/// 生产实现直连 [`PageSession`]。
pub(crate) trait PickElementSurface {
    fn pick_geometry<'a>(&'a self) -> PickFuture<'a, ViewportGeometry>;
    fn pick_call<'a>(&'a self, method: &'a str, params: Value) -> PickFuture<'a, Value>;
}

impl PickElementSurface for PageSession {
    fn pick_geometry<'a>(&'a self) -> PickFuture<'a, ViewportGeometry> {
        Box::pin(self.viewport_geometry())
    }

    fn pick_call<'a>(&'a self, method: &'a str, params: Value) -> PickFuture<'a, Value> {
        Box::pin(self.call(method, params))
    }
}

/// 元素选取的实现主体；CDP 访问经 [`PickElementSurface`] 注入，便于单测。
async fn pick_element_on<S: PickElementSurface + ?Sized>(
    surface: &S,
    x: f64,
    y: f64,
    target_id: &str,
    device: DeviceProfile,
) -> Result<Option<PickedElement>, BrowserError> {
    let geometry = surface.pick_geometry().await?;
    let (layout_x, layout_y) = geometry.scale.point_to_layout(x, y, geometry.scroll);
    let location = json!({
        // CDP 要整数坐标；传浮点会直接回 "Invalid parameters"。
        "x": layout_x.round() as i64,
        "y": layout_y.round() as i64,
        "includeUserAgentShadowDOM": false,
    });
    log::info!(
        target: "p_ai",
        "[LLM 浏览器] 开始 任务=元素选取 阶段=换算 帧坐标=({x}, {y}) 缩放=({}, {}) 滚动=({}, {}) 取整布局=({}, {}) target={target_id} 设备={device:?}",
        geometry.scale.x,
        geometry.scale.y,
        geometry.scroll.x,
        geometry.scroll.y,
        layout_x.round() as i64,
        layout_y.round() as i64,
    );
    let found = match surface.pick_call("DOM.getNodeForLocation", location).await {
        Ok(value) => value,
        Err(BrowserError::Cdp { method, message })
            if method == "DOM.getNodeForLocation" && message.contains(NO_NODE_AT_LOCATION) =>
        {
            log::info!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=元素选取 原因=该位置没有元素 帧坐标=({x}, {y}) 布局坐标=({layout_x}, {layout_y}) 取整布局=({}, {}) target={target_id} 原始返回={message}",
                layout_x.round() as i64,
                layout_y.round() as i64,
            );
            return Ok(None);
        }
        Err(err) => return Err(err),
    };
    let found_node_id = found.get("nodeId").and_then(Value::as_i64).unwrap_or(0);
    // `DOM.getOuterHTML` / `DOM.getBoxModel` 都直接接受 `backendNodeId`，不需要
    // frontend nodeId（后者由 `DOM.getDocument` 建立映射，没建立过时
    // `DOM.getNodeForLocation` 只回 backendNodeId）。拿不到 backend 号才算命中
    // 测试本身异常。
    let Some(backend_id) = found
        .get("backendNodeId")
        .and_then(Value::as_i64)
        .filter(|backend_id| *backend_id > 0)
    else {
        log::warn!(
            target: "p_ai",
            "[LLM 浏览器] 跳过 任务=元素选取 原因=命中测试异常 节点号={found_node_id} 帧坐标=({x}, {y}) 布局坐标=({layout_x}, {layout_y}) 取整布局=({}, {}) target={target_id} 原始返回={found}",
            layout_x.round() as i64,
            layout_y.round() as i64,
        );
        return Ok(None);
    };

    // `DOM.describeNode` 的 Node 结构里没有 outerHTML，要单独取。
    let described = surface
        .pick_call("DOM.getOuterHTML", json!({ "backendNodeId": backend_id }))
        .await?;
    let outer_html = described
        .get("outerHTML")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (outer_html, truncated) = truncate_chars(outer_html, PICKED_OUTER_HTML_MAX_CHARS);

    let box_model = surface
        .pick_call("DOM.getBoxModel", json!({ "backendNodeId": backend_id }))
        .await?;
    let content = box_model
        .get("model")
        .and_then(|model| model.get("content"))
        .and_then(Value::as_array)
        .ok_or_else(|| BrowserError::Cdp {
            method: "DOM.getBoxModel".to_string(),
            message: "返回缺少 content 四边形".to_string(),
        })?;
    let rect = geometry.scale.rect_to_frame(quad_rect(content));
    // 结构化详情是附加项：任何一步失败都只记日志并给 `None`，不能拖垮 pick。
    let details = match pick_element_details_on(surface, backend_id).await {
        Ok(details) => Some(details),
        Err(err) => {
            log::warn!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=元素选取 阶段=结构化信息 backend节点={backend_id} target={target_id} 原因={err}"
            );
            None
        }
    };
    // uid 与 snapshot 同口径（`n<backendDOMNodeId>`）；命中测试已回 backend 号，
    // 直接派生即可，不再经 `DOM.describeNode` 中转。
    Ok(Some(PickedElement {
        node_id: backend_id as u64,
        uid: Some(uid_for_backend(backend_id)),
        outer_html,
        truncated,
        rect,
        details,
    }))
}

/// 取结构化详情：`DOM.resolveNode` 换 objectId → 页面内脚本一次收齐 → 释放句柄。
///
/// 不依赖 `DOM.getDocument`（#292 的坑），只用 backendNodeId 直连。
/// 返回 `Err` 时由调用方 fail-open 成 `details = None`。
async fn pick_element_details_on<S: PickElementSurface + ?Sized>(
    surface: &S,
    backend_id: i64,
) -> Result<PickedElementDetails, BrowserError> {
    let resolved = surface
        .pick_call("DOM.resolveNode", json!({ "backendNodeId": backend_id }))
        .await?;
    let Some(object_id) = resolved
        .get("object")
        .and_then(|object| object.get("objectId"))
        .and_then(Value::as_str)
        .filter(|object_id| !object_id.is_empty())
    else {
        return Err(BrowserError::Cdp {
            method: "DOM.resolveNode".to_string(),
            message: "返回缺少 object.objectId".to_string(),
        });
    };

    let evaluated = surface
        .pick_call(
            "Runtime.callFunctionOn",
            json!({
                "objectId": object_id,
                "functionDeclaration": PICK_DETAILS_JS,
                "returnByValue": true,
                "awaitPromise": false,
            }),
        )
        .await;
    // 无论取值成败都必须释放句柄，否则会在页面里不断攒对象。
    if let Err(err) = surface
        .pick_call("Runtime.releaseObject", json!({ "objectId": object_id }))
        .await
    {
        log::warn!(
            target: "p_ai",
            "[LLM 浏览器] 跳过 任务=元素选取 阶段=释放节点句柄 objectId={object_id} 原因={err}"
        );
    }

    let evaluated = evaluated?;
    if let Some(exception) = evaluated.get("exceptionDetails") {
        return Err(BrowserError::Cdp {
            method: "Runtime.callFunctionOn".to_string(),
            message: format!("页面脚本抛出异常：{exception}"),
        });
    }
    let value = evaluated
        .get("result")
        .and_then(|result| result.get("value"))
        .ok_or_else(|| BrowserError::Cdp {
            method: "Runtime.callFunctionOn".to_string(),
            message: "返回缺少 result.value".to_string(),
        })?;
    serde_json::from_value(value.clone()).map_err(|err| BrowserError::Cdp {
        method: "Runtime.callFunctionOn".to_string(),
        message: format!("结构化详情形状不符：{err}"),
    })
}

/// 首个 class 超过这个字符数就认为它是动态哈希，标签只保留 tag。
const HOVER_CLASS_MAX_CHARS: usize = 40;

/// 悬停预览的实现主体；与 [`pick_element_on`] 共用 [`PickElementSurface`] 注入面。
///
/// 高频路径只发三条轻量调用：命中测试 → `DOM.describeNode(depth: 0)` → `DOM.getBoxModel`，
/// 不取 outerHTML（那是 pick 的职责），也不读 snapshot / a11y。
async fn hover_element_on<S: PickElementSurface + ?Sized>(
    surface: &S,
    x: f64,
    y: f64,
) -> Result<Option<HoverElement>, BrowserError> {
    let geometry = surface.pick_geometry().await?;
    let (layout_x, layout_y) = geometry.scale.point_to_layout(x, y, geometry.scroll);
    let location = json!({
        "x": layout_x.round() as i64,
        "y": layout_y.round() as i64,
        "includeUserAgentShadowDOM": false,
    });
    let found = match surface.pick_call("DOM.getNodeForLocation", location).await {
        Ok(value) => value,
        Err(BrowserError::Cdp { method, message })
            if method == "DOM.getNodeForLocation" && message.contains(NO_NODE_AT_LOCATION) =>
        {
            log::info!(
                target: "p_ai",
                "[LLM 浏览器] 跳过 任务=元素悬停 原因=该位置没有元素 帧坐标=({x}, {y}) 布局坐标=({layout_x}, {layout_y}) 取整布局=({}, {})",
                layout_x.round() as i64,
                layout_y.round() as i64,
            );
            return Ok(None);
        }
        Err(err) => return Err(err),
    };
    let Some(backend_id) = found
        .get("backendNodeId")
        .and_then(Value::as_i64)
        .filter(|backend_id| *backend_id > 0)
    else {
        log::info!(
            target: "p_ai",
            "[LLM 浏览器] 跳过 任务=元素悬停 原因=命中测试未返回 backend 节点号 帧坐标=({x}, {y}) 布局坐标=({layout_x}, {layout_y}) 原始返回={found}",
        );
        return Ok(None);
    };

    let described = surface
        .pick_call(
            "DOM.describeNode",
            json!({ "backendNodeId": backend_id, "depth": 0 }),
        )
        .await?;
    let node = described
        .get("node")
        .ok_or_else(|| BrowserError::Cdp {
            method: "DOM.describeNode".to_string(),
            message: "返回缺少 node".to_string(),
        })?;
    let node_name = node.get("nodeName").and_then(Value::as_str).unwrap_or("");
    let label = hover_label(
        node_name,
        node.get("attributes")
            .and_then(Value::as_array)
            .map(Vec::as_slice),
    );

    let box_model = surface
        .pick_call("DOM.getBoxModel", json!({ "backendNodeId": backend_id }))
        .await?;
    let content = box_model
        .get("model")
        .and_then(|model| model.get("content"))
        .and_then(Value::as_array)
        .ok_or_else(|| BrowserError::Cdp {
            method: "DOM.getBoxModel".to_string(),
            message: "返回缺少 content 四边形".to_string(),
        })?;
    Ok(Some(HoverElement {
        rect: geometry.scale.rect_to_frame(quad_rect(content)),
        label,
    }))
}

/// `tag` 小写；有 class 时取第一个拼成 `tag.class`，无 class 或首个 class
/// 超过 [`HOVER_CLASS_MAX_CHARS`] 字符（多半是动态哈希）时只留 tag。
fn hover_label(node_name: &str, attributes: Option<&[Value]>) -> String {
    let tag = node_name.to_ascii_lowercase();
    let class = attributes
        .and_then(|attributes| {
            attributes
                .iter()
                .position(|item| item.as_str() == Some("class"))
                .and_then(|index| attributes.get(index + 1))
                .and_then(Value::as_str)
        })
        .and_then(|value| value.split_whitespace().next())
        .filter(|class| class.chars().count() <= HOVER_CLASS_MAX_CHARS);
    match class {
        Some(class) => format!("{tag}.{class}"),
        None => tag,
    }
}

impl PageSession {
    pub async fn open(
        connection: Arc<CdpConnection>,
        url: &str,
    ) -> Result<Self, BrowserError> {
        let created = connection
            .call("Target.createTarget", json!({ "url": "about:blank" }))
            .await?;
        let target_id = field_str(&created, "targetId", "Target.createTarget")?;

        let attached = connection
            .call(
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
            )
            .await?;
        let session_id = field_str(&attached, "sessionId", "Target.attachToTarget")?;

        let console_entries = Arc::new(Mutex::new(VecDeque::new()));
        let network_entries = Arc::new(Mutex::new(VecDeque::new()));
        let pending_dialog = Arc::new(Mutex::new(None));
        let dialog_seq = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let page = Self {
            connection: connection.clone(),
            target_id,
            session_id: session_id.clone(),
            cursor: Arc::new(Mutex::new(None)),
            console_entries: console_entries.clone(),
            network_entries: network_entries.clone(),
            pending_dialog: pending_dialog.clone(),
            device_profile: Arc::new(Mutex::new(DeviceProfile::Desktop)),
            capture_lock: Arc::new(tokio::sync::Mutex::new(())),
            profiler: Arc::default(),
            init_scripts: Arc::default(),
        };
        // 面板只有一个目标。普通链接在原页导航，保留网页自己的事件和默认导航语义。
        page.call("Page.addScriptToEvaluateOnNewDocument", json!({
            "worldName": "pai-single-page",
            "runImmediately": true,
            "source": r#"if (window === window.top) {
                window.addEventListener('click', event => {
                    if (!event.isTrusted || event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
                    const link = event.composedPath().find(node => node instanceof HTMLAnchorElement);
                    if (!link || link.hasAttribute('download') || !link.hasAttribute('href')) return;
                    const target = link.getAttribute('target') ?? document.querySelector('base[target]')?.target;
                    if (target?.toLowerCase() !== '_blank' || !['http:', 'https:', 'file:'].includes(link.protocol)) return;
                    const original = link.getAttribute('target');
                    link.target = '_self';
                    setTimeout(() => {
                        if (link.target !== '_self') return;
                        if (original === null) link.removeAttribute('target');
                        else link.target = original;
                    }, 0);
                }, true);
            }"#
        })).await?;
        page.call("Page.enable", json!({})).await?;
        page.call("DOM.enable", json!({})).await?;
        // 计算样式在 CSS 域（DOM.getComputedStyleForNode 不存在，前端实测报 wasn't found）。
        page.call("CSS.enable", json!({})).await?;
        page.call("Runtime.enable", json!({})).await?;
        page.call("Accessibility.enable", json!({})).await?;
        page.call("Log.enable", json!({})).await?;
        page.call("Network.enable", json!({})).await?;
        // 事件订阅在首次导航前挂好：初始加载期的控制台/网络错误也要进缓冲。
        crate::observe::spawn_event_loop(
            connection,
            session_id,
            console_entries,
            network_entries,
            pending_dialog,
            dialog_seq,
        );
        if !url.is_empty() && url != "about:blank" {
            page.navigate(url).await?;
        }
        Ok(page)
    }

    pub fn target_id(&self) -> &str {
        &self.target_id
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, BrowserError> {
        self.connection
            .call_session(&self.session_id, method, params)
            .await
    }

    /// 把一条 CDP 请求夹进给定的截止时间：剩余时间不足就按超时失败，不越界多吃。
    async fn within_budget<T, F>(
        &self,
        deadline: tokio::time::Instant,
        operation: &str,
        future: F,
    ) -> Result<T, BrowserError>
    where
        F: std::future::Future<Output = Result<T, BrowserError>>,
    {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(BrowserError::Timeout {
                operation: operation.to_string(),
            });
        }
        tokio::time::timeout(remaining, future)
            .await
            .map_err(|_| BrowserError::Timeout {
                operation: operation.to_string(),
            })?
    }

    /// 受导航总预算约束的一条 CDP 命令。
    async fn call_within(
        &self,
        deadline: tokio::time::Instant,
        method: &str,
        params: Value,
    ) -> Result<Value, BrowserError> {
        self.within_budget(deadline, method, self.call(method, params))
            .await
    }

    /// 导航并等待页面落定；事件订阅与文档基线都先于命令发出，避免抢跑。
    pub async fn navigate(&self, url: &str) -> Result<(), BrowserError> {
        self.navigate_within(url, tokio::time::Instant::now() + NAVIGATION_BUDGET)
            .await
    }

    /// 同上，总预算由调用方给：`navigate_to` 要把落点回读也算进同一条预算。
    async fn navigate_within(
        &self,
        url: &str,
        deadline: tokio::time::Instant,
    ) -> Result<(), BrowserError> {
        self.clear_transient();
        let plan = match self.location_from(deadline).await {
            Ok(current) => navigation_plan(&current.url, url),
            Err(_) => NavigationPlan::FreshDocument,
        };
        match plan {
            // 同址 Page.navigate 不产生新文档事件，继续等只会空耗 60s；改成 reload 才真会重载。
            NavigationPlan::Reload => return self.reload_within(deadline).await,
            // 仅 hash 变化属于同文档导航，不会有 load 事件；命令发完即算成功。
            NavigationPlan::SameDocument => {
                let result = self
                    .call_within(deadline, "Page.navigate", json!({ "url": url }))
                    .await?;
                if let Some(error) = result.get("errorText").and_then(Value::as_str) {
                    return Err(BrowserError::Cdp {
                        method: "Page.navigate".to_string(),
                        message: error.to_string(),
                    });
                }
                return Ok(());
            }
            NavigationPlan::FreshDocument => {}
        }
        let before = self.navigation_baseline().await?;
        let mut events = self.connection.subscribe();
        let result = self
            .call_within(deadline, "Page.navigate", json!({ "url": url }))
            .await?;
        if let Some(error) = result.get("errorText").and_then(Value::as_str) {
            return Err(BrowserError::Cdp {
                method: "Page.navigate".to_string(),
                message: error.to_string(),
            });
        }
        self.wait_navigation(&mut events, &before, deadline).await
    }

    /// 导航到 URL 并回落点。替代面板「永远 about:blank」的根因就是缺这条命令面。
    pub async fn navigate_to(&self, url: &str) -> Result<NavResult, BrowserError> {
        let deadline = tokio::time::Instant::now() + NAVIGATION_BUDGET;
        self.navigate_within(url, deadline).await?;
        self.location_from(deadline).await
    }

    /// 后退一页；没有上一页时回结构化协议错误，不静默假装成功。
    pub async fn navigate_back(&self) -> Result<NavResult, BrowserError> {
        self.navigate_history(-1).await
    }

    /// 前进一页；没有下一页时回结构化协议错误。
    pub async fn navigate_forward(&self) -> Result<NavResult, BrowserError> {
        self.navigate_history(1).await
    }

    async fn navigate_history(&self, delta: i64) -> Result<NavResult, BrowserError> {
        self.clear_transient();
        let deadline = tokio::time::Instant::now() + NAVIGATION_BUDGET;
        let history = self
            .call_within(deadline, "Page.getNavigationHistory", json!({}))
            .await?;
        let current = history
            .get("currentIndex")
            .and_then(Value::as_i64)
            .ok_or_else(|| BrowserError::Cdp {
                method: "Page.getNavigationHistory".to_string(),
                message: "返回缺少 currentIndex".to_string(),
            })?;
        let entries = history
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let target_index = current + delta;
        let Some(entry) = (target_index >= 0)
            .then(|| entries.get(target_index as usize))
            .flatten()
        else {
            return Err(BrowserError::Cdp {
                method: "Page.navigateToHistoryEntry".to_string(),
                message: if delta < 0 {
                    "没有上一页".to_string()
                } else {
                    "没有下一页".to_string()
                },
            });
        };
        let entry_id = entry
            .get("id")
            .and_then(Value::as_i64)
            .ok_or_else(|| BrowserError::Cdp {
                method: "Page.getNavigationHistory".to_string(),
                message: "历史条目缺少 id".to_string(),
            })?;
        let mut events = self.connection.subscribe();
        let before = self.navigation_baseline().await?;
        self.call_within(
            deadline,
            "Page.navigateToHistoryEntry",
            json!({ "entryId": entry_id }),
        )
        .await?;
        self.wait_navigation(&mut events, &before, deadline).await?;
        self.location_from(deadline).await
    }

    /// 重新加载当前页并回落点。
    pub async fn reload(&self) -> Result<NavResult, BrowserError> {
        let deadline = tokio::time::Instant::now() + NAVIGATION_BUDGET;
        self.reload_within(deadline).await?;
        self.location_from(deadline).await
    }

    /// 同 [`Self::reload`] 的导航部分；`navigate` 同址降级时复用，共享同一条预算。
    async fn reload_within(&self, deadline: tokio::time::Instant) -> Result<(), BrowserError> {
        self.clear_transient();
        let before = self.navigation_baseline().await?;
        let mut events = self.connection.subscribe();
        self.call_within(deadline, "Page.reload", json!({ "ignoreCache": false }))
            .await?;
        self.wait_navigation(&mut events, &before, deadline).await
    }

    /// 当前 URL 与标题：一条只读求值取两个字段，标题缺失时为空串而不是失败。
    pub(crate) async fn current_location(&self) -> Result<NavResult, BrowserError> {
        let result = self
            .call("Runtime.evaluate", location_eval_params())
            .await?;
        Ok(parse_location(&result))
    }

    /// 只读当前页面地址与标题：推流帧与起流回包共用这一条求值路径。
    pub async fn read_location(&self) -> Result<NavResult, BrowserError> {
        self.current_location().await
    }

    /// 同 [`Self::current_location`]，但受导航总预算约束：导航收尾回读落点不能再自吃 20s。
    async fn location_from(
        &self,
        deadline: tokio::time::Instant,
    ) -> Result<NavResult, BrowserError> {
        let result = self
            .call_within(deadline, "Runtime.evaluate", location_eval_params())
            .await?;
        Ok(parse_location(&result))
    }

    /// 一次取齐坐标换算要素：比例（`cssVisualViewport.scale`）+ 滚动偏移（`pageX/pageY`）。
    ///
    /// 真机实测：手机档无 meta viewport 页面 `scale` 为 0.398，两个视口的 clientWidth
    /// 都是 980、相除恒为 1，换算不到帧像素。`scale` 缺失或无效时才退回宽高比兜底。
    pub async fn viewport_geometry(&self) -> Result<ViewportGeometry, BrowserError> {
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let size = |section: &str, field: &str| -> f64 {
            metrics
                .get(section)
                .and_then(|item| item.get(field))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let scroll = ScrollOffset {
            x: size("cssVisualViewport", "pageX"),
            y: size("cssVisualViewport", "pageY"),
        };
        let visual_scale = size("cssVisualViewport", "scale");
        if let Some(scale) = ViewportScale::from_visual_scale(visual_scale) {
            return Ok(ViewportGeometry { scale, scroll });
        }
        Ok(ViewportGeometry {
            scale: ViewportScale::from_layout_frame(
                size("cssLayoutViewport", "clientWidth"),
                size("cssLayoutViewport", "clientHeight"),
                size("cssVisualViewport", "clientWidth"),
                size("cssVisualViewport", "clientHeight"),
            ),
            scroll,
        })
    }

    /// 只要换算比例时的便捷入口（换算本身仍由 [`Self::viewport_geometry`] 统一提供）。
    pub async fn viewport_scale(&self) -> Result<ViewportScale, BrowserError> {
        Ok(self.viewport_geometry().await?.scale)
    }

    /// 滚指定元素 `delta` 像素；负数向上。目标非滚动容器时不会自动换祖先。
    pub async fn scroll_target(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
        delta: i64,
    ) -> Result<ScrollResult, BrowserError> {
        let node_id = self.resolve_node_id(selector, uid).await?;
        let value = self
            .call_function_on(
                node_id,
                SCROLL_ELEMENT_FUNCTION,
                scroll_call_arguments(delta),
            )
            .await?;
        Ok(parse_scroll_result(&value))
    }

    /// 无目标滚动：从焦点元素向上找第一个可滚动祖先，找不到才滚整页。
    pub async fn scroll_focused(&self, delta: i64) -> Result<ScrollResult, BrowserError> {
        let value = self
            .eval(&format!("{SCROLL_FOCUSED_FUNCTION}({delta})"))
            .await?;
        Ok(parse_scroll_result(&value))
    }

    fn clear_cursor(&self) {
        if let Ok(mut guard) = self.cursor.lock() {
            *guard = None;
        }
    }

    /// 导航离开旧页面时一并清掉属于旧页面的瞬时状态：光标落点和挂起的对话框。
    /// 对话框不清会让新页面上的 `handle_dialog` 误认旧页面的弹框，命令直接打到新页面上。
    fn clear_transient(&self) {
        self.clear_cursor();
        if let Ok(mut guard) = self.pending_dialog.lock() {
            *guard = None;
        }
    }

    /// 截图互斥守卫；推流/单帧/GIF 都经这一把锁，见字段注释。
    pub(crate) async fn capture_lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.capture_lock.lock().await
    }

    /// 订阅 CDP 广播事件（screencast 收帧用）；与导航等待同一事件源。
    pub(crate) fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<CdpEvent> {
        self.connection.subscribe()
    }

    pub(crate) fn set_device_profile(&self, device: DeviceProfile) {
        if let Ok(mut guard) = self.device_profile.lock() {
            *guard = device;
        }
    }

    pub fn device_profile(&self) -> DeviceProfile {
        self.device_profile
            .lock()
            .map(|guard| *guard)
            .unwrap_or(DeviceProfile::Desktop)
    }

    /// selector 与 uid 二选一地解析出 DOM nodeId（交互/观察命令的公共寻址口）。
    ///
    /// 两者都给或都不给都是调用错误，当场回结构化错误，不替调用方猜优先级；
    /// uid 对不上现存节点（页面变了）同样明说，引导重新 snapshot。
    pub(crate) async fn resolve_node_id(
        &self,
        selector: Option<&str>,
        uid: Option<&str>,
    ) -> Result<u64, BrowserError> {
        match (selector, uid) {
            (Some(selector), None) => {
                let root = self.document_root().await?;
                let found = self
                    .call(
                        "DOM.querySelector",
                        json!({ "nodeId": root, "selector": selector }),
                    )
                    .await?;
                found
                    .get("nodeId")
                    .and_then(Value::as_u64)
                    .filter(|id| *id != 0)
                    .ok_or_else(|| BrowserError::Cdp {
                        method: "DOM.querySelector".to_string(),
                        message: format!("选择器未匹配到元素：{selector}"),
                    })
            }
            (None, Some(uid)) => {
                let backend_node_id = backend_id_for_uid(uid)?;
                // 快路径 DOM.requestNode 在本机 Edge 无头实例上直接报
                // Invalid parameters（与参数整数形状无关，实测有符号/无符号
                // 都拒），故失败后兜底走 DOM.getDocument 全树按 backend 号
                // 反查：AX 树的 backendDOMNodeId 与 DOM 树节点的
                // backendNodeId 是同一个号（实测同为 4），号对得上即可定位。
                let requested = self
                    .call(
                        "DOM.requestNode",
                        json!({ "backendNodeId": backend_node_id }),
                    )
                    .await;
                if let Ok(found) = &requested {
                    if let Some(node_id) = found
                        .get("nodeId")
                        .and_then(Value::as_u64)
                        .filter(|id| *id != 0)
                    {
                        return Ok(node_id);
                    }
                }
                if let Ok(Some(node_id)) =
                    self.node_id_for_backend_via_tree(backend_node_id).await
                {
                    return Ok(node_id);
                }
                match requested {
                    Err(err) => Err(BrowserError::Cdp {
                        method: "browser_target".to_string(),
                        message: format!(
                            "uid={uid} 对应元素已不存在或页面已变化，请重新 snapshot 后再试（requestNode: {err}）"
                        ),
                    }),
                    Ok(_) => Err(BrowserError::Cdp {
                        method: "browser_target".to_string(),
                        message: format!(
                            "uid={uid} 对应元素已不存在或页面已变化，请重新 snapshot 后再试"
                        ),
                    }),
                }
            }
            (Some(_), Some(_)) => Err(BrowserError::Cdp {
                method: "browser_target".to_string(),
                message: "selector 与 uid 只能给一个".to_string(),
            }),
            (None, None) => Err(BrowserError::Cdp {
                method: "browser_target".to_string(),
                message: "必须给 selector 或 uid 之一".to_string(),
            }),
        }
    }

    /// 取节点自述（tag、属性对、backendDOMNodeId、parentId）；失败回协议错误。
    pub(crate) async fn describe_node(&self, node_id: u64) -> Result<Value, BrowserError> {
        let described = self
            .call("DOM.describeNode", json!({ "nodeId": node_id, "depth": 1 }))
            .await?;
        Ok(described
            .get("node")
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// 对已解析节点调一个页面函数读值（fill/check 的回读走这里，不拼求值表达式）。
    /// 页面函数抛错时把异常文案带回结构化错误，不吞。
    pub(crate) async fn call_function_on(
        &self,
        node_id: u64,
        declaration: &str,
        arguments: Vec<Value>,
    ) -> Result<Value, BrowserError> {
        let resolved = self
            .call("DOM.resolveNode", json!({ "nodeId": node_id }))
            .await?;
        let object_id = resolved
            .get("object")
            .and_then(|object| object.get("objectId"))
            .and_then(Value::as_str)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.resolveNode".to_string(),
                message: "返回缺少 object.objectId".to_string(),
            })?
            .to_string();
        let mut params = json!({
            "objectId": object_id,
            "functionDeclaration": declaration,
            "returnByValue": true,
        });
        if !arguments.is_empty() {
            params["arguments"] = json!(arguments);
        }
        let called = self.call("Runtime.callFunctionOn", params).await?;
        if let Some(details) = called.get("exceptionDetails") {
            let text = details
                .get("exception")
                .and_then(|item| item.get("description"))
                .and_then(Value::as_str)
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or("页面函数执行异常");
            return Err(BrowserError::Cdp {
                method: "Runtime.callFunctionOn".to_string(),
                message: text.to_string(),
            });
        }
        Ok(called
            .get("result")
            .and_then(|item| item.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// 当前文档的身份快照：导航等待用它判断「页面真的换过了」。
    ///
    /// `time_origin` 每次创建新文档都会变（`document` 重新初始化的直接证据），
    /// 后退/前进取 bfcache 快照时文档是复用还是重建都能被它或 URL 变化捕获。
    async fn document_stamp(&self) -> Result<DocumentStamp, BrowserError> {
        let result = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": "({url: location.href, timeOrigin: performance.timeOrigin || 0, readyState: document.readyState})",
                    "returnByValue": true,
                }),
            )
            .await?;
        let value = result.get("result").and_then(|item| item.get("value"));
        Ok(DocumentStamp {
            url: value
                .and_then(|item| item.get("url"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            time_origin: value
                .and_then(|item| item.get("timeOrigin"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            ready_state: value
                .and_then(|item| item.get("readyState"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    }

    /// 导航前的判据基线。**取不到就失败**，绝不拿 `Default` 顶替。
    ///
    /// 空基线（`url` 空、`timeOrigin` 0）对任何真实文档都「变了」，于是第一拍探测就能把
    /// 旧文档判成到岸——这恰好会在「上一次导航还在途 / 渲染进程忙 / 有挂起对话框」
    /// 这些最常见场合发生，比超时更糟。总预算受 [`BASELINE_BUDGET`] 约束。
    ///
    /// 失败回 [`BrowserError::NavigationNotStarted`]：故障点在「导航还没发出」，
    /// 下一步是直接重试导航，不是去换 uid（三审 P2-C）。
    async fn navigation_baseline(&self) -> Result<DocumentStamp, BrowserError> {
        probe_baseline(BASELINE_BUDGET, || Box::pin(async move { self.document_stamp().await }))
            .await
            .map_err(baseline_failure_error)
    }

    /// 等一次导航落定，判据交给 [`await_navigation`]；这里只把事件源与剩余预算接上。
    async fn wait_navigation(
        &self,
        events: &mut broadcast::Receiver<CdpEvent>,
        before: &DocumentStamp,
        deadline: tokio::time::Instant,
    ) -> Result<(), BrowserError> {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(BrowserError::Timeout {
                operation: NAVIGATION_WAIT_OPERATION.to_string(),
            });
        }
        await_navigation(
            before,
            remaining.min(LOAD_TIMEOUT),
            || Box::pin(async move { self.document_stamp().await }),
            NavEventSource::Events(events),
        )
        .await
    }

    /// 当前文档的完整 HTML（根节点）。
    pub async fn outer_html(&self) -> Result<String, BrowserError> {
        let root = self.document_root().await?;
        let html = self
            .call("DOM.getOuterHTML", json!({ "nodeId": root }))
            .await?;
        field_str(&html, "outerHTML", "DOM.getOuterHTML")
    }

    /// 用 CSS 选择器点一下元素；坐标取盒模型内容区中心。
    ///
    /// 派发吃 CSS 视口坐标（盒模型中心原样），回显与返回是帧坐标：中心经
    /// [`ViewportScale`] 换到帧像素给光标叠加层用，两套坐标各走各的，不混派。
    /// 返回点击落点（帧坐标），同时记到会话上供截图帧回显光标。
    pub async fn click_selector(&self, selector: &str) -> Result<CursorPoint, BrowserError> {
        let root = self.document_root().await?;
        let found = self
            .call(
                "DOM.querySelector",
                json!({ "nodeId": root, "selector": selector }),
            )
            .await?;
        let node_id = found
            .get("nodeId")
            .and_then(Value::as_u64)
            .filter(|id| *id != 0)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.querySelector".to_string(),
                message: format!("选择器未匹配到元素：{selector}"),
            })?;

        self.call("DOM.scrollIntoViewIfNeeded", json!({ "nodeId": node_id }))
            .await?;
        let box_model = self
            .call("DOM.getBoxModel", json!({ "nodeId": node_id }))
            .await?;
        let content = box_model
            .get("model")
            .and_then(|model| model.get("content"))
            .and_then(Value::as_array)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.getBoxModel".to_string(),
                message: "返回缺少 content 四边形".to_string(),
            })?;
        let (layout_x, layout_y) = quad_center(content);
        let scale = self.viewport_scale().await?;
        let point = scale.point_to_frame(CursorPoint {
            x: layout_x,
            y: layout_y,
            visible: true,
        });

        // 派发用 CSS 视口坐标（layout_x/y），返回与光标回显用帧像素（point），勿混用。
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mousePressed",
                "x": layout_x,
                "y": layout_y,
                "button": "left",
                "buttons": 1,
                "clickCount": 1,
            }),
        )
        .await?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseReleased",
                "x": layout_x,
                "y": layout_y,
                "button": "left",
                "buttons": 0,
                "clickCount": 1,
            }),
        )
        .await?;
        self.record_cursor(point);
        Ok(point)
    }

    /// 记录点击落点；下一次截图帧会带上它。
    pub(crate) fn record_cursor(&self, point: CursorPoint) {
        if let Ok(mut guard) = self.cursor.lock() {
            *guard = Some(point);
        }
    }

    /// 最近一次点击落点；从未点过返回 `None`。
    pub fn cursor(&self) -> Option<CursorPoint> {
        self.cursor.lock().ok().and_then(|guard| *guard)
    }

    /// 按帧坐标取元素：命中返回节点 id、截断后的 `outerHtml`、帧坐标盒子矩形，
    /// 以及结构化详情（标签/路径/关键样式/兄弟，取不到时为 `None`）。
    ///
    /// 入参 `x/y` 是帧坐标（与截图同系），先经 [`ViewportScale`] 换到布局坐标
    /// 再喂 `DOM.getNodeForLocation`，返回矩形再换回帧坐标；两处都走同一个
    /// 换算函数，前端只按「面板宽 / 帧宽」缩放即可，不接触布局宽 980 那套数。
    ///
    /// 「这个位置没有节点」一律返回 `Ok(None)`，两条来源性质不同、日志级别也不同：
    /// 一是 CDP 直接抛 `No node found at given location`（点在视口外、无布局对象的位置时实测就是这条）——
    /// 这是用户点空白处的正常操作，记 `info`；
    /// 二是命中测试没给可用的 `backendNodeId`，属于测量本身异常，记 `warn`。
    /// 后续 DOM 调用一律直接用 backend 号，不依赖 `DOM.getDocument` 建立的
    /// frontend nodeId 映射（#292 实测：没有映射时换算必然报
    /// `Document needs to be requested first`，每次选取都失败）。
    pub async fn pick_element(&self, x: f64, y: f64) -> Result<Option<PickedElement>, BrowserError> {
        pick_element_on(self, x, y, &self.target_id, self.device_profile()).await
    }

    /// 按帧坐标取悬停预览（高亮矩形 + 元素名标签）；命中不到返回 `Ok(None)`。
    ///
    /// 面板捕获模式约 80ms 调一次的轻量路径：复用 pick 的 backendNodeId 直连命中链，
    /// 但不取 outerHTML，也不读 snapshot / a11y。入参与 [`Self::pick_element`] 同口径。
    pub async fn hover_element(&self, x: f64, y: f64) -> Result<Option<HoverElement>, BrowserError> {
        hover_element_on(self, x, y).await
    }

    /// 按帧坐标点一下页面（面板「触摸点击」模式用）。
    ///
    /// 走真实鼠标事件（`Input.dispatchMouseEvent` press/release），不是注入脚本，
    /// 页面上的 JS 监听、焦点、默认行为都会照常触发。
    /// 入参与 [`Self::pick_element`] 同一个口径（帧像素），换算差别只在滚动量：
    /// 鼠标事件吃视口坐标，所以不加滚动偏移，见 [`ViewportScale::point_to_viewport`]。
    /// 落点在派发完成后记进光标，随下一帧截图回显成指针。
    pub async fn click_point(&self, x: f64, y: f64) -> Result<(), BrowserError> {
        let scale = self.viewport_scale().await?;
        let (viewport_x, viewport_y) = scale.point_to_viewport(x, y);
        let frame_point = CursorPoint { x, y, visible: true };
        let viewport_point = CursorPoint {
            x: viewport_x,
            y: viewport_y,
            visible: true,
        };
        // 面板必须等松开派发完成。模型工具为处理弹框设置的短宽限会取消慢页面的松开。
        self.dispatch_mouse("mouseMoved", viewport_point, None, 0, 0, 0).await?;
        let pressed = self.dispatch_mouse("mousePressed", viewport_point, Some("left"), 1, 1, 0).await;
        let released = self.dispatch_mouse("mouseReleased", viewport_point, Some("left"), 0, 1, 0).await;
        pressed?;
        released?;
        self.record_cursor(frame_point);
        Ok(())
    }

    /// 向当前焦点插入文本（`Input.insertText`，不注入脚本）。
    pub async fn insert_text(&self, text: &str) -> Result<(), BrowserError> {
        self.call("Input.insertText", json!({ "text": text }))
            .await?;
        Ok(())
    }

    /// DOM.getDocument 全树兜底：按 backend 号反查当前文档里的 nodeId。
    /// 深度由页面决定的遍历用显式栈，不递归（见 AGENTS.md R12）。
    pub(crate) async fn node_id_for_backend_via_tree(
        &self,
        backend_node_id: i64,
    ) -> Result<Option<u64>, BrowserError> {
        let document = self
            .call("DOM.getDocument", json!({ "depth": -1, "pierce": true }))
            .await?;
        let Some(root) = document.get("root") else {
            return Ok(None);
        };
        Ok(find_node_id_by_backend(root, backend_node_id))
    }

    pub(crate) async fn document_root(&self) -> Result<u64, BrowserError> {
        let document = self
            .call("DOM.getDocument", json!({ "depth": 0, "pierce": false }))
            .await?;
        document
            .get("root")
            .and_then(|root| root.get("nodeId"))
            .and_then(Value::as_u64)
            .ok_or_else(|| BrowserError::Cdp {
                method: "DOM.getDocument".to_string(),
                message: "返回缺少 root.nodeId".to_string(),
            })
    }

    pub async fn close(&self) -> Result<(), BrowserError> {
        self.connection
            .call("Target.closeTarget", json!({ "targetId": self.target_id }))
            .await?;
        Ok(())
    }
}

/// 后端节点号 → snapshot/pick 共用的 uid 形状。uid 自带后端节点号，
/// 后续寻址不需要另存一张映射表，页面没变时任何一次 snapshot 的 uid 都能用。
pub(crate) fn uid_for_backend(backend_node_id: i64) -> String {
    format!("n{backend_node_id}")
}

/// 在 DOM.getDocument 的树里按 backend 号找 nodeId（纯函数、可单测）。
/// DOM 树节点键名是 `backendNodeId`，AX 树是 `backendDOMNodeId`，
/// 两处都认，免得引擎版本换键名时兜底又哑掉。遍历走显式栈，
/// children / shadowRoots / contentDocument / templateContent 都下钻。
pub(crate) fn find_node_id_by_backend(root: &Value, backend_node_id: i64) -> Option<u64> {
    let mut stack: Vec<&Value> = vec![root];
    while let Some(node) = stack.pop() {
        let backend = node
            .get("backendNodeId")
            .and_then(Value::as_i64)
            .or_else(|| node.get("backendDOMNodeId").and_then(Value::as_i64));
        if backend == Some(backend_node_id) {
            if let Some(node_id) = node
                .get("nodeId")
                .and_then(Value::as_u64)
                .filter(|id| *id != 0)
            {
                return Some(node_id);
            }
        }
        for field in ["children", "shadowRoots"] {
            if let Some(items) = node.get(field).and_then(Value::as_array) {
                stack.extend(items.iter());
            }
        }
        for field in ["contentDocument", "templateContent"] {
            if let Some(child) = node.get(field) {
                stack.push(child);
            }
        }
    }
    None
}

/// uid → 后端节点号；形状不对当场回结构化错误，不猜。
pub(crate) fn backend_id_for_uid(uid: &str) -> Result<i64, BrowserError> {
    let invalid = || BrowserError::Cdp {
        method: "browser_uid".to_string(),
        message: format!("uid 无法解析：{uid}（期望 n<后端节点号>，来自 browser_snapshot 或 browser_pick_element）"),
    };
    let digits = uid.strip_prefix('n').ok_or_else(invalid)?;
    let backend_id: i64 = digits.parse().map_err(|_| invalid())?;
    if backend_id <= 0 {
        return Err(invalid());
    }
    Ok(backend_id)
}

fn field_str(value: &Value, field: &str, method: &str) -> Result<String, BrowserError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| BrowserError::Cdp {
            method: method.to_string(),
            message: format!("返回缺少 {field}"),
        })
}

pub(crate) fn quad_center(quad: &[Value]) -> (f64, f64) {
    let rect = quad_rect(quad);
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// `DOM.getBoxModel` 的四边形 → 两套矩形：`(CSS 像素, 帧像素)`。
///
/// 四边形本身是**视口 CSS 坐标**（与页面内 `getBoundingClientRect()` 同口径），
/// 帧像素只是把它按 [`ViewportScale`] 缩过去。inspect 回执要同时给两个消费者，
/// 这个函数就是那唯一一处换算：`rect` 原样回 CSS，`frameRect` 走 `rect_to_frame`。
pub(crate) fn split_viewport_and_frame_rect(
    viewport_rect: ElementRect,
    scale: ViewportScale,
) -> (ElementRect, ElementRect) {
    (viewport_rect, scale.rect_to_frame(viewport_rect))
}

/// 把 CDP 的四边形（8 个数）压成外接矩形；点数不足时返回零矩形，不让 NaN 漏到前端。
pub(crate) fn quad_rect(quad: &[Value]) -> ElementRect {
    let numbers: Vec<f64> = quad.iter().filter_map(Value::as_f64).collect();
    if numbers.len() < 8 {
        return ElementRect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
    }
    let xs: Vec<f64> = numbers.iter().copied().step_by(2).collect();
    let ys: Vec<f64> = numbers.iter().copied().skip(1).step_by(2).collect();
    let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    ElementRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// 按字符截断（不是字节），避免切坏 UTF-8。
pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    (text.chars().take(max_chars).collect(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 元素选取的假 CDP：命中测试回 backendNodeId，后续调用都应直接吃它。
    struct FakePickSurface {
        geometry: ViewportGeometry,
        calls: Mutex<Vec<(String, Value)>>,
        /// 为真时模拟 `Runtime.callFunctionOn` 协议错误，用来验证 fail-open。
        fail_details: bool,
    }

    fn fake_details_value() -> Value {
        json!({
            "tag": "input",
            "id": "t1",
            "classes": ["form-control", "is-large"],
            "path": "div.card > div.row > input#t1",
            "styles": [
                ["width", "200px"],
                ["height", "32px"],
                ["background-color", "rgb(255, 255, 255)"],
                ["border-radius", "4px"],
                ["border", "1px solid rgb(0, 0, 0)"],
                ["color", "rgb(0, 0, 0)"],
                ["font-size", "14px"],
                ["display", "block"]
            ],
            "siblings": ["input#t2", "button \"提交\""]
        })
    }

    fn pick_surface(fail_details: bool) -> FakePickSurface {
        FakePickSurface {
            geometry: ViewportGeometry {
                scale: ViewportScale { x: 1.0, y: 1.0 },
                scroll: ScrollOffset::default(),
            },
            calls: Mutex::new(Vec::new()),
            fail_details,
        }
    }

    impl PickElementSurface for FakePickSurface {
        fn pick_geometry<'a>(&'a self) -> PickFuture<'a, ViewportGeometry> {
            let geometry = self.geometry;
            Box::pin(async move { Ok(geometry) })
        }

        fn pick_call<'a>(&'a self, method: &'a str, params: Value) -> PickFuture<'a, Value> {
            self.calls
                .lock()
                .unwrap()
                .push((method.to_string(), params.clone()));
            let response = match method {
                "DOM.getNodeForLocation" => Ok(json!({
                    "backendNodeId": 2771,
                    "frameId": "FRAME",
                })),
                "DOM.getOuterHTML" => Ok(json!({ "outerHTML": "<button>提交</button>" })),
                "DOM.getBoxModel" => Ok(json!({
                    "model": { "content": [10.0, 20.0, 110.0, 20.0, 110.0, 60.0, 10.0, 60.0] }
                })),
                "DOM.resolveNode" => Ok(json!({ "object": { "objectId": "obj-1" } })),
                "Runtime.callFunctionOn" if self.fail_details => Err(BrowserError::Cdp {
                    method: "Runtime.callFunctionOn".to_string(),
                    message: "单测模拟的详情失败".to_string(),
                }),
                "Runtime.callFunctionOn" => Ok(json!({
                    "result": { "value": fake_details_value() }
                })),
                "Runtime.releaseObject" => Ok(json!({})),
                other => Err(BrowserError::Cdp {
                    method: other.to_string(),
                    message: "单测未预置的调用".to_string(),
                }),
            };
            Box::pin(async move { response })
        }
    }

    #[tokio::test]
    async fn pick_element_should_use_backend_node_id_without_frontend_mapping() {
        // #292 实测：getNodeForLocation 只回 backendNodeId + frameId，没有 nodeId；
        // 旧实现先调 pushNodesByBackendIdsToFrontend 换算，必然报
        // 「Document needs to be requested first」，每次选取都静默失败。
        // 这里锁住：后续 DOM 调用直接吃 backendNodeId，且不允许再出现换算调用。
        let surface = pick_surface(false);
        let picked = pick_element_on(&surface, 78.7, 902.2, "TARGET", DeviceProfile::Tablet)
            .await
            .expect("命中测试有 backendNodeId 时必须继续，不许失败")
            .expect("必须返回 Some，不许静默丢弃");
        assert_eq!(picked.node_id, 2771, "对外回填的应是 backend 节点号");
        assert_eq!(picked.uid.as_deref(), Some("n2771"));
        assert_eq!(picked.outer_html, "<button>提交</button>");
        assert_eq!((picked.rect.x, picked.rect.y), (10.0, 20.0));
        assert_eq!((picked.rect.width, picked.rect.height), (100.0, 40.0));
        assert!(picked.details.is_some(), "正常返回必须带结构化详情");

        let calls = surface.calls.lock().unwrap();
        let methods: Vec<&str> = calls.iter().map(|(method, _)| method.as_str()).collect();
        assert_eq!(
            &methods[..3],
            &["DOM.getNodeForLocation", "DOM.getOuterHTML", "DOM.getBoxModel"],
            "核心三步顺序不变"
        );
        for method in ["DOM.getOuterHTML", "DOM.getBoxModel", "DOM.resolveNode"] {
            let (_, params) = calls
                .iter()
                .find(|(name, _)| name == method)
                .expect("必要调用必须出现");
            assert_eq!(
                params,
                &json!({ "backendNodeId": 2771 }),
                "{method} 必须直接使用 backendNodeId"
            );
            assert!(
                params.get("nodeId").is_none(),
                "{method} 不许再传 frontend nodeId"
            );
        }
        let (_, call_fn) = calls
            .iter()
            .find(|(method, _)| method == "Runtime.callFunctionOn")
            .expect("必须取结构化详情");
        assert_eq!(call_fn.get("objectId"), Some(&json!("obj-1")));
        assert_eq!(call_fn.get("returnByValue"), Some(&json!(true)));
        assert_eq!(call_fn.get("awaitPromise"), Some(&json!(false)));
        assert!(
            call_fn
                .get("functionDeclaration")
                .and_then(Value::as_str)
                .is_some_and(|js| js.contains("getComputedStyle")),
            "取值脚本必须在页面里执行"
        );
        let release: Vec<&Value> = calls
            .iter()
            .filter(|(method, _)| method == "Runtime.releaseObject")
            .map(|(_, params)| params)
            .collect();
        assert_eq!(release.len(), 1, "取完详情必须且只能释放一次句柄");
        assert_eq!(release[0], &json!({ "objectId": "obj-1" }));
        assert!(
            calls
                .iter()
                .all(|(method, _)| method != "DOM.pushNodesByBackendIdsToFrontend"),
            "backendNodeId 换算已删除；有人加回来必须让本测试变红"
        );
        assert!(
            calls.iter().all(|(method, _)| method != "DOM.getDocument"),
            "结构化详情不许新增对 DOM.getDocument 的依赖"
        );
    }

    #[tokio::test]
    async fn pick_element_should_parse_structured_details() {
        let surface = pick_surface(false);
        let picked = pick_element_on(&surface, 10.0, 10.0, "TARGET", DeviceProfile::Desktop)
            .await
            .expect("命中链应成功")
            .expect("必须返回 Some");
        let details = picked.details.expect("正常返回必须带结构化详情");
        assert_eq!(details.tag, "input");
        assert_eq!(details.id, "t1");
        assert_eq!(details.classes, vec!["form-control", "is-large"]);
        assert_eq!(details.path, "div.card > div.row > input#t1");
        assert_eq!(details.styles.len(), 8, "样式固定八项");
        assert_eq!(
            details.styles[0],
            ("width".to_string(), "200px".to_string()),
            "样式顺序必须按固定键表"
        );
        assert_eq!(details.styles[7].0, "display");
        assert_eq!(details.siblings, vec!["input#t2", "button \"提交\""]);
    }

    #[tokio::test]
    async fn pick_element_should_fail_open_when_details_call_fails() {
        let surface = pick_surface(true);
        let picked = pick_element_on(&surface, 78.7, 902.2, "TARGET", DeviceProfile::Tablet)
            .await
            .expect("结构化详情失败不许拖垮 pick")
            .expect("命中本身必须成功");
        assert!(
            picked.details.is_none(),
            "详情调用失败时只丢详情，pick 照常成功"
        );
        assert_eq!(picked.outer_html, "<button>提交</button>");
        assert_eq!(picked.uid.as_deref(), Some("n2771"));
        assert_eq!((picked.rect.x, picked.rect.y), (10.0, 20.0));
        assert_eq!(
            surface
                .calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(method, _)| method == "Runtime.releaseObject")
                .count(),
            1,
            "取值失败也必须释放节点句柄"
        );
    }

    #[derive(Clone, Copy)]
    enum FakeHoverHit {
        Found,
        Empty,
    }

    /// 悬停预览的假 CDP：只预置命中链需要的三条响应，与 pick 共用注入面。
    struct FakeHoverSurface {
        geometry: ViewportGeometry,
        hit: FakeHoverHit,
        node: Value,
        calls: Mutex<Vec<(String, Value)>>,
    }

    impl PickElementSurface for FakeHoverSurface {
        fn pick_geometry<'a>(&'a self) -> PickFuture<'a, ViewportGeometry> {
            let geometry = self.geometry;
            Box::pin(async move { Ok(geometry) })
        }

        fn pick_call<'a>(&'a self, method: &'a str, params: Value) -> PickFuture<'a, Value> {
            self.calls
                .lock()
                .unwrap()
                .push((method.to_string(), params.clone()));
            let response = match method {
                "DOM.getNodeForLocation" => match self.hit {
                    FakeHoverHit::Found => Ok(json!({
                        "backendNodeId": 2771,
                        "frameId": "FRAME",
                    })),
                    FakeHoverHit::Empty => Err(BrowserError::Cdp {
                        method: "DOM.getNodeForLocation".to_string(),
                        message: "No node found at given location (89) (73)".to_string(),
                    }),
                },
                "DOM.describeNode" => Ok(json!({ "node": self.node })),
                "DOM.getBoxModel" => Ok(json!({
                    "model": { "content": [10.0, 20.0, 110.0, 20.0, 110.0, 60.0, 10.0, 60.0] }
                })),
                other => Err(BrowserError::Cdp {
                    method: other.to_string(),
                    message: "单测未预置的调用".to_string(),
                }),
            };
            Box::pin(async move { response })
        }
    }

    fn hover_surface(hit: FakeHoverHit, node: Value) -> FakeHoverSurface {
        FakeHoverSurface {
            geometry: ViewportGeometry {
                scale: ViewportScale { x: 0.5, y: 0.5 },
                scroll: ScrollOffset { x: 10.0, y: 20.0 },
            },
            hit,
            node,
            calls: Mutex::new(Vec::new()),
        }
    }

    #[tokio::test]
    async fn hover_element_should_return_frame_rect_and_first_class_label() {
        let surface = hover_surface(
            FakeHoverHit::Found,
            json!({
                "nodeName": "DIV",
                "attributes": ["class", "card big", "id", "main"],
            }),
        );
        let hover = hover_element_on(&surface, 78.7, 902.2)
            .await
            .expect("命中链应成功")
            .expect("命中时必须返回预览");

        assert_eq!(hover.label, "div.card", "只取第一个 class");
        assert_eq!(
            (hover.rect.x, hover.rect.y),
            (5.0, 10.0),
            "rect 必须经 ViewportScale::rect_to_frame 换成帧坐标"
        );
        assert_eq!((hover.rect.width, hover.rect.height), (50.0, 20.0));

        let calls = surface.calls.lock().unwrap();
        assert_eq!(
            calls.len(),
            3,
            "悬停只许三条轻量调用，任何 outerHTML / document 映射补拉都应让本测试变红"
        );
        assert_eq!(
            calls[0].1,
            json!({ "x": 167, "y": 1824, "includeUserAgentShadowDOM": false }),
            "帧坐标必须先换布局坐标（含滚动偏移）再取整"
        );
        assert_eq!(
            calls[1],
            (
                "DOM.describeNode".to_string(),
                json!({ "backendNodeId": 2771, "depth": 0 })
            )
        );
        assert_eq!(
            calls[2],
            (
                "DOM.getBoxModel".to_string(),
                json!({ "backendNodeId": 2771 })
            )
        );
        assert!(
            calls.iter().all(|(method, _)| method != "DOM.getOuterHTML"),
            "悬停是高频路径，不许取 outerHTML"
        );
        assert!(
            calls
                .iter()
                .all(|(method, _)| method != "DOM.pushNodesByBackendIdsToFrontend"),
            "命中链只用 backendNodeId 直连，不许再做 frontend 映射"
        );
    }

    #[tokio::test]
    async fn hover_label_should_fall_back_to_tag_without_usable_class() {
        let surface = hover_surface(
            FakeHoverHit::Found,
            json!({ "nodeName": "BUTTON", "attributes": [] }),
        );
        let hover = hover_element_on(&surface, 10.0, 10.0)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(hover.label, "button", "无 class 时只留 tag");

        let hash = "a".repeat(HOVER_CLASS_MAX_CHARS + 1);
        let surface = hover_surface(
            FakeHoverHit::Found,
            json!({ "nodeName": "SPAN", "attributes": ["class", hash] }),
        );
        let hover = hover_element_on(&surface, 10.0, 10.0)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            hover.label, "span",
            "首个 class 超过 {} 字符（动态哈希）时只留 tag",
            HOVER_CLASS_MAX_CHARS
        );
    }

    #[tokio::test]
    async fn hover_element_should_return_none_when_position_has_no_node() {
        let surface = hover_surface(FakeHoverHit::Empty, json!({}));
        let hover = hover_element_on(&surface, 5.0, 5.0)
            .await
            .expect("点在空白处不是错误");
        assert!(hover.is_none());
        assert_eq!(
            surface.calls.lock().unwrap().len(),
            1,
            "命中不到时不许继续 describe / boxModel"
        );
    }

    #[test]
    fn viewport_scale_should_map_layout_to_frame() {
        // 空白页：布局宽 980、帧宽 402（红豆点名的 2.5 倍差就出在这里）。
        let scale = ViewportScale::from_layout_frame(980.0, 1960.0, 402.0, 874.0);
        assert!((scale.x - 402.0 / 980.0).abs() < 1e-9);
        assert!((scale.y - 874.0 / 1960.0).abs() < 1e-9);

        let point = scale.point_to_frame(CursorPoint {
            x: 490.0,
            y: 980.0,
            visible: true,
        });
        assert!((point.x - 201.0).abs() < 1e-9);
        assert!((point.y - 437.0).abs() < 1e-9);
        assert!(point.visible);

        let rect = scale.rect_to_frame(ElementRect {
            x: 98.0,
            y: 196.0,
            width: 490.0,
            height: 980.0,
        });
        assert!((rect.x - 40.2).abs() < 1e-9);
        assert!((rect.y - 87.4).abs() < 1e-9);
        assert!((rect.width - 201.0).abs() < 1e-9);
        assert!((rect.height - 437.0).abs() < 1e-9);

        let (layout_x, layout_y) = scale.point_to_layout(201.0, 437.0, ScrollOffset { x: 0.0, y: 0.0 });
        assert!((layout_x - 490.0).abs() < 1e-6);
        assert!((layout_y - 980.0).abs() < 1e-6);
    }

    #[test]
    fn point_to_layout_should_add_scroll_offset_for_document_coordinates() {
        // 取元素入参走的这一条：帧坐标 / 缩放 = 视口 CSS，再 + 滚动量 = 文档 CSS。
        // #290 实测：漏掉滚动量时，滚动 500 的页面上点目标会命中上方另一个元素。
        let scale = ViewportScale::from_visual_scale(0.7836734652519226)
            .expect("合法视觉缩放应被接受");
        let (layout_x, layout_y) = scale.point_to_layout(78.4, 109.7, ScrollOffset { x: 0.0, y: 500.0 });
        assert!((layout_x - 100.0).abs() < 0.1, "x 只除缩放：{layout_x}");
        assert!((layout_y - 640.0).abs() < 0.1, "y = 109.7/0.7837 + 500：{layout_y}");

        // 桌面档（缩放为 1）同一公式退化成「视口坐标 + 滚动量」。
        let desktop = ViewportScale::from_visual_scale(1.0).expect("缩放 1 合法");
        let (_, desktop_y) = desktop.point_to_layout(140.0, 140.0, ScrollOffset { x: 0.0, y: 500.0 });
        assert!((desktop_y - 640.0).abs() < 1e-9);
    }

    #[test]
    fn scroll_focused_script_should_restart_from_viewport_center_when_focus_is_body() {
        // 红豆实测痛点：页面刚加载、activeElement 是 body 时，原来第一轮就退出、
        // 直接回退 window.scrollBy；滚动发生在内部容器时等于没修。
        assert!(SCROLL_FOCUSED_FUNCTION.contains("document.activeElement"));
        assert!(SCROLL_FOCUSED_FUNCTION.contains(
            "if(!el||el===document.body||el===document.documentElement){el=document.elementFromPoint(window.innerWidth/2, window.innerHeight/2);}"
        ));
        assert!(SCROLL_FOCUSED_FUNCTION.contains("el.parentElement"));
        assert!(SCROLL_FOCUSED_FUNCTION.contains("overflowY==='auto'"));
        assert!(SCROLL_FOCUSED_FUNCTION.contains("el.scrollHeight>el.clientHeight"));
        assert!(SCROLL_FOCUSED_FUNCTION.contains("scrollBy(0,delta)"));
        // 视口中心元素必须在祖先遍历之前取，否则「落到内部容器」这半句不成立。
        let center = SCROLL_FOCUSED_FUNCTION
            .find("elementFromPoint")
            .expect("缺少视口中心兜底");
        let walk = SCROLL_FOCUSED_FUNCTION
            .find("while(el&&el!==document.body")
            .expect("缺少祖先遍历");
        assert!(center < walk, "先取视口中心元素再向上找可滚动祖先");
        // 找不到祖先才退回整页；delta 原样传入，负数不会被截成向上失败。
        assert!(SCROLL_FOCUSED_FUNCTION.contains("window.scrollBy(0,delta)"));
        assert!(!SCROLL_FOCUSED_FUNCTION.contains("Math.abs(delta)"));
        assert!(!SCROLL_FOCUSED_FUNCTION.contains("Math.max(0,delta)"));
        assert!(SCROLL_ELEMENT_FUNCTION.contains("this.scrollBy(0, delta)"));
    }

    #[test]
    fn scroll_call_arguments_should_wrap_delta_in_call_argument_objects() {
        // Runtime.callFunctionOn 的 arguments 是 CallArgument[]；塞裸数字会被协议层
        // 判 Invalid parameters，这正是 `scroll "#sel" 1200` 必败的根因。
        assert_eq!(scroll_call_arguments(1200), vec![json!({ "value": 1200 })]);
        assert_eq!(scroll_call_arguments(-40), vec![json!({ "value": -40 })]);
        for argument in scroll_call_arguments(1) {
            assert!(
                argument.get("value").is_some(),
                "每个参数都必须是带 value 字段的 CallArgument，实际：{argument}"
            );
        }
    }

    #[test]
    fn scroll_functions_should_describe_target_with_class_name() {
        // 回执 target 要能认出容器：没有 id 时退回前两个类名，不能只剩泛化的 div。
        for function in [SCROLL_ELEMENT_FUNCTION, SCROLL_FOCUSED_FUNCTION] {
            assert!(
                function.contains("classList"),
                "target 必须拼类名：{function}"
            );
            assert!(
                function.contains("Array.prototype.slice.call(") && function.contains(",0,2)"),
                "类名最多取两个：{function}"
            );
            assert!(
                function.contains("join('.')"),
                "多个类名用 . 连接：{function}"
            );
        }
    }

    #[test]
    fn parse_scroll_result_should_keep_negative_and_zero_values() {
        let result = parse_scroll_result(&json!({
            "target": "div#list",
            "scrollTop": 0,
            "scrollHeight": 3200,
            "clientHeight": 400,
        }));
        assert_eq!(
            result,
            ScrollResult {
                target: "div#list".to_string(),
                scroll_top: 0,
                scroll_height: 3200,
                client_height: 400,
            }
        );
        let negative = parse_scroll_result(&json!({ "scrollTop": -120 }));
        assert_eq!(negative.scroll_top, -120, "负值原样保留");
        assert_eq!(negative.target, "unknown");
    }

    #[test]
    fn navigation_plan_should_reload_identical_url_and_skip_wait_for_hash_only_change() {
        // 同址两次 navigate 不产生新文档事件，必须降级 reload，否则会空耗满 60s 预算。
        assert_eq!(
            navigation_plan("https://x.test/a#/home", "https://x.test/a#/home"),
            NavigationPlan::Reload
        );
        // 仅 hash 变化是同文档导航，发出命令即算成功，不进等待。
        assert_eq!(
            navigation_plan("https://x.test/a#/home", "https://x.test/a#/list"),
            NavigationPlan::SameDocument
        );
        assert_eq!(
            navigation_plan("https://x.test/a", "https://x.test/a#/list"),
            NavigationPlan::SameDocument
        );
        // 裸 hash 目标按当前文档展开后再判。
        assert_eq!(
            navigation_plan("https://x.test/a#/home", "#/list"),
            NavigationPlan::SameDocument
        );
        // 路径不同才是换文档，照常等待。
        assert_eq!(
            navigation_plan("https://x.test/a#/home", "https://x.test/b"),
            NavigationPlan::FreshDocument
        );
        assert_eq!(
            navigation_plan("https://x.test/a", "https://x.test/a/"),
            NavigationPlan::FreshDocument
        );
    }

    #[test]
    fn document_stamp_should_detect_navigation_by_url_or_document_identity() {
        // 导航等待的判据就是这一条：URL 变（换页）、时间原点变（重建文档）都算文档换了。
        let before = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        assert!(!before.changed_from(&before), "同一份文档不算导航");
        let page_switched = DocumentStamp {
            url: "http://127.0.0.1/b.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        assert!(page_switched.changed_from(&before), "URL 变化必须判为文档已换");
        assert!(page_switched.arrived_from(&before), "新文档 complete 时算到岸");
        let reloaded = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 2_000.0,
            ready_state: "complete".to_string(),
        };
        assert!(reloaded.changed_from(&before), "同 URL 重建文档（reload）必须判为已换");
    }

    #[test]
    fn navigation_should_not_count_as_arrived_while_new_document_is_still_loading() {
        // #290 真机实测踩到的假成功：URL 已提交、资源永不完成时，只看「文档换了」会提前返回成功。
        let before = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        let loading = DocumentStamp {
            url: "http://127.0.0.1/slowimg".to_string(),
            time_origin: 2_000.0,
            ready_state: "loading".to_string(),
        };
        assert!(loading.changed_from(&before));
        assert!(
            !loading.arrived_from(&before),
            "新文档还在 loading 时不能判为到岸，否则慢页面被当成加载完成"
        );
    }

    #[test]
    fn empty_baseline_should_never_count_as_arrived() {
        // 复审 P2-1：`unwrap_or_default()` 的空基线对任何真实文档都「变了」，
        // 第一拍探测就能把旧文档判成到岸。基线不可用必须一律判未到岸。
        let empty = DocumentStamp::default();
        assert!(!empty.is_usable());
        let real = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        assert!(
            !real.arrived_from(&empty),
            "空基线不许被当作出发点，否则旧文档会被判成到岸"
        );
    }

    #[tokio::test]
    async fn await_navigation_should_time_out_when_probe_never_arrives() {
        // 复审 P3-9：探测永远失败（执行上下文被销毁 / 渲染进程忙）时，必须走到超时失败，
        // 而不是把「探测失败」当成「到岸」。把判据退回「只认 load 事件」这条就红。
        let before = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        let probes = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = probes.clone();
        let result = await_navigation(
            &before,
            Duration::from_millis(400),
            move || {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Box::pin(async {
                    Err(BrowserError::Cdp {
                        method: "Runtime.evaluate".to_string(),
                        message: "Cannot find context with specified id".to_string(),
                    })
                })
            },
            NavEventSource::Silent,
        )
        .await;
        assert!(
            matches!(result, Err(BrowserError::Timeout { .. })),
            "探测一直失败必须超时失败，实际：{result:?}"
        );
        assert!(
            probes.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "探测必须每拍都发，不能只探一次"
        );
    }

    #[tokio::test]
    async fn await_navigation_should_ignore_late_events_until_document_really_changes() {
        // 复审 P3-8：订阅先于命令建立，上一次导航迟到的 load 事件会命中本轮等待。
        // 事件只当唤醒：文档没换就必须继续等，换了而且 complete 才算到岸。
        let before = DocumentStamp {
            url: "http://127.0.0.1/a.html".to_string(),
            time_origin: 1_000.0,
            ready_state: "complete".to_string(),
        };
        let calls = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = calls.clone();
        let baseline = before.clone();
        let result = await_navigation(
            &before,
            Duration::from_secs(2),
            move || {
                let index = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let baseline = baseline.clone();
                Box::pin(async move {
                    if index < 1 {
                        // 第一拍：还是原来那份文档（迟到的 load 事件不该让它到岸）。
                        Ok(baseline)
                    } else {
                        Ok(DocumentStamp {
                            url: "http://127.0.0.1/b.html".to_string(),
                            time_origin: 2_000.0,
                            ready_state: "complete".to_string(),
                        })
                    }
                })
            },
            // 每拍都「来了一个本会话事件」：最容易伪造到岸的形态。
            NavEventSource::AlwaysEvent,
        )
        .await;
        assert!(result.is_ok(), "文档真的换了之后应判到岸：{result:?}");
        assert!(
            calls.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "事件不能直接当到岸证据：第一拍文档没换时必须继续探测"
        );
    }

    #[tokio::test]
    async fn await_navigation_should_time_out_when_baseline_is_empty() {
        // 三审 P3-F：把基线退回 `unwrap_or_default()` 之后，空基线对任何真实文档都「变了」，
        // 第一拍探测就能判到岸。这条断言「空基线 + 真实到岸文档」必须超时而不是成功。
        let before = DocumentStamp::default();
        let landed = DocumentStamp {
            url: "http://127.0.0.1/b.html".to_string(),
            time_origin: 2_000.0,
            ready_state: "complete".to_string(),
        };
        let result = await_navigation(
            &before,
            Duration::from_millis(300),
            move || {
                let landed = landed.clone();
                Box::pin(async move { Ok(landed) })
            },
            NavEventSource::AlwaysEvent,
        )
        .await;
        assert!(
            matches!(result, Err(BrowserError::Timeout { .. })),
            "空基线不许被判成到岸，必须超时，实际：{result:?}"
        );
    }

    #[tokio::test]
    async fn probe_baseline_should_fail_instead_of_falling_back_to_empty_stamp() {
        // 三审 P3-F：探测一直失败时必须是 Err，绝不回 `Default` 顶替基线。
        let probes = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = probes.clone();
        let result = probe_baseline(Duration::from_millis(400), move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async {
                Err(BrowserError::Cdp {
                    method: "Runtime.evaluate".to_string(),
                    message: "Cannot find context with specified id".to_string(),
                })
            })
        })
        .await;
        assert!(
            matches!(result, Err(BrowserError::Cdp { .. })),
            "探测失败必须回真实错误，实际：{result:?}"
        );
        assert!(
            probes.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "预算内必须重试，不能探一次就放弃"
        );
    }

    #[tokio::test]
    async fn probe_baseline_should_reject_unusable_stamp() {
        // 探测「成功」但拿到的是空值：与失败同等对待，不许当基线用。
        let result = probe_baseline(Duration::from_millis(200), || {
            Box::pin(async { Ok(DocumentStamp::default()) })
        })
        .await;
        assert!(
            matches!(result, Err(BrowserError::Cdp { .. })),
            "空值基线必须判失败，实际：{result:?}"
        );
    }

    #[tokio::test]
    async fn probe_baseline_should_finish_within_budget_instead_of_multiplying_attempts() {
        // 三审 P2-A：总预算按墙钟算，探测本身卡住时必须按预算收口，
        // 不能出现「3 次 × 单次 20s」那种 60s 才回来的路径。
        let started = std::time::Instant::now();
        let result = probe_baseline(Duration::from_millis(300), || {
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                Ok(DocumentStamp {
                    url: "http://127.0.0.1/a.html".to_string(),
                    time_origin: 1_000.0,
                    ready_state: "complete".to_string(),
                })
            })
        })
        .await;
        let elapsed = started.elapsed();
        assert!(
            matches!(result, Err(BrowserError::Timeout { .. })),
            "探测卡住必须按超时失败，实际：{result:?}"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "总时长必须受预算约束，实际耗时 {elapsed:?}"
        );
    }

    #[test]
    fn baseline_failure_should_be_reported_as_navigation_not_started() {
        // 三审 P2-C：故障点是「导航还没发出」，错误必须指回导航，不许指去 snapshot 换 uid。
        let mapped = baseline_failure_error(BrowserError::Cdp {
            method: "Runtime.evaluate".to_string(),
            message: "Cannot find context with specified id".to_string(),
        });
        match &mapped {
            BrowserError::NavigationNotStarted { reason } => {
                assert!(
                    reason.contains("Cannot find context"),
                    "必须带上原始失败原因：{reason}"
                );
            }
            other => panic!("基线失败必须映射成「导航未发出」，实际：{other}"),
        }
        assert!(
            !mapped.to_string().contains("snapshot"),
            "文案不许把下一步指向 snapshot：{}",
            mapped
        );
        // 连接关闭是另一类故障（要重连），不能被包成「导航未发出」。
        assert!(matches!(
            baseline_failure_error(BrowserError::Closed),
            BrowserError::Closed
        ));
    }

    #[test]
    fn every_navigation_path_should_take_the_baseline_and_propagate_failure() {
        // 三审 P3-F 的调用点守卫：三条导航路径都必须先取基线并传播失败。
        // 退回 `unwrap_or_default()` 会让计数变成 2 以下，这条立刻红。
        // needle 用 concat! 拼出来，避免把本测试自己的字面量也数进去。
        let needle = concat!("navigation_", "baseline().await?");
        let source = include_str!("page.rs");
        let taken = source.matches(needle).count();
        assert_eq!(
            taken, 3,
            "三条导航路径（navigate / navigate_history / reload）都必须取基线并传播失败，实际 {taken} 处"
        );
    }

    #[test]
    fn inspect_rects_should_keep_css_pixels_and_add_frame_pixels() {
        // #290 D3：模型要的 rect 与页面内 getBoundingClientRect 同口径（CSS 像素），
        // 前端画框要的 frameRect 才是乘过缩放的帧像素。搬错一边，tablet 档框就画偏。
        let quad_css = ElementRect {
            x: 29.0,
            y: 1017.0,
            width: 200.0,
            height: 80.0,
        };
        let scale = ViewportScale::from_visual_scale(0.3979591727256775)
            .expect("合法视觉缩放应被接受");
        let (rect, frame_rect) = split_viewport_and_frame_rect(quad_css, scale);
        assert!(
            rect.x == quad_css.x
                && rect.y == quad_css.y
                && rect.width == quad_css.width
                && rect.height == quad_css.height,
            "rect 必须原样是 CSS 像素，不许乘缩放：{rect:?}"
        );
        assert!((frame_rect.x - 11.54).abs() < 0.01, "frameRect 是帧像素：{frame_rect:?}");
        assert!((frame_rect.y - 404.72).abs() < 0.01);
        assert!((frame_rect.width - 79.59).abs() < 0.01);
        assert!((frame_rect.height - 31.84).abs() < 0.01);
    }

    #[test]
    fn viewport_scale_should_use_visual_scale_for_phone_without_meta_viewport() {
        // 真机实测（手机档、无 meta viewport）：两个视口 clientWidth 都是 980，
        // 宽高比恒为 1；CSS→帧像素的真比值是 cssVisualViewport.scale ≈ 402 / 980。
        let scale = ViewportScale::from_visual_scale(0.41020408163265306)
            .expect("合法视觉缩放应被接受");
        assert!((scale.x - 0.41020408163265306).abs() < 1e-12);
        assert_eq!(scale.x, scale.y, "pinch 缩放双轴同比");
        // CSS 中心 (490, 1060) → 帧像素约 (201, 434.8)，与 402x874 设备帧对得上。
        let point = scale.point_to_frame(CursorPoint {
            x: 490.0,
            y: 1060.0,
            visible: true,
        });
        assert!((point.x - 201.0).abs() < 0.01, "帧宽中心应为 201：{point:?}");
        let (css_x, css_y) = scale.point_to_layout(point.x, point.y, ScrollOffset::default());
        assert!((css_x - 490.0).abs() < 0.01);
        assert!((css_y - 1060.0).abs() < 0.01);

        assert!(ViewportScale::from_visual_scale(0.0).is_none());
        assert!(ViewportScale::from_visual_scale(-1.0).is_none());
        assert!(ViewportScale::from_visual_scale(f64::NAN).is_none());
        assert!(ViewportScale::from_visual_scale(f64::INFINITY).is_none());
    }

    #[test]
    fn viewport_scale_should_fallback_to_one_for_invalid_axis() {
        let scale = ViewportScale::from_layout_frame(0.0, 874.0, 402.0, f64::NAN);
        assert_eq!(scale.x, 1.0, "布局宽无效时 x 比例退回 1");
        assert_eq!(scale.y, 1.0, "帧高是 NaN 时 y 比例退回 1");

        let same = ViewportScale::from_layout_frame(402.0, 874.0, 402.0, 874.0);
        assert_eq!(same, ViewportScale { x: 1.0, y: 1.0 }, "有 meta viewport 时两边相等");
    }

    #[test]
    fn find_node_id_by_backend_should_match_dom_and_ax_key_names() {
        // Edge 实测形状：DOM 树节点是 backendNodeId，AX 树是 backendDOMNodeId，
        // 同一个 press 按钮两边都是 4。
        let tree = json!({
            "nodeId": 1, "backendNodeId": 2,
            "children": [
                { "nodeId": 10, "backendNodeId": 4, "nodeName": "BUTTON" },
                { "nodeId": 12, "backendDOMNodeId": 7, "shadowRoots": [
                    { "nodeId": 13, "backendNodeId": 8 }
                ] }
            ]
        });
        assert_eq!(find_node_id_by_backend(&tree, 4), Some(10));
        assert_eq!(find_node_id_by_backend(&tree, 7), Some(12));
        assert_eq!(find_node_id_by_backend(&tree, 8), Some(13), "shadowRoots 要下钻");
        assert_eq!(find_node_id_by_backend(&tree, 999), None);
        let zero = json!({ "nodeId": 0, "backendNodeId": 4 });
        assert_eq!(find_node_id_by_backend(&zero, 4), None, "nodeId=0 不算命中");
    }
}
