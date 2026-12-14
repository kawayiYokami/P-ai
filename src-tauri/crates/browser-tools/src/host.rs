//! 真机 host：把脚本动作映射到 `llm-browser` 的页面会话。
//!
//! 不新增任何 CDP 调用，只复用 `PageSession` / `BrowserManager` 既有方法，超时预算
//! 全部沿用 crate 内既有值（导航 60s、截图 3s、单请求 20s）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use llm_browser::{
    summarize_cpu_profile, BrowserManager, DeviceProfile, PageSession, SampleSource,
    PROFILE_START_METHOD,
};
use serde_json::Value;

use crate::executor::{
    BrowserHost, CapturedProfile, CapturedScreenshot, HostFuture, StepOutput,
};
use crate::script::{Action, TargetRef};
use crate::tool_exec::{
    describe_error, ensure_running_error, REGISTRY_NOT_INITIALIZED_ERROR,
};

/// `profile start` 缺会话附件目录时的统一拒绝文案；入口层与 host 共用。
pub(crate) const MISSING_PROFILE_DIR_ERROR: &str =
    "无法执行 CPU 采样：缺少会话附件目录（conversation_id 缺失或不可用），无法落盘 .cpuprofile 文件。\n下一步：仅在已保存的本地对话中调用 profile start/stop；无需采样时删除脚本里的 profile 行后重试。";

/// `browser_gif_start` 缺会话附件目录时的统一拒绝文案。
pub(crate) const MISSING_RECORDING_DIR_ERROR: &str =
    "无法开始 GIF 录制：缺少会话附件目录（conversation_id 缺失或不可用），无法落盘 .gif 文件。\n下一步：仅在已保存的本地对话中录制演示动图；不需要录制就直接继续 browser_operate 脚本。";

/// 从截图目录推导同级子目录（生产环境截图落在 `downloads/browser-screenshots/`，
/// 采样与录制分别落在同一父目录下的兄弟目录）。
fn sibling_dir_from_screenshot_dir(screenshot_dir: Option<&Path>, sibling: &str) -> Option<PathBuf> {
    let dir = screenshot_dir?;
    if dir.file_name().and_then(|name| name.to_str()) == Some("browser-screenshots") {
        dir.parent().map(|parent| parent.join(sibling))
    } else {
        Some(dir.join(sibling))
    }
}

/// 从截图目录推导同级 `browser-profiles/`（生产环境落在 `downloads/browser-profiles/`）。
pub(crate) fn profile_dir_from_screenshot_dir(screenshot_dir: Option<&Path>) -> Option<PathBuf> {
    sibling_dir_from_screenshot_dir(screenshot_dir, "browser-profiles")
}

/// 从截图目录推导同级 `browser-recordings/`（生产环境落在 `downloads/browser-recordings/`）。
pub(crate) fn recording_dir_from_screenshot_dir(screenshot_dir: Option<&Path>) -> Option<PathBuf> {
    sibling_dir_from_screenshot_dir(screenshot_dir, "browser-recordings")
}

/// `text=` 定位到元素后临时打的标记；动作结束即清掉。
const TEXT_TARGET_ATTRIBUTE: &str = "data-pai-text-target";
const CLEAR_TEXT_MARKERS: &str =
    "document.querySelectorAll('[data-pai-text-target]').forEach(function(el){el.removeAttribute('data-pai-text-target');})";

/// wait_for 不接受 `@uid` 时的拒绝文案；与 `browser_operate` 描述保持同一口径。
pub(crate) const WAIT_FOR_UID_REJECTION: &str =
    "wait_for 不认 uid（snapshot 的 uid 不是 CSS 选择器）；要么改用 wait 动作等页面稳定，要么用 eval 自己写等待条件。\n下一步：需要等元素出现就用 CSS 选择器或 text=可见文本重写这一行。";

/// 一次 `text=` 定位的命中信息，用于回执说明。
#[derive(Debug, Clone)]
struct TextHit {
    literal: String,
    count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TextCandidate {
    index: usize,
    visible: bool,
}

/// 真机 host。创建时取一次 manager + page，动作执行期间复用同一页面会话。
pub struct LlmBrowserHost {
    manager: Arc<BrowserManager>,
    page: Arc<PageSession>,
    screenshot_dir: Option<PathBuf>,
    profile_dir: Option<PathBuf>,
    screenshot_seq: AtomicU64,
    text_seq: AtomicU64,
}

impl LlmBrowserHost {
    /// 连接该会话键对应的浏览器实例。`screenshot_dir` 为脚本内截图落盘目录（可空）；
    /// `instance_key` 是队长会话 id，缺失或非法由调用方先拒绝，这里不再兜底。
    pub async fn connect(
        screenshot_dir: Option<PathBuf>,
        instance_key: &str,
    ) -> Result<Self, String> {
        let registry =
            llm_browser::registry().ok_or_else(|| REGISTRY_NOT_INITIALIZED_ERROR.to_string())?;
        let (manager, page) = registry
            .ensure_running_session(instance_key)
            .await
            .map_err(ensure_running_error)?;
        let profile_dir = profile_dir_from_screenshot_dir(screenshot_dir.as_deref());
        Ok(Self {
            manager,
            page,
            screenshot_dir,
            profile_dir,
            screenshot_seq: AtomicU64::new(0),
            text_seq: AtomicU64::new(0),
        })
    }

