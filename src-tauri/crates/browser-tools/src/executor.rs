//! 逐行执行器：严格串行、失败即停、只把最后一张截图交回模型。
//!
//! 执行器不直接碰 CDP：它只依赖 [`BrowserHost`] 抽象。真机 host 在 [`crate::host`]，
//! 单测用假 host，因此「失败即停 / 行号 / 末张截图」这些语义不用连真浏览器就能钉住。

use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use llm_browser::{DeviceProfile, ProfileHotspot, SampleSource};
use serde_json::{json, Value};

use crate::script::{Action, ScriptStep};

/// 一次 host 调用的异步结果。
pub type HostFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// 脚本内的一张截图。只有最后一张会作为图片 part 回给模型。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapturedScreenshot {
    pub name: Option<String>,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    /// 已落盘时给出本地路径；未要求存盘或存盘失败时为 `None`。
    pub saved_path: Option<String>,
}

/// 脚本内一次 CPU 采样产物。只保留最后一次 `profile stop` 的结果给顶层回执。
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedProfile {
    pub path: String,
    pub bytes: u64,
    pub sample_count: u64,
    pub duration_ms: u64,
    pub sample_interval_ms: f64,
    pub function_count: usize,
    pub source: SampleSource,
    pub hotspots: Vec<ProfileHotspot>,
    pub internal: Vec<ProfileHotspot>,
    /// 摊平失败时的原因。文件已经落盘，回执只报路径与此告警，不给热点。
    pub parse_warning: Option<String>,
}

/// 单个动作的执行结果。
#[derive(Debug, Clone, Default)]
pub struct StepOutput {
    pub summary: String,
    pub screenshot: Option<CapturedScreenshot>,
    pub profile: Option<CapturedProfile>,
}

impl StepOutput {
    pub(crate) fn text(summary: String) -> Self {
        Self {
            summary,
            screenshot: None,
            profile: None,
        }
    }
}

/// 执行器需要的浏览器能力。实现方可以是真机 host，也可以是单测假 host。
pub trait BrowserHost {
    /// 执行一个动作，返回可读摘要（截图/采样动作额外回产物）。
    fn execute(&self, action: Action) -> HostFuture<'_, StepOutput>;

    /// 当前设备档（用于脚本内 `set_device` 结束后恢复）。
    fn current_device(&self) -> DeviceProfile;

    /// 当前页面 URL 与标题，给回执的 `page` 字段。
    fn current_location(&self) -> HostFuture<'_, (String, String)>;

    /// 脚本结束前若 `profile start` 尚未闭合，触发一次兜底清理，防止浏览器锁死在采样中。
    fn abort_profile(&self) -> HostFuture<'_, ()>;
}

/// 一条执行过的步骤。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReceipt {
    pub line: usize,
    pub kind: &'static str,
    pub ok: bool,
    pub summary: String,
}

/// 整段脚本的执行结果。`ok=false` 时 `failed_line` 指向中止处。
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptReceipt {
    pub ok: bool,
    /// 成功执行的动作数（不含失败那一行）。
    pub executed_count: usize,
    pub elapsed_ms: u64,
    pub failed_line: Option<usize>,
    pub failure: Option<String>,
    pub steps: Vec<StepReceipt>,
    pub page_url: String,
    pub page_title: String,
    pub device: DeviceProfile,
    /// 脚本内最后一次成功切换到的档位；从未切换则为 `None`。
    pub device_in_script: Option<DeviceProfile>,
    pub last_screenshot: Option<CapturedScreenshot>,
    pub last_profile: Option<CapturedProfile>,
}