    async fn run(&self, action: Action) -> Result<StepOutput, String> {
        let (action, hits) = self.resolve_action_targets(action).await?;
        let result = self.run_resolved(action).await;
        if !hits.is_empty() {
            // 动作可能触发页面跳转，旧文档里的标记随文档消失；同文档时这步负责擦掉。
            let _ = self.page.eval(CLEAR_TEXT_MARKERS).await;
        }
        let mut output = result?;
        if !hits.is_empty() {
            let picked: Vec<String> = hits
                .iter()
                .map(|hit| format!("文本「{}」命中 {} 个", hit.literal, hit.count))
                .collect();
            output.summary = format!("{}；{}", picked.join("，"), output.summary);
        }
        Ok(output)
    }

    /// 把动作里的 `text=` 目标换成带临时标记的 CSS 选择器；返回命中数给回执。
    async fn resolve_action_targets(
        &self,
        action: Action,
    ) -> Result<(Action, Vec<TextHit>), String> {
        let mut hits: Vec<TextHit> = Vec::new();
        macro_rules! resolve {
            ($target:expr) => {{
                let (target, hit) = self.resolve_target($target).await?;
                if let Some(hit) = hit {
                    hits.push(hit);
                }
                target
            }};
        }
        let action = match action {
            Action::Click(target) => Action::Click(resolve!(target)),
            Action::Fill(target, value) => Action::Fill(resolve!(target), value),
            Action::Hover(target) => Action::Hover(resolve!(target)),
            Action::Drag(from, to) => Action::Drag(resolve!(from), resolve!(to)),
            Action::Press { key, target } => {
                let target = match target {
                    Some(target) => Some(resolve!(target)),
                    None => None,
                };
                Action::Press { key, target }
            }
            Action::Check(target) => Action::Check(resolve!(target)),
            Action::Uncheck(target) => Action::Uncheck(resolve!(target)),
            // wait_for 的文本目标要轮询到出现，不能像点按类动作那样当场定死。
            action @ Action::WaitFor {
                target: TargetRef::Text(_),
                ..
            } => action,
            Action::WaitFor { target, timeout_ms } => Action::WaitFor {
                target: resolve!(target),
                timeout_ms,
            },
            Action::Upload { target, path } => Action::Upload {
                target: resolve!(target),
                path,
            },
            Action::Scroll { target, delta } => Action::Scroll {
                target: match target {
                    Some(target) => Some(resolve!(target)),
                    None => None,
                },
                delta,
            },
            other => other,
        };
        Ok((action, hits))
    }

    async fn resolve_target(
        &self,
        target: TargetRef,
    ) -> Result<(TargetRef, Option<TextHit>), String> {
        let TargetRef::Text(literal) = target else {
            return Ok((target, None));
        };
        let candidates_value = self.text_candidates(&literal).await?;
        let candidates = parse_text_candidates(&candidates_value);
        let count = candidates.len();
        let Some(index) = pick_text_candidate(&candidates) else {
            let reason = if count == 0 {
                format!("页面上没有文本完全等于「{literal}」的元素")
            } else {
                format!("文本「{literal}」命中 {count} 个元素但都不可见")
            };
            return Err(format!(
                "文本定位失败：{reason}。\n下一步：先 browser_snapshot 看页面实际文案；改用可见文本、CSS 选择器或 @uid 重试。"
            ));
        };
        let token = self.text_seq.fetch_add(1, Ordering::Relaxed).to_string();
        let token_literal = serde_json::to_string(&token)
            .map_err(|err| format!("文本目标编码失败：{err}"))?;
        let expression = format!(
            "(function(index, token){{var el=document.querySelectorAll('body *')[index];if(!el)return false;el.setAttribute('{TEXT_TARGET_ATTRIBUTE}', token);return true;}})({index}, {token_literal})"
        );
        let marked = self
            .page
            .eval(&expression)
            .await
            .map_err(describe_internal_eval_error)?;
        if marked.as_bool() != Some(true) {
            return Err(format!(
                "文本定位失败：页面在定位过程中发生变化，未找到「{literal}」。\n下一步：重新 browser_snapshot 后再试。"
            ));
        }
        Ok((
            TargetRef::Selector(format!("[{TEXT_TARGET_ATTRIBUTE}=\"{token}\"]")),
            Some(TextHit { literal, count }),
        ))
    }

    async fn text_candidates(&self, literal: &str) -> Result<Value, String> {
        let literal = serde_json::to_string(literal)
            .map_err(|err| format!("文本目标编码失败：{err}"))?;
        // 只收「最小」的文本载体：祖先元素的 innerText 常常也等于整段文本，点它会点偏。
        let expression = format!(
            "(function(literal){{var all=document.querySelectorAll('body *');var out=[];for(var i=0;i<all.length;i++){{var el=all[i];if(el.tagName==='SCRIPT'||el.tagName==='STYLE')continue;if((el.innerText||'').trim()!==literal)continue;var kids=el.querySelectorAll('*');var minimal=true;for(var k=0;k<kids.length;k++){{if((kids[k].innerText||'').trim()===literal){{minimal=false;break;}}}}if(!minimal)continue;var visible=el.getClientRects().length>0&&getComputedStyle(el).visibility!=='hidden';out.push({{index:i,visible:visible}});}}return out;}})({literal})"
        );
        self.page.eval(&expression).await.map_err(describe_internal_eval_error)
    }

    async fn run_resolved(&self, action: Action) -> Result<StepOutput, String> {
        let page = &self.page;
        match action {
            Action::Navigate(url) => {
                let nav = page.navigate_to(&url).await.map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "打开 {} → {}（{}）",
                    url, nav.title, nav.url
                )))
            }
            Action::Back => {
                let nav = page.navigate_back().await.map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "后退到 {}（{}）",
                    nav.url, nav.title
                )))
            }
            Action::Forward => {
                let nav = page.navigate_forward().await.map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "前进到 {}（{}）",
                    nav.url, nav.title
                )))
            }
            Action::Reload => {
                let nav = page.reload().await.map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "重载 {}（{}）",
                    nav.url, nav.title
                )))
            }
            Action::Click(target) => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .click_target(selector, uid, false)
                    .await
                    .map_err(describe_error)?;
                let mut text = format!(
                    "点击 {}（{},{}）",
                    short_text(&result.target.summary, 120),
                    result.point.x.round() as i64,
                    result.point.y.round() as i64
                );
                if let Some(occluded) = result.occluded_by {
                    text.push_str(&format!("，落点被「{occluded}」遮挡"));
                }
                Ok(StepOutput::text(text))
            }
            Action::Fill(target, value) => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .fill_target(selector, uid, &value)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "填写 {}，回读值「{}」",
                    short_text(&result.target.summary, 120),
                    short_text(&result.value, 120)
                )))
            }
            Action::Hover(target) => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .hover_target(selector, uid)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "悬停 {}（{},{}）",
                    short_text(&result.target.summary, 120),
                    result.point.x.round() as i64,
                    result.point.y.round() as i64
                )))
            }
            Action::Drag(from, to) => {
                let (from_selector, from_uid) = target_parts(&from);
                let (to_selector, to_uid) = target_parts(&to);
                let result = page
                    .drag_targets(from_selector, from_uid, to_selector, to_uid, None)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "拖拽 {} → {}（{} 步）",
                    short_text(&result.from_target.summary, 90),
                    short_text(&result.to_target.summary, 90),
                    result.steps
                )))
            }
            Action::Press { key, target } => {
                let (selector, uid) = match &target {
                    Some(target) => target_parts(target),
                    None => (None, None),
                };
                let result = page
                    .press_key(&key, selector, uid)
                    .await
                    .map_err(describe_error)?;
                match result.target {
                    Some(target) => Ok(StepOutput::text(format!(
                        "按键 {}（焦点：{}）",
                        result.key,
                        short_text(&target.summary, 120)
                    ))),
                    None => Ok(StepOutput::text(format!("按键 {}（当前焦点）", result.key))),
                }
            }
            Action::Type { text, delay_ms } => {
                let result = page
                    .press_sequentially(&text, None, None, delay_ms)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!("逐字输入 {} 字符", result.chars)))
            }
            Action::Check(target) => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .check_target(selector, uid, true)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "勾选 {}（checked={}，already={}）",
                    short_text(&result.target.summary, 120),
                    result.checked,
                    result.already
                )))
            }
            Action::Uncheck(target) => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .check_target(selector, uid, false)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "取消勾选 {}（checked={}，already={}）",
                    short_text(&result.target.summary, 120),
                    result.checked,
                    result.already
                )))
            }
            Action::Wait { ms } => {
                let promise = format!(
                    "new Promise(function(resolve){{ setTimeout(resolve, {ms}); }})"
                );
                page.eval(&promise)
                    .await
                    .map_err(describe_internal_eval_error)?;
                Ok(StepOutput::text(format!("等待 {ms}ms")))
            }
            Action::Scroll { target, delta } => {
                let result = match &target {
                    Some(target) => {
                        let (selector, uid) = target_parts(target);
                        page.scroll_target(selector, uid, delta)
                            .await
                            .map_err(describe_error)?
                    }
                    None => page.scroll_focused(delta).await.map_err(describe_error)?,
                };
                Ok(StepOutput::text(format!(
                    "滚动 {} {}px → scrollTop={}（视口 {} / 内容 {}）",
                    result.target,
                    delta,
                    result.scroll_top,
                    result.client_height,
                    result.scroll_height
                )))
            }
            Action::WaitFor { target, timeout_ms } => {
                let timeout = timeout_ms.unwrap_or(10_000).min(15_000);
                match &target {
                    TargetRef::Selector(selector) => {
                        let selector_literal = serde_json::to_string(selector)
                            .map_err(|err| format!("选择器编码失败：{err}"))?;
                        let expression = format!(
                            "new Promise(function(resolve,reject){{var sel={selector_literal};var start=Date.now();function tick(){{var el=null;try{{el=document.querySelector(sel);}}catch(e){{return reject(e);}}if(el){{return resolve(true);}}if(Date.now()-start>{timeout}){{return reject(new Error('等待选择器超时 '+sel));}}setTimeout(tick,100);}}tick();}})"
                        );
                        page.eval(&expression)
                            .await
                            .map_err(|err| wait_for_error(err, &target, timeout))?;
                        Ok(StepOutput::text(format!("{selector} 出现")))
                    }
                    TargetRef::Text(literal) => {
                        let expression = wait_text_expression(literal, timeout)?;
                        page.eval(&expression)
                            .await
                            .map_err(|err| wait_for_error(err, &target, timeout))?;
                        Ok(StepOutput::text(format!("文本「{literal}」出现")))
                    }
                    TargetRef::Uid(_) => Err(WAIT_FOR_UID_REJECTION.to_string()),
                }
            }
            Action::Screenshot { name } => {
                let shot = page.screenshot().await.map_err(describe_error)?;
                let saved_path = self.save_screenshot(name.as_deref(), &shot.data_url);
                Ok(StepOutput {
                    summary: match &saved_path {
                        Some(path) => {
                            format!("截图 {}x{}，存盘 {}", shot.width, shot.height, path)
                        }
                        None => format!("截图 {}x{}", shot.width, shot.height),
                    },
                    screenshot: Some(CapturedScreenshot {
                        name,
                        data_url: shot.data_url,
                        width: shot.width,
                        height: shot.height,
                        saved_path,
                    }),
                    profile: None,
                })
            }
            Action::Eval(expression) => {
                let value = page.eval(&expression).await.map_err(describe_error)?;
                let rendered =
                    serde_json::to_string(&value).unwrap_or_else(|_| "null".to_string());
                Ok(StepOutput::text(format!(
                    "求值完成：{}",
                    short_text(&rendered, 200)
                )))
            }
            Action::Upload { target, path } => {
                let (selector, uid) = target_parts(&target);
                let result = page
                    .file_upload(selector, uid, &[path])
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "已提交 {} 个文件（目标：{}）",
                    result.files.len(),
                    short_text(&result.target.summary, 120)
                )))
            }
            Action::Dialog { accept } => {
                let result = page
                    .handle_dialog(accept, None)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "对话框（{}）已{}",
                    result.dialog_type,
                    if result.accepted { "接受" } else { "拒绝" }
                )))
            }
            Action::SetDevice(device) => {
                self.manager
                    .set_device_with_scheme(device, None)
                    .await
                    .map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "设备档 → {}",
                    device_label(device)
                )))
            }
            Action::ProfileStart => {
                if self.profile_dir.is_none() {
                    return Err(MISSING_PROFILE_DIR_ERROR.to_string());
                }
                match page.profile_start().await {
                    Ok(()) => Ok(StepOutput::text("已启动 CPU 采样".to_string())),
                    // 上一轮脚本被取消时本地运行态没回滚，此后每次 start 都会在首行失败，
                    // 而那段脚本的 abort 也永远不会跑到。这里自己丢一次旧采样再起，自愈。
                    Err(err) if is_already_profiling(&err) => {
                        log::warn!(
                            "[浏览器工具] 跳过 任务=性能采样 阶段=开始采样 原因=会话仍记着在采样，先丢弃旧采样再重启"
                        );
                        if let Err(abort_err) = page.profile_abort().await {
                            log::warn!(
                                "[浏览器工具] 失败 任务=性能采样 阶段=丢弃旧采样 原因={abort_err}"
                            );
                        }
                        page.profile_start().await.map_err(describe_error)?;
                        Ok(StepOutput::text(
                            "已重新启动 CPU 采样（丢弃了上一轮未收尾的采样）".to_string(),
                        ))
                    }
                    Err(err) => Err(describe_error(err)),
                }
            }
            Action::ProfileStop { name } => {
                let dir = self
                    .profile_dir
                    .as_deref()
                    .ok_or_else(|| MISSING_PROFILE_DIR_ERROR.to_string())?;
                let raw = page.profile_stop().await.map_err(describe_error)?;
                // 先落盘原始采样再摊平：摊平失败不该把已经拿到的数据整份丢掉。
                let encoded = serde_json::to_vec(&raw).map_err(|err| {
                    format!(
                        "CPU 采样结果序列化失败：{err}\n下一步：重新执行一次 profile start/stop。"
                    )
                })?;
                let dir_owned = dir.to_path_buf();
                let name_owned = name;
                let (path, bytes) = tokio::task::spawn_blocking(move || {
                    write_cpu_profile(&dir_owned, name_owned.as_deref(), &encoded)
                })
                .await
                .map_err(|err| {
                    format!("写入 CPU 采样文件的后台任务失败：{err}\n下一步：重试 profile stop。")
                })??;

                let summary = tokio::task::spawn_blocking(move || {
                    summarize_cpu_profile(&raw, Some(10))
                })
                .await
                .map_err(|err| format!("汇总 CPU 采样结果的后台任务失败：{err}"))?;

                match summary {
                    Ok(summary) => {
                        let duration_ms = summary.total_ms.max(0.0).round() as u64;
                        Ok(StepOutput {
                            summary: format!(
                                "采样 {}ms、{} 个样本、热点见 profile 字段",
                                duration_ms, summary.sample_count
                            ),
                            screenshot: None,
                            profile: Some(CapturedProfile {
                                path,
                                bytes,
                                sample_count: summary.sample_count,
                                duration_ms,
                                sample_interval_ms: summary.sample_interval_ms,
                                function_count: summary.function_count,
                                source: summary.source,
                                hotspots: summary.hotspots,
                                internal: summary.internal,
                                parse_warning: None,
                            }),
                        })
                    }
                    // 摊平失败只降级成告警：文件已经在盘上，回执给出路径，模型可以自己读。
                    Err(err) => {
                        let warning = describe_error(err);
                        log::warn!(
                            "[浏览器工具] 失败 任务=性能采样 阶段=汇总热点 路径={path} 原因={warning}"
                        );
                        Ok(StepOutput {
                            summary: format!("采样文件已保存到 {path}（{bytes} 字节），热点汇总失败"),
                            screenshot: None,
                            profile: Some(CapturedProfile {
                                path,
                                bytes,
                                sample_count: 0,
                                duration_ms: 0,
                                sample_interval_ms: 0.0,
                                function_count: 0,
                                source: SampleSource::Samples,
                                hotspots: Vec::new(),
                                internal: Vec::new(),
                                parse_warning: Some(warning),
                            }),
                        })
                    }
                }
            }
            Action::InitScript(source) => {
                let id = page.add_init_script(&source).await.map_err(describe_error)?;
                let total = page.init_script_ids().len();
                Ok(StepOutput::text(format!(
                    "已注册首屏注入脚本（id={id}，当前共 {total} 条）；后续每次新文档加载都会先执行它"
                )))
            }
            Action::ClearInitScripts => {
                let removed = page.remove_all_init_scripts().await.map_err(describe_error)?;
                Ok(StepOutput::text(format!(
                    "已清除 {removed} 条首屏注入脚本；当前页已有全局副作用需 reload 或 navigate 后才会清空"
                )))
            }
            Action::Close => {
                self.manager.close().await;
                Ok(StepOutput::text(
                    "已关闭内置浏览器；下次调用会自动重新拉起，登录态保留".to_string(),
                ))
            }
        }
    }

    /// 截图一律存盘（计划：中间截图只给路径）：给了 name 用 name，没给就按时间戳+序号生成，
    /// 避免同名覆盖，也保证回执里每张中间图都有可回查的落点。
    fn save_screenshot(&self, name: Option<&str>, data_url: &str) -> Option<String> {
        let dir = self.screenshot_dir.as_deref()?;
        let generated;
        let name = match name {
            Some(name) => name,
            None => {
                let millis = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|since| since.as_millis())
                    .unwrap_or(0);
                let seq = self.screenshot_seq.fetch_add(1, Ordering::Relaxed);
                generated = format!("screenshot-{millis}-{seq}.png");
                generated.as_str()
            }
        };
        save_data_url(dir, name, data_url)
    }

    async fn location(&self) -> Result<(String, String), String> {
        let value = self
            .page
            .eval("({ url: location.href, title: document.title })")
            .await
            .map_err(describe_internal_eval_error)?;
        let url = value
            .get("url")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let title = value
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        // 首页没有预览推流，复用脚本回执的最终地址通知磁贴。
        if !url.is_empty() {
            self.manager.remember_location(url.clone(), title.clone()).await;
        }
        Ok((url, title))
    }
}