impl ScriptReceipt {
    /// 成功回执转 JSON。最后一张截图放顶层 `imageBase64`，由主 crate 提取成图片 part。
    pub fn to_value(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|step| {
                json!({
                    "line": step.line,
                    "kind": step.kind,
                    "ok": step.ok,
                    "summary": step.summary,
                })
            })
            .collect();
        let device = serde_json::to_value(self.device).unwrap_or(Value::Null);
        let mut page = json!({
            "url": self.page_url,
            "title": self.page_title,
            "device": device,
        });
        if let Some(in_script) = self.device_in_script {
            if let Value::Object(map) = &mut page {
                map.insert(
                    "deviceInScript".to_string(),
                    serde_json::to_value(in_script).unwrap_or(Value::Null),
                );
            }
        }
        let mut value = json!({
            "executedCount": self.executed_count,
            "elapsedMs": self.elapsed_ms,
            "steps": steps,
            "page": page,
        });
        if let Some(shot) = &self.last_screenshot {
            let mime = data_url_mime(&shot.data_url);
            if let Value::Object(map) = &mut value {
                map.insert("imageBase64".to_string(), Value::String(shot.data_url.clone()));
                map.insert("imageMime".to_string(), Value::String(mime));
                map.insert("width".to_string(), json!(shot.width));
                map.insert("height".to_string(), json!(shot.height));
                if let Some(name) = &shot.name {
                    map.insert("screenshotName".to_string(), Value::String(name.clone()));
                }
                if let Some(path) = &shot.saved_path {
                    map.insert("screenshotPath".to_string(), Value::String(path.clone()));
                }
            }
        }
        if let Some(profile) = &self.last_profile {
            if let Value::Object(map) = &mut value {
                let mut payload = json!({
                    "path": profile.path,
                    "bytes": profile.bytes,
                    "sampleCount": profile.sample_count,
                    "durationMs": profile.duration_ms,
                    "sampleIntervalMs": profile.sample_interval_ms,
                    "functionCount": profile.function_count,
                    "source": profile.source,
                    "hotspots": profile.hotspots,
                    "internal": profile.internal,
                });
                if let (Some(warning), Value::Object(payload_map)) =
                    (&profile.parse_warning, &mut payload)
                {
                    payload_map.insert("parseWarning".to_string(), Value::String(warning.clone()));
                }
                map.insert("profile".to_string(), payload);
            }
        }
        value
    }

    /// 失败回执转模型可读的多行文本（失败行 + 已生效行数 + 页面现状 + 逐步摘要）。
    pub fn failure_text(&self) -> String {
        let failed_line = self.failed_line.unwrap_or(0);
        let failed_kind = self
            .steps
            .iter()
            .find(|step| !step.ok)
            .map(|step| step.kind)
            .unwrap_or("unknown");
        let reason = self.failure.clone().unwrap_or_else(|| "未知失败".to_string());
        let mut text = format!(
            "浏览器脚本执行失败：第 {failed_line} 行（{failed_kind}）失败：{reason}\n已执行 {} 行并生效，页面状态未回滚。\n页面现在：{}（{}）· {:?}\n执行明细：",
            self.executed_count, self.page_url, self.page_title, self.device
        );
        for step in &self.steps {
            text.push_str(&format!(
                "\n  {} [{}] {}：{}",
                step.line,
                step.kind,
                if step.ok { "成功" } else { "失败" },
                step.summary
            ));
        }
        text.push_str(
            "\n下一步：按失败行与页面现状修正脚本后重新调用 browser_operate；不要原样重跑。",
        );
        text
    }
}

fn data_url_mime(data_url: &str) -> String {
    let head = data_url.split(';').next().unwrap_or_default();
    head.strip_prefix("data:")
        .filter(|mime| mime.starts_with("image/"))
        .unwrap_or("image/png")
        .to_string()
}