impl BrowserHost for LlmBrowserHost {
    fn execute(&self, action: Action) -> HostFuture<'_, StepOutput> {
        Box::pin(async move { self.run(action).await })
    }

    fn current_device(&self) -> DeviceProfile {
        self.page.device_profile()
    }

    fn current_location(&self) -> HostFuture<'_, (String, String)> {
        Box::pin(async move { self.location().await })
    }

    fn abort_profile(&self) -> HostFuture<'_, ()> {
        Box::pin(async move {
            if let Err(err) = self.page.profile_abort().await {
                // 脚本被取消时这里失败不阻断收尾，但必须留痕：本地运行态可能仍记着采样中。
                log::warn!("[浏览器工具] 失败 任务=性能采样 阶段=脚本收尾丢弃采样 原因={err}");
            }
            Ok(())
        })
    }
}

/// 采样原始 `.cpuprofile` 落盘到 `browser-profiles/`，返回 `(完整路径, 字节数)`。
///
/// 默认文件名带本地日期与时分秒；重名（同一秒两次采样、跨天同秒）一律不覆盖，
/// 靠 `create_new` 一路加序号试到占位成功。显式给了文件名时就按它写（覆盖同名文件）。
fn write_cpu_profile(
    dir: &Path,
    name: Option<&str>,
    encoded: &[u8],
) -> Result<(String, u64), String> {
    let stamp = local_profile_stamp();
    write_cpu_profile_with_stamp(dir, name, encoded, &stamp)
}

/// 真正的实现。`stamp` 由调用方给出：「同一秒两次采样」这个前提必须能固定住，
/// 否则重名去重分支只能靠时钟巧合被走到，测出来的是运气而不是行为。
fn write_cpu_profile_with_stamp(
    dir: &Path,
    name: Option<&str>,
    encoded: &[u8],
    stamp: &str,
) -> Result<(String, u64), String> {
    let create_error = |path: &Path, err: std::io::Error| {
        format!(
            "创建 CPU 采样文件失败（{}）：{err}\n下一步：检查磁盘空间与写入权限后重试。",
            path.display()
        )
    };
    std::fs::create_dir_all(dir).map_err(|err| {
        format!(
            "创建 CPU 采样目录失败（{}）：{err}\n下一步：检查工作区写入权限后重试。",
            dir.display()
        )
    })?;

    let (path, mut file) = match name {
        Some(raw_name) => {
            let file_name = Path::new(raw_name)
                .file_name()
                .map(|part| part.to_string_lossy().to_string())
                .filter(|part| !part.trim().is_empty())
                .ok_or_else(|| {
                    "参数错误：profile stop 的文件名无效。\n下一步：传入不含路径符号的合法文件名，或不传文件名使用默认命名。".to_string()
                })?;
            let mut path = dir.join(file_name);
            if path.extension().is_none() {
                path.set_extension("cpuprofile");
            }
            let file = std::fs::File::create(&path).map_err(|err| create_error(&path, err))?;
            (path, file)
        }
        None => {
            let mut chosen = None;
            for attempt in 0..100u32 {
                let candidate = if attempt == 0 {
                    dir.join(format!("profile-{stamp}.cpuprofile"))
                } else {
                    dir.join(format!("profile-{stamp}-{}.cpuprofile", attempt + 1))
                };
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&candidate)
                {
                    Ok(file) => {
                        chosen = Some((candidate, file));
                        break;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(err) => return Err(create_error(&candidate, err)),
                }
            }
            chosen.ok_or_else(|| {
                format!(
                    "创建 CPU 采样文件失败：{} 下同名文件已超过 100 个。\n下一步：清理该目录后重试，或给 profile stop 显式传文件名。",
                    dir.display()
                )
            })?
        }
    };

    file.write_all(encoded).map_err(|err| {
        format!(
            "写入 CPU 采样文件失败（{}）：{err}\n下一步：检查磁盘空间与写入权限后重试。",
            path.display()
        )
    })?;
    Ok((path.to_string_lossy().to_string(), encoded.len() as u64))
}