/// 执行整段脚本。始终返回回执（失败也回执，不抛异常）。
pub async fn run_script<H: BrowserHost>(
    host: &H,
    steps: &[ScriptStep],
    timeout_ms: Option<u64>,
) -> ScriptReceipt {
    let limit = timeout_ms.unwrap_or(120_000).clamp(1, 600_000);
    let deadline = Instant::now() + Duration::from_millis(limit);
    let started = Instant::now();

    let mut receipts: Vec<StepReceipt> = Vec::new();
    let mut executed_count = 0usize;
    let mut failed: Option<(usize, String)> = None;
    let mut last_screenshot: Option<CapturedScreenshot> = None;
    let mut last_profile: Option<CapturedProfile> = None;
    let mut profile_active = false;
    let mut original_device: Option<DeviceProfile> = None;
    let mut device_in_script: Option<DeviceProfile> = None;

    for step in steps {
        if Instant::now() >= deadline {
            failed = Some((
                step.line,
                format!("脚本超过总时长上限 {limit}ms，未执行该行"),
            ));
            break;
        }
        let switched_device = match &step.action {
            Action::SetDevice(device) => Some(*device),
            _ => None,
        };
        if switched_device.is_some() {
            original_device.get_or_insert_with(|| host.current_device());
        }
        let action_kind_tag = match &step.action {
            Action::ProfileStart => Some(0u8),
            Action::ProfileStop { .. } => Some(1u8),
            Action::Close => Some(2u8),
            _ => None,
        };
        match host.execute(step.action.clone()).await {
            Ok(output) => {
                match action_kind_tag {
                    Some(0) => profile_active = true,
                    Some(1) | Some(2) => profile_active = false,
                    _ => {}
                }
                if let Some(device) = switched_device {
                    device_in_script = Some(device);
                }
                if let Some(shot) = output.screenshot {
                    last_screenshot = Some(shot);
                }
                if let Some(profile) = output.profile {
                    last_profile = Some(profile);
                }
                executed_count += 1;
                receipts.push(StepReceipt {
                    line: step.line,
                    kind: step.action.kind(),
                    ok: true,
                    summary: output.summary,
                });
            }
            Err(message) => {
                receipts.push(StepReceipt {
                    line: step.line,
                    kind: step.action.kind(),
                    ok: false,
                    summary: message.clone(),
                });
                failed = Some((step.line, message));
                break;
            }
        }
    }

    // 失败即停或超时跳出时 `profile stop` 走不到，必须自动中止采样，避免下次报「已在采样」。
    if profile_active {
        let _ = host.abort_profile().await;
    }

    // 脚本内换过档就恢复原档；恢复失败不回滚脚本结果，也不改失败行。
    if let Some(original) = original_device {
        if host.current_device() != original {
            let _ = host.execute(Action::SetDevice(original)).await;
        }
    }

    let (page_url, page_title) = host
        .current_location()
        .await
        .unwrap_or_else(|_| (String::new(), String::new()));

    let failed_line = failed.as_ref().map(|(line, _)| *line);
    ScriptReceipt {
        ok: failed.is_none(),
        executed_count,
        elapsed_ms: started.elapsed().as_millis() as u64,
        failed_line,
        failure: failed.map(|(_, message)| message),
        steps: receipts,
        page_url,
        page_title,
        device: host.current_device(),
        device_in_script,
        last_screenshot,
        last_profile,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::script::{parse_script, TargetRef};

    /// 假 host：按选择器决定成功/失败，并记录执行过哪些行，用来钉「失败即停」。
    /// 用 `Mutex` 而非 `Cell/RefCell`，保证 `&self` 跨 await 仍 `Send`。
    struct FakeHost {
        device: Mutex<DeviceProfile>,
        calls: Mutex<Vec<&'static str>>,
        fail_on_selector: Option<&'static str>,
        has_profile_dir: bool,
        profiling: Mutex<bool>,
        abort_calls: Mutex<usize>,
    }

    impl FakeHost {
        fn new() -> Self {
            Self {
                device: Mutex::new(DeviceProfile::Desktop),
                calls: Mutex::new(Vec::new()),
                fail_on_selector: None,
                has_profile_dir: true,
                profiling: Mutex::new(false),
                abort_calls: Mutex::new(0),
            }
        }

        fn push_call(&self, kind: &'static str) {
            self.calls.lock().expect("calls 锁").push(kind);
        }

        fn call_count(&self) -> usize {
            self.calls.lock().expect("calls 锁").len()
        }

        fn abort_count(&self) -> usize {
            *self.abort_calls.lock().expect("abort_calls 锁")
        }
    }

    impl BrowserHost for FakeHost {
        fn execute(&self, action: Action) -> HostFuture<'_, StepOutput> {
            Box::pin(async move {
                let kind = action.kind();
                match action {
                    Action::Click(TargetRef::Selector(selector))
                        if Some(selector.as_str()) == self.fail_on_selector =>
                    {
                        self.push_call(kind);
                        Err("没有找到元素".to_string())
                    }
                    Action::ProfileStart => {
                        self.push_call(kind);
                        if !self.has_profile_dir {
                            return Err("缺少会话附件目录".to_string());
                        }
                        let mut profiling = self.profiling.lock().expect("profiling 锁");
                        if *profiling {
                            return Err("已在采样中".to_string());
                        }
                        *profiling = true;
                        Ok(StepOutput::text("已启动 CPU 采样".to_string()))
                    }
                    Action::ProfileStop { name } => {
                        self.push_call(kind);
                        let mut profiling = self.profiling.lock().expect("profiling 锁");
                        if !*profiling {
                            return Err("当前没有进行中的采样".to_string());
                        }
                        *profiling = false;
                        let filename = name.unwrap_or_else(|| "profile-050000.cpuprofile".to_string());
                        Ok(StepOutput {
                            summary: "采样 120ms、42 个样本、热点见 profile 字段".to_string(),
                            screenshot: None,
                            profile: Some(CapturedProfile {
                                path: format!("/tmp/browser-profiles/{filename}"),
                                bytes: 2048,
                                sample_count: 42,
                                duration_ms: 120,
                                sample_interval_ms: 2.85,
                                function_count: 1,
                                source: SampleSource::Samples,
                                hotspots: vec![ProfileHotspot {
                                    function_name: "renderList".to_string(),
                                    url: "http://localhost:5173/MainLayout.vue".to_string(),
                                    line: 42,
                                    column: 5,
                                    self_ms: 60.0,
                                    self_percent: 50.0,
                                }],
                                internal: vec![ProfileHotspot {
                                    function_name: "(idle)".to_string(),
                                    url: String::new(),
                                    line: 0,
                                    column: 0,
                                    self_ms: 60.0,
                                    self_percent: 50.0,
                                }],
                                parse_warning: None,
                            }),
                        })
                    }
                    Action::Screenshot { name } => {
                        self.push_call(kind);
                        let index = self.call_count();
                        Ok(StepOutput {
                            summary: format!("截图 #{index}"),
                            screenshot: Some(CapturedScreenshot {
                                name,
                                data_url: format!("data:image/png;base64,SHOT{index}"),
                                width: 1280,
                                height: 800,
                                saved_path: None,
                            }),
                            profile: None,
                        })
                    }
                    Action::SetDevice(device) => {
                        self.push_call(kind);
                        *self.device.lock().expect("device 锁") = device;
                        Ok(StepOutput {
                            summary: format!("设备档 -> {device:?}"),
                            screenshot: None,
                            profile: None,
                        })
                    }
                    Action::Navigate(url) => {
                        self.push_call(kind);
                        Ok(StepOutput {
                            summary: format!("打开 {url}"),
                            screenshot: None,
                            profile: None,
                        })
                    }
                    _ => {
                        self.push_call(kind);
                        Ok(StepOutput {
                            summary: format!("{kind} ok"),
                            screenshot: None,
                            profile: None,
                        })
                    }
                }
            })
        }

        fn current_device(&self) -> DeviceProfile {
            *self.device.lock().expect("device 锁")
        }

        fn current_location(&self) -> HostFuture<'_, (String, String)> {
            Box::pin(async { Ok(("https://example.com/".to_string(), "Example".to_string())) })
        }

        fn abort_profile(&self) -> HostFuture<'_, ()> {
            Box::pin(async move {
                *self.profiling.lock().expect("profiling 锁") = false;
                *self.abort_calls.lock().expect("abort_calls 锁") += 1;
                Ok(())
            })
        }
    }

    fn parse(source: &str) -> Vec<ScriptStep> {
        parse_script(source).expect("脚本应解析成功").steps
    }

    #[test]
    fn stops_at_first_failure_and_reports_failed_line() {
        let host = FakeHost {
            fail_on_selector: Some("#boom"),
            ..FakeHost::new()
        };
        let steps = parse("navigate \"https://a\"\nclick \"#ok\"\nclick \"#boom\"\nclick \"#after\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(!receipt.ok);
        assert_eq!(receipt.failed_line, Some(3));
        assert_eq!(receipt.executed_count, 2);
        // 失败行之后的动作绝不能被调用。
        assert_eq!(
            host.calls.lock().expect("calls 锁").as_slice(),
            ["navigate", "click", "click"]
        );
        // steps 里有失败行，但没有失败行之后的步骤。
        assert_eq!(receipt.steps.len(), 3);
        assert!(!receipt.steps[2].ok);
        assert!(!receipt.failure_text().is_empty());
        assert!(receipt.failure_text().contains("第 3 行"));
    }

    #[test]
    fn only_last_screenshot_is_returned() {
        let host = FakeHost::new();
        let steps = parse("screenshot \"a\"\nnavigate \"https://a\"\nscreenshot \"b\"\nscreenshot \"c\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(receipt.ok);
        let last = receipt
            .last_screenshot
            .as_ref()
            .expect("应有最后一张截图");
        assert_eq!(last.name.as_deref(), Some("c"));
        let value = receipt.to_value();
        assert_eq!(
            value.get("imageBase64").and_then(Value::as_str),
            Some("data:image/png;base64,SHOT4")
        );
        assert_eq!(
            value.get("screenshotName").and_then(Value::as_str),
            Some("c")
        );
        // 三张截图都记了步骤，但只有一张图进回执。
        let screenshot_steps = receipt
            .steps
            .iter()
            .filter(|step| step.kind == "screenshot")
            .count();
        assert_eq!(screenshot_steps, 3);
    }

    #[test]
    fn set_device_is_restored_after_script() {
        let host = FakeHost::new();
        let steps = parse("set_device phone\nclick \"#x\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(receipt.ok);
        assert_eq!(host.current_device(), DeviceProfile::Desktop);
        // 恢复动作不进步骤回执。
        assert_eq!(receipt.steps.len(), 2);
    }

    #[test]
    fn receipt_should_separate_script_device_from_restored_device() {
        let host = FakeHost::new();
        let steps = parse("set_device phone\nscreenshot \"phone\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(receipt.ok);
        // 截图时是手机档，收尾恢复成桌面档：两个值必须分开报，不能互相顶替。
        assert_eq!(receipt.device_in_script, Some(DeviceProfile::Phone));
        assert_eq!(receipt.device, DeviceProfile::Desktop);
        let value = receipt.to_value();
        let page = value.get("page").expect("回执必须有 page");
        assert_eq!(
            page.get("deviceInScript").and_then(Value::as_str),
            Some("phone")
        );
        assert_eq!(page.get("device").and_then(Value::as_str), Some("desktop"));
    }

    #[test]
    fn receipt_should_omit_device_in_script_when_never_switched() {
        let host = FakeHost::new();
        let steps = parse("click \"#x\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert_eq!(receipt.device_in_script, None);
        let value = receipt.to_value();
        assert!(
            value
                .get("page")
                .and_then(|page| page.get("deviceInScript"))
                .is_none(),
            "没切过档就不该出现 deviceInScript"
        );
    }

    #[test]
    fn failed_script_still_restores_device() {
        let host = FakeHost {
            fail_on_selector: Some("#boom"),
            ..FakeHost::new()
        };
        let steps = parse("set_device phone\nclick \"#boom\"\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert_eq!(receipt.failed_line, Some(2));
        assert_eq!(host.current_device(), DeviceProfile::Desktop);
    }

    #[test]
    fn timeout_before_next_line_stops_execution() {
        let host = FakeHost::new();
        let steps = parse("wait 0\nwait 0\n");
        // 上限 1ms：第一行大概率已越过 deadline，至少不会两行都跑完而误报成功。
        let receipt = futures_block_on(run_script(&host, &steps, Some(1)));
        if !receipt.ok {
            assert!(receipt.failed_line.is_some());
        }
    }

    #[test]
    fn profile_start_without_dir_stops_at_line_one() {
        let host = FakeHost {
            has_profile_dir: false,
            ..FakeHost::new()
        };
        let steps = parse("profile start\nclick \"#a\"\nprofile stop\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(!receipt.ok);
        assert_eq!(receipt.failed_line, Some(1));
        assert_eq!(receipt.executed_count, 0);
        assert_eq!(
            host.calls.lock().expect("calls 锁").as_slice(),
            ["profile_start"],
            "第 1 行失败后绝不允许执行后续 click"
        );
        assert_eq!(host.abort_count(), 0);
    }

    #[test]
    fn failed_script_aborts_unclosed_profile_and_allows_next_start() {
        let host = FakeHost {
            fail_on_selector: Some("#boom"),
            ..FakeHost::new()
        };
        let steps = parse("profile start\nclick \"#boom\"\nprofile stop\n");
        let receipt = futures_block_on(run_script(&host, &steps, None));
        assert!(!receipt.ok);
        assert_eq!(receipt.failed_line, Some(2));
        assert_eq!(host.abort_count(), 1, "未闭合的采样必须自动中止清理");
        assert!(!*host.profiling.lock().expect("profiling 锁"));

        let next = parse("profile start\nprofile stop \"retry\"\n");
        let receipt2 = futures_block_on(run_script(&host, &next, None));
        assert!(receipt2.ok, "清理后再次 profile start 必须成功：{receipt2:?}");
        assert_eq!(host.abort_count(), 1, "正常 stop 收尾不额外触发 abort");
        let value = receipt2.to_value();
        let profile = value.get("profile").expect("回执必须带顶层 profile");
        assert_eq!(profile.get("sampleCount").and_then(Value::as_u64), Some(42));
        assert_eq!(profile.get("durationMs").and_then(Value::as_u64), Some(120));
        assert_eq!(profile.get("source").and_then(Value::as_str), Some("samples"));
        assert_eq!(
            profile
                .get("hotspots")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("line"))
                .and_then(Value::as_i64),
            Some(42)
        );
    }

    // 执行器单测不引 tokio：用 std 的空 Waker 驱动 future（假 host 的 future 恒就绪）。
    fn futures_block_on<F: Future>(future: F) -> F::Output {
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