/// 默认文件名里的本地时间戳 `YYYYMMDD-HHMMSS`；取不到本地偏移时退回 UTC。
fn local_profile_stamp() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

/// `profile start` 撞上「已在采样中」：`PageSession` 的运行态还记着上一轮没停的采样。
fn is_already_profiling(err: &llm_browser::BrowserError) -> bool {
    matches!(err, llm_browser::BrowserError::Cdp { method, .. } if method == PROFILE_START_METHOD)
}

/// 脚本内部生成的 eval（文本定位、等待、读位置）失败：expression 是这边写的，
/// 不是模型写的，不能建议它「改写 expression」。
fn describe_internal_eval_error(err: llm_browser::BrowserError) -> String {
    match &err {
        llm_browser::BrowserError::Cdp { method, message } if method == "Runtime.evaluate" => format!(
            "浏览器执行脚本内置求值时失败：{message}\n下一步：页面上下文可能已变化（跳转/刷新/弹框）；先 browser_snapshot 看现状，再重试这一行或整段脚本。"
        ),
        _ => describe_error(err),
    }
}

/// wait_for 的超时以 `Runtime.evaluate` 的异常返回；必须和「expression 写错」区分开，
/// 否则模型会去改一个它根本没写的表达式。
fn wait_for_error(err: llm_browser::BrowserError, target: &TargetRef, timeout: u64) -> String {
    if let llm_browser::BrowserError::Cdp { method, message } = &err {
        if method == "Runtime.evaluate"
            && (message.contains("等待选择器超时") || message.contains("等待文本超时"))
        {
            return format!(
                "等待超时：{} 在 {timeout}ms 内没有出现。\n下一步：先用 browser_operate 的 screenshot 看当前画面，确认是加载慢还是条件写错；条件没错就把超时加长（上限 15000），或改用更稳定的 CSS 选择器 / text=可见文本。",
                target.label()
            );
        }
    }
    describe_internal_eval_error(err)
}

fn target_parts(target: &TargetRef) -> (Option<&str>, Option<&str>) {
    (target.selector(), target.uid())
}

fn parse_text_candidates(value: &Value) -> Vec<TextCandidate> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(TextCandidate {
                        index: item.get("index")?.as_u64()? as usize,
                        visible: item.get("visible")?.as_bool()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 多命中取文档顺序里第一个可见的；全不可见返回 `None`。
fn pick_text_candidate(candidates: &[TextCandidate]) -> Option<usize> {
    candidates
        .iter()
        .find(|candidate| candidate.visible)
        .map(|candidate| candidate.index)
}

fn wait_text_expression(literal: &str, timeout: u64) -> Result<String, String> {
    let literal = serde_json::to_string(literal)
        .map_err(|err| format!("文本目标编码失败：{err}"))?;
    Ok(format!(
        "new Promise(function(resolve,reject){{var literal={literal};var start=Date.now();function match(){{var all=document.querySelectorAll('body *');for(var i=0;i<all.length;i++){{var el=all[i];if((el.innerText||'').trim()!==literal)continue;var kids=el.querySelectorAll('*');var minimal=true;for(var k=0;k<kids.length;k++){{if((kids[k].innerText||'').trim()===literal){{minimal=false;break;}}}}if(minimal&&el.getClientRects().length>0&&getComputedStyle(el).visibility!=='hidden')return true;}}return false;}}function tick(){{if(match())return resolve(true);if(Date.now()-start>{timeout})return reject(new Error('等待文本超时 '+literal));setTimeout(tick,100);}}tick();}})"
    ))
}

fn device_label(device: DeviceProfile) -> &'static str {
    match device {
        DeviceProfile::Desktop => "desktop",
        DeviceProfile::Phone => "phone",
        DeviceProfile::Tablet => "tablet",
    }
}

fn short_text(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn save_data_url(dir: &Path, name: &str, data_url: &str) -> Option<String> {
    let file_name = Path::new(name).file_name()?.to_string_lossy().to_string();
    if file_name.is_empty() {
        return None;
    }
    let mime = data_url.split(';').next().unwrap_or_default();
    let extension = if mime.contains("jpeg") || mime.contains("jpg") {
        "jpg"
    } else if mime.contains("png") {
        "png"
    } else {
        "webp"
    };
    let mut path = dir.join(file_name);
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    let payload = data_url.split_once(',').map(|(_, payload)| payload)?;
    let bytes = decode_base64(payload)?;
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().to_string())
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_known_vector() {
        assert_eq!(decode_base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(decode_base64("SGk="), Some(b"Hi".to_vec()));
    }

    #[test]
    fn text_candidate_should_pick_first_visible_match() {
        let value = serde_json::json!([
            { "index": 2, "visible": false },
            { "index": 5, "visible": true },
            { "index": 9, "visible": true }
        ]);
        let candidates = parse_text_candidates(&value);
        assert_eq!(candidates.len(), 3);
        assert_eq!(pick_text_candidate(&candidates), Some(5));
        assert_eq!(pick_text_candidate(&[]), None);
        assert_eq!(
            pick_text_candidate(&[TextCandidate {
                index: 1,
                visible: false
            }]),
            None,
            "命中但全不可见时不给目标"
        );
    }

    #[test]
    fn wait_text_expression_should_carry_literal_and_timeout() {
        let expression = wait_text_expression("知道了", 2500).expect("可生成");
        assert!(expression.contains("\"知道了\""));
        assert!(expression.contains("setTimeout(tick,100)"));
        assert!(expression.contains("2500"));
    }

    #[test]
    fn wait_for_uid_rejection_points_to_usable_alternatives() {
        assert!(WAIT_FOR_UID_REJECTION.contains("不认 uid"), "{WAIT_FOR_UID_REJECTION}");
        assert!(WAIT_FOR_UID_REJECTION.contains("wait 动作"), "{WAIT_FOR_UID_REJECTION}");
        assert!(WAIT_FOR_UID_REJECTION.contains("eval"), "{WAIT_FOR_UID_REJECTION}");
        assert!(
            WAIT_FOR_UID_REJECTION.contains("CSS 选择器"),
            "拒绝文案必须给出能用的目标写法：{WAIT_FOR_UID_REJECTION}"
        );
    }

    #[test]
    fn wait_for_timeout_should_get_dedicated_text() {
        let text = wait_for_error(
            llm_browser::BrowserError::Cdp {
                method: "Runtime.evaluate".to_string(),
                message: "Error: 等待选择器超时 #result".to_string(),
            },
            &TargetRef::Selector("#result".to_string()),
            10_000,
        );
        assert!(text.contains("等待超时"), "{text}");
        assert!(text.contains("#result"), "点明等的是哪个目标：{text}");
        assert!(text.contains("10000ms"), "{text}");
        assert!(text.contains("15000"), "给出可调的等待上限：{text}");
        assert!(text.contains("screenshot"), "给出确认手段：{text}");
        assert!(
            !text.contains("expression"),
            "超时不是写错表达式，不许给改写建议：{text}"
        );

        let text = wait_for_error(
            llm_browser::BrowserError::Cdp {
                method: "Runtime.evaluate".to_string(),
                message: "Error: 等待文本超时 知道了".to_string(),
            },
            &TargetRef::Text("知道了".to_string()),
            3_000,
        );
        assert!(text.contains("text=知道了"), "文本目标用 label 显示：{text}");
    }

    #[test]
    fn internal_eval_failure_should_not_blame_expression() {
        let text = describe_internal_eval_error(llm_browser::BrowserError::Cdp {
            method: "Runtime.evaluate".to_string(),
            message: "Execution context was destroyed".to_string(),
        });
        assert!(text.contains("页面上下文"), "{text}");
        assert!(!text.contains("expression"), "{text}");
    }

    #[test]
    fn non_eval_errors_should_keep_structured_next_steps() {
        let text = describe_error(llm_browser::BrowserError::Cdp {
            method: "browser_fill".to_string(),
            message: "not an input".to_string(),
        });
        assert!(text.contains("browser_fill"), "{text}");
        assert!(text.contains("input/textarea/select"), "{text}");
    }

    #[test]
    fn save_data_url_writes_decoded_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "pai-browser-tools-test-{}",
            std::process::id()
        ));
        let path = save_data_url(&dir, "shot.png", "data:image/png;base64,aGVsbG8=");
        let path = path.expect("应能存盘");
        let bytes = std::fs::read(&path).expect("应能读回");
        assert_eq!(bytes, b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_dir_lives_under_downloads_sibling() {
        assert!(profile_dir_from_screenshot_dir(None).is_none());
        let prod = PathBuf::from("E:/pai/chat/conversations/c1/downloads/browser-screenshots");
        let resolved = profile_dir_from_screenshot_dir(Some(&prod)).expect("应推导出目录");
        assert_eq!(
            resolved.to_string_lossy().replace('\\', "/"),
            "E:/pai/chat/conversations/c1/downloads/browser-profiles"
        );
    }

    #[test]
    fn recording_dir_lives_under_downloads_sibling() {
        assert!(recording_dir_from_screenshot_dir(None).is_none());
        let prod = PathBuf::from("E:/pai/chat/conversations/c1/downloads/browser-screenshots");
        let resolved = recording_dir_from_screenshot_dir(Some(&prod)).expect("应推导出目录");
        assert_eq!(
            resolved.to_string_lossy().replace('\\', "/"),
            "E:/pai/chat/conversations/c1/downloads/browser-recordings"
        );
        // 非标准目录名（测试或调用方直接给目录）时落在自己下面，不做第三套推导。
        let plain = PathBuf::from("E:/tmp/shots");
        assert_eq!(
            recording_dir_from_screenshot_dir(Some(&plain))
                .expect("应推导出目录")
                .to_string_lossy()
                .replace('\\', "/"),
            "E:/tmp/shots/browser-recordings"
        );
    }

    #[test]
    fn write_cpu_profile_should_never_overwrite_previous_file() {
        let dir = std::env::temp_dir().join(format!(
            "pai-browser-profile-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let encoded =
            serde_json::to_vec(&serde_json::json!({ "nodes": [], "samples": [] })).expect("序列化");
        // 时间戳固定住：重名去重必须靠这一行成为确定前提，不能靠两次调用恰好落在同一秒。
        const STAMP: &str = "20261214-053000";
        let name_of = |path: &str| {
            Path::new(path)
                .file_name()
                .expect("有文件名")
                .to_string_lossy()
                .to_string()
        };

        let (first, bytes) =
            write_cpu_profile_with_stamp(&dir, None, &encoded, STAMP).expect("默认命名存盘");
        let (second, _) =
            write_cpu_profile_with_stamp(&dir, None, &encoded, STAMP).expect("第二次默认命名存盘");
        let (third, _) =
            write_cpu_profile_with_stamp(&dir, None, &encoded, STAMP).expect("第三次默认命名存盘");

        assert!(bytes > 0);
        assert_eq!(name_of(&first), "profile-20261214-053000.cpuprofile");
        assert_eq!(name_of(&second), "profile-20261214-053000-2.cpuprofile");
        assert_eq!(name_of(&third), "profile-20261214-053000-3.cpuprofile");
        for path in [&first, &second, &third] {
            assert!(Path::new(path).exists(), "三份采样都必须留在盘上：{path}");
        }

        let (named_path, _) =
            write_cpu_profile_with_stamp(&dir, Some("../sub/my-trace"), &encoded, STAMP)
                .expect("自定义命名存盘");
        let normalized = named_path.replace('\\', "/");
        assert!(normalized.ends_with("/my-trace.cpuprofile"), "{normalized}");
        assert!(!normalized.contains(".."), "路径穿越必须被剥离：{normalized}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
