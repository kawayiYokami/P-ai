//! 性能采样：CDP `Profiler` 起停、`.cpuprofile` 摊平成热点清单，以及首屏注入脚本登记。
//!
//! 只做 `.cpuprofile`（nodes / samples / timeDeltas），不碰 Chrome Trace：前者结构多年不变，
//! 摊平结果的正确性不依赖模型自己解析。
//!
//! 状态错误一律走 `BrowserError::Cdp`，`method` 取本文件的 `PROFILE_*` / `INIT_SCRIPT_*` 常量
//! 作判据（同 `browser_uid` 的先例），不新增错误变体——上层两处对 `BrowserError` 穷举匹配。

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use crate::error::BrowserError;
use crate::page::PageSession;

/// 已在采样时再 start。
pub const PROFILE_START_METHOD: &str = "browser_profile_start";
/// 未在采样时 stop。
pub const PROFILE_STOP_METHOD: &str = "browser_profile_stop";
/// `.cpuprofile` 结构不合法，无法摊平。
pub const PROFILE_PARSE_METHOD: &str = "browser_profile_parse";
/// 移除一个本会话没登记过的注入脚本标识。
pub const INIT_SCRIPT_REMOVE_METHOD: &str = "browser_init_script_remove";

pub const DEFAULT_TOP_N: usize = 15;
pub const MAX_TOP_N: usize = 50;

pub fn clamp_top_n(top_n: Option<usize>) -> usize {
    top_n.unwrap_or(DEFAULT_TOP_N).clamp(1, MAX_TOP_N)
}

type CallFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, BrowserError>> + Send + 'a>>;

/// 采样与注入的 CDP 注入面：生产直连 [`PageSession`]，单测换成记录调用的假实现。
pub(crate) trait CdpSurface: Sync {
    fn cdp_call<'a>(&'a self, method: &'a str, params: Value) -> CallFuture<'a>;
}

impl CdpSurface for PageSession {
    fn cdp_call<'a>(&'a self, method: &'a str, params: Value) -> CallFuture<'a> {
        Box::pin(self.call(method, params))
    }
}

fn state_error(method: &str, message: String) -> BrowserError {
    BrowserError::Cdp {
        method: method.to_string(),
        message,
    }
}

async fn disable_best_effort<S: CdpSurface + ?Sized>(surface: &S, stage: &str) {
    if let Err(err) = surface.cdp_call("Profiler.disable", json!({})).await {
        log::warn!("[LLM 浏览器] 失败 任务=性能采样 阶段={stage} 动作=Profiler.disable 原因={err}");
    }
}

/// 采样运行态。锁横跨 CDP 调用，保证 start / stop / abort 串行，不会两个 start 同时判空。
#[derive(Default)]
pub(crate) struct ProfilerControl {
    started_at: tokio::sync::Mutex<Option<Instant>>,
}

impl ProfilerControl {
    async fn start<S: CdpSurface + ?Sized>(&self, surface: &S) -> Result<(), BrowserError> {
        let mut started_at = self.started_at.lock().await;
        if let Some(started) = *started_at {
            return Err(state_error(
                PROFILE_START_METHOD,
                format!(
                    "已在采样中（已采 {} 毫秒），不能重复 start；先 stop 取结果或 abort 丢弃",
                    started.elapsed().as_millis()
                ),
            ));
        }
        let begun = async {
            surface.cdp_call("Profiler.enable", json!({})).await?;
            surface.cdp_call("Profiler.start", json!({})).await
        }
        .await;
        if let Err(err) = begun {
            disable_best_effort(surface, "开始采样失败回滚").await;
            return Err(err);
        }
        *started_at = Some(Instant::now());
        Ok(())
    }

    /// 本地状态先清再发命令：stop 本身失败也不会把状态卡在「采样中」。
    async fn stop<S: CdpSurface + ?Sized>(
        &self,
        surface: &S,
    ) -> Result<(Value, Duration), BrowserError> {
        let mut started_at = self.started_at.lock().await;
        let Some(started) = started_at.take() else {
            return Err(state_error(
                PROFILE_STOP_METHOD,
                "当前没有进行中的采样，先 start 再 stop".to_string(),
            ));
        };
        let stopped = surface.cdp_call("Profiler.stop", json!({})).await;
        disable_best_effort(surface, "停止采样后关闭").await;
        let mut response = stopped?;
        let profile = response
            .get_mut("profile")
            .map(Value::take)
            .filter(Value::is_object)
            .ok_or_else(|| state_error("Profiler.stop", "返回缺少 profile 对象".to_string()))?;
        Ok((profile, started.elapsed()))
    }

    /// 兜底收尾：不论本地是否记着在采样都发 `Profiler.disable`——上层的 start/stop future
    /// 被取消时浏览器侧可能仍在采样而本地已是空闲。返回值是本地是否记着在采样。
    async fn abort<S: CdpSurface + ?Sized>(&self, surface: &S) -> Result<bool, BrowserError> {
        let mut started_at = self.started_at.lock().await;
        let was_running = started_at.take().is_some();
        surface.cdp_call("Profiler.disable", json!({})).await?;
        Ok(was_running)
    }
}

/// 首屏注入脚本登记：记住 `addScriptToEvaluateOnNewDocument` 返回的 identifier，供移除与收尾。
#[derive(Default)]
pub(crate) struct InitScriptRegistry {
    identifiers: StdMutex<Vec<String>>,
}

impl InitScriptRegistry {
    fn snapshot(&self) -> Vec<String> {
        self.identifiers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn forget(&self, identifier: &str) {
        self.identifiers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|known| known != identifier);
    }

    async fn add<S: CdpSurface + ?Sized>(
        &self,
        surface: &S,
        source: &str,
    ) -> Result<String, BrowserError> {
        let response = surface
            .cdp_call(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": source }),
            )
            .await?;
        let identifier = response
            .get("identifier")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| {
                state_error(
                    "Page.addScriptToEvaluateOnNewDocument",
                    "返回缺少 identifier".to_string(),
                )
            })?;
        self.identifiers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(identifier.clone());
        Ok(identifier)
    }

    async fn remove<S: CdpSurface + ?Sized>(
        &self,
        surface: &S,
        identifier: &str,
    ) -> Result<(), BrowserError> {
        let known = self.snapshot();
        if !known.iter().any(|item| item == identifier) {
            return Err(state_error(
                INIT_SCRIPT_REMOVE_METHOD,
                format!("注入脚本标识 {identifier} 未在本页登记；当前已登记：{known:?}"),
            ));
        }
        surface
            .cdp_call(
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({ "identifier": identifier }),
            )
            .await?;
        self.forget(identifier);
        Ok(())
    }

    /// 逐个移除全部已登记脚本；单个失败记 warn 继续，全部试完后若有失败返回第一个错误。
    async fn remove_all<S: CdpSurface + ?Sized>(&self, surface: &S) -> Result<usize, BrowserError> {
        let mut removed = 0;
        let mut first_error = None;
        for identifier in self.snapshot() {
            match surface
                .cdp_call(
                    "Page.removeScriptToEvaluateOnNewDocument",
                    json!({ "identifier": identifier }),
                )
                .await
            {
                Ok(_) => {
                    self.forget(&identifier);
                    removed += 1;
                }
                Err(err) => {
                    log::warn!(
                        "[LLM 浏览器] 失败 任务=首屏注入 阶段=全部移除 标识={identifier} 原因={err}"
                    );
                    first_error.get_or_insert(err);
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(removed),
        }
    }
}

impl PageSession {
    pub async fn profile_start(&self) -> Result<(), BrowserError> {
        let begun = Instant::now();
        let result = self.profiler.start(self).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match &result {
            Ok(()) => log::info!(
                "[LLM 浏览器] 完成 任务=性能采样 阶段=开始采样 target={} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
            Err(err) => log::warn!(
                "[LLM 浏览器] 失败 任务=性能采样 阶段=开始采样 target={} 原因={err} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
        }
        result
    }

    /// 返回 `Profiler.stop` 的 `profile` 对象，即 `.cpuprofile` 结构，可原样落盘。
    pub async fn profile_stop(&self) -> Result<Value, BrowserError> {
        let begun = Instant::now();
        let result = self.profiler.stop(self).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match result {
            Ok((profile, sampled)) => {
                let count = |field: &str| profile.get(field).and_then(Value::as_array).map_or(0, Vec::len);
                log::info!(
                    "[LLM 浏览器] 完成 任务=性能采样 阶段=停止采样 target={} 采样时长毫秒={} 节点数={} 样本数={} 耗时毫秒={elapsed_ms}",
                    self.target_id(),
                    sampled.as_millis(),
                    count("nodes"),
                    count("samples"),
                );
                Ok(profile)
            }
            Err(err) => {
                log::warn!(
                    "[LLM 浏览器] 失败 任务=性能采样 阶段=停止采样 target={} 原因={err} 耗时毫秒={elapsed_ms}",
                    self.target_id()
                );
                Err(err)
            }
        }
    }

    /// 兜底收尾（脚本中途失败、stop 永远执行不到时调用）：本地状态无条件复位，
    /// 再发 `Profiler.disable`；返回本地是否记着在采样。页面已死时 CDP 报错，但本地已复位。
    pub async fn profile_abort(&self) -> Result<bool, BrowserError> {
        let begun = Instant::now();
        let result = self.profiler.abort(self).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match &result {
            Ok(was_running) => log::info!(
                "[LLM 浏览器] 完成 任务=性能采样 阶段=中止 target={} 中止前在采样={was_running} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
            Err(err) => log::warn!(
                "[LLM 浏览器] 失败 任务=性能采样 阶段=中止 target={} 原因={err} 本地状态=已复位 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
        }
        result
    }

    /// 挂首屏注入脚本：此后每个新文档一生成就先执行它，所以「先挂再 navigate」能覆盖首屏。
    /// 返回 identifier，本会话同时记住它。
    pub async fn add_init_script(&self, source: &str) -> Result<String, BrowserError> {
        let begun = Instant::now();
        let result = self.init_scripts.add(self, source).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match &result {
            Ok(identifier) => log::info!(
                "[LLM 浏览器] 完成 任务=首屏注入 阶段=挂载 target={} 标识={identifier} 脚本字节={} 耗时毫秒={elapsed_ms}",
                self.target_id(),
                source.len()
            ),
            Err(err) => log::warn!(
                "[LLM 浏览器] 失败 任务=首屏注入 阶段=挂载 target={} 原因={err} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
        }
        result
    }

    pub async fn remove_init_script(&self, identifier: &str) -> Result<(), BrowserError> {
        let begun = Instant::now();
        let result = self.init_scripts.remove(self, identifier).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match &result {
            Ok(()) => log::info!(
                "[LLM 浏览器] 完成 任务=首屏注入 阶段=移除 target={} 标识={identifier} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
            Err(err) => log::warn!(
                "[LLM 浏览器] 失败 任务=首屏注入 阶段=移除 target={} 标识={identifier} 原因={err} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
        }
        result
    }

    /// 收尾用：移除本会话登记的全部注入脚本，返回成功移除的个数。
    pub async fn remove_all_init_scripts(&self) -> Result<usize, BrowserError> {
        let begun = Instant::now();
        let result = self.init_scripts.remove_all(self).await;
        let elapsed_ms = begun.elapsed().as_millis();
        match &result {
            Ok(removed) => log::info!(
                "[LLM 浏览器] 完成 任务=首屏注入 阶段=全部移除 target={} 个数={removed} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
            Err(err) => log::warn!(
                "[LLM 浏览器] 失败 任务=首屏注入 阶段=全部移除 target={} 原因={err} 耗时毫秒={elapsed_ms}",
                self.target_id()
            ),
        }
        result
    }

    pub fn init_script_ids(&self) -> Vec<String> {
        self.init_scripts.snapshot()
    }
}

/// 一个合并后的函数（`functionName + url + line` 相同即同一函数）。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileHotspot {
    /// 匿名函数给 `(anonymous)`；内部伪函数保留原名（如 `(program)`）。
    pub function_name: String,
    /// 页面脚本给真实 URL，内部脚本给空串。
    pub url: String,
    /// 1 起的行号；0 表示无。
    pub line: i64,
    /// 1 起的列号；0 表示无。打包产物整文件一行时，靠它区分同一行里的不同函数。
    pub column: i64,
    pub self_ms: f64,
    /// 占全部样本（含伪函数）的百分比。
    pub self_percent: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SampleSource {
    /// 按 `samples` 数组逐个计数。
    Samples,
    /// 没有 `samples` 时退回节点自带的 `hitCount`。
    HitCount,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    /// 业务函数，按 self 时间降序取前 N。
    pub hotspots: Vec<ProfileHotspot>,
    /// `(program)` / `(idle)` / `(garbage collector)` 等伪函数，单独排序、不截断。
    pub internal: Vec<ProfileHotspot>,
    /// 截断前的业务函数个数（只计 self 样本 > 0 的）。
    pub function_count: usize,
    pub sample_count: u64,
    pub sample_interval_ms: f64,
    pub total_ms: f64,
    pub source: SampleSource,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FunctionKey {
    function_name: String,
    url: String,
    line: i64,
    /// 1 起的列号；0 表示无。打包产物常整文件一行，只靠行号会把同行的多个匿名函数误合成一条。
    column: i64,
}

fn parse_error(message: String) -> BrowserError {
    state_error(PROFILE_PARSE_METHOD, message)
}

fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

/// V8 的伪节点是固定的一小组名字。
///
/// 不用「括号包裹 + 无 url」通判：匿名业务函数的展示名本身就叫 `(anonymous)`，
/// 引擎在某些上下文（eval、内部脚本）会原样发出这个字面名，通判会把它当内部项，
/// 让回执说成「不属任何业务函数」。
const INTERNAL_FUNCTION_NAMES: &[&str] = &[
    "(root)",
    "(program)",
    "(idle)",
    "(garbage collector)",
    "(deopt)",
    "(comments)",
];

fn is_internal(raw_name: &str, url: &str) -> bool {
    url.is_empty() && INTERNAL_FUNCTION_NAMES.contains(&raw_name)
}

/// 把 `.cpuprofile` 摊平成热点清单（纯函数）。
///
/// - 命中数：`samples` 非空时按其中节点 id 计数，否则用各节点 `hitCount`；
/// - 每样本毫秒：`samples` 模式取 `sum(timeDeltas) / samples.len()`，
///   `hitCount` 模式（或 timeDeltas 总和 ≤ 0）取 `(endTime - startTime) / 总命中数`，单位 μs → ms；
/// - 同一 `functionName + url + line` 的所有节点（不同调用点、递归各层）合并计 self；
/// - 伪函数单列，百分比分母是全部样本（含伪函数）。
pub fn summarize_cpu_profile(
    profile: &Value,
    top_n: Option<usize>,
) -> Result<ProfileSummary, BrowserError> {
    let nodes = profile
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| parse_error("缺少 nodes 数组".to_string()))?;

    let mut functions: Vec<(FunctionKey, bool)> = Vec::new();
    let mut function_index: HashMap<FunctionKey, usize> = HashMap::new();
    let mut node_function: HashMap<i64, usize> = HashMap::with_capacity(nodes.len());
    let mut node_hits: Vec<(usize, u64)> = Vec::with_capacity(nodes.len());

    for node in nodes {
        let id = node
            .get("id")
            .and_then(Value::as_i64)
            .ok_or_else(|| parse_error("节点缺少数字 id".to_string()))?;
        let frame = node.get("callFrame");
        let field = |name: &str| frame.and_then(|frame| frame.get(name));
        let raw_name = field("functionName").and_then(Value::as_str).unwrap_or("");
        let url = field("url").and_then(Value::as_str).unwrap_or("").to_string();
        let line_number = field("lineNumber").and_then(Value::as_i64).unwrap_or(-1);
        let column_number = field("columnNumber").and_then(Value::as_i64).unwrap_or(-1);
        let internal = is_internal(raw_name, &url);
        let key = FunctionKey {
            function_name: if raw_name.is_empty() {
                "(anonymous)".to_string()
            } else {
                raw_name.to_string()
            },
            url,
            line: if line_number >= 0 { line_number + 1 } else { 0 },
            column: if column_number >= 0 { column_number + 1 } else { 0 },
        };
        let index = match function_index.get(&key) {
            Some(index) => *index,
            None => {
                let index = functions.len();
                functions.push((key.clone(), internal));
                function_index.insert(key, index);
                index
            }
        };
        node_function.insert(id, index);
        node_hits.push((index, node.get("hitCount").and_then(Value::as_u64).unwrap_or(0)));
    }

    let mut counts = vec![0u64; functions.len()];
    let samples = profile
        .get("samples")
        .and_then(Value::as_array)
        .filter(|samples| !samples.is_empty());
    let source = match samples {
        Some(samples) => {
            for sample in samples {
                if let Some(index) = sample.as_i64().and_then(|id| node_function.get(&id)) {
                    counts[*index] += 1;
                }
            }
            SampleSource::Samples
        }
        None => {
            for (index, hits) in &node_hits {
                counts[*index] += hits;
            }
            SampleSource::HitCount
        }
    };
    let sample_count: u64 = counts.iter().sum();

    let delta_interval_us = samples.and_then(|samples| {
        let sum: f64 = profile
            .get("timeDeltas")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(Value::as_f64)
            .sum();
        (sum > 0.0).then(|| sum / samples.len() as f64)
    });
    let span_interval_us = || {
        let start = profile.get("startTime").and_then(Value::as_f64)?;
        let end = profile.get("endTime").and_then(Value::as_f64)?;
        (end > start && sample_count > 0).then(|| (end - start) / sample_count as f64)
    };
    let interval_ms = delta_interval_us.or_else(span_interval_us).unwrap_or(0.0) / 1000.0;

    let mut ranked: Vec<(u64, usize)> = counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .map(|(index, count)| (*count, index))
        .collect();
    ranked.sort_by(|(count_a, index_a), (count_b, index_b)| {
        let (key_a, key_b) = (&functions[*index_a].0, &functions[*index_b].0);
        count_b
            .cmp(count_a)
            .then_with(|| key_a.function_name.cmp(&key_b.function_name))
            .then_with(|| key_a.url.cmp(&key_b.url))
            .then_with(|| key_a.line.cmp(&key_b.line))
            .then_with(|| key_a.column.cmp(&key_b.column))
    });

    let to_hotspot = |count: u64, index: usize| {
        let key = &functions[index].0;
        ProfileHotspot {
            function_name: key.function_name.clone(),
            url: key.url.clone(),
            line: key.line,
            column: key.column,
            self_ms: round_to(count as f64 * interval_ms, 2),
            self_percent: round_to(count as f64 * 100.0 / sample_count as f64, 2),
        }
    };
    let (internal, user): (Vec<_>, Vec<_>) = ranked
        .into_iter()
        .partition(|(_, index)| functions[*index].1);
    let function_count = user.len();

    Ok(ProfileSummary {
        hotspots: user
            .into_iter()
            .take(clamp_top_n(top_n))
            .map(|(count, index)| to_hotspot(count, index))
            .collect(),
        internal: internal
            .into_iter()
            .map(|(count, index)| to_hotspot(count, index))
            .collect(),
        function_count,
        sample_count,
        sample_interval_ms: round_to(interval_ms, 3),
        total_ms: round_to(sample_count as f64 * interval_ms, 2),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: i64, name: &str, url: &str, line: i64, hit_count: u64) -> Value {
        json!({
            "id": id,
            "callFrame": {
                "functionName": name,
                "scriptId": if url.is_empty() { "0" } else { "17" },
                "url": url,
                "lineNumber": line,
                "columnNumber": 0
            },
            "hitCount": hit_count
        })
    }

    const APP: &str = "https://example.test/app.js";

    /// 与 `node` 同构，但可指定列号，用于验证同行不同列的区分。
    fn node_at(id: i64, name: &str, url: &str, line: i64, column: i64) -> Value {
        json!({
            "id": id,
            "callFrame": {
                "functionName": name,
                "scriptId": if url.is_empty() { "0" } else { "17" },
                "url": url,
                "lineNumber": line,
                "columnNumber": column
            },
            "hitCount": 0
        })
    }

    /// 节点 hitCount 与 samples 一致；timeDeltas 总和 = endTime - startTime = 10 样本 × 500μs。
    fn consistent_profile() -> Value {
        json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node(2, "(program)", "", -1, 2),
                node(3, "render", APP, 9, 3),
                node(4, "", APP, 41, 1),
                node(5, "(idle)", "", -1, 2),
                node(6, "layout", APP, 99, 2),
            ],
            "startTime": 1_000_000,
            "endTime": 1_005_000,
            "samples": [3, 2, 3, 6, 5, 4, 3, 2, 6, 5],
            "timeDeltas": [200, 800, 500, 500, 300, 700, 500, 500, 600, 400]
        })
    }

    fn without_samples(mut profile: Value) -> Value {
        let object = profile.as_object_mut().expect("测试 profile 是对象");
        object.remove("samples");
        object.remove("timeDeltas");
        profile
    }

    #[test]
    fn hit_count_and_samples_should_agree() {
        let by_samples = summarize_cpu_profile(&consistent_profile(), None).expect("应能摊平");
        let by_hits =
            summarize_cpu_profile(&without_samples(consistent_profile()), None).expect("应能摊平");
        assert_eq!(by_samples.source, SampleSource::Samples);
        assert_eq!(by_hits.source, SampleSource::HitCount);
        assert_eq!(by_samples.hotspots, by_hits.hotspots);
        assert_eq!(by_samples.internal, by_hits.internal);
        assert_eq!(by_samples.sample_count, 10);
        assert_eq!(by_samples.sample_interval_ms, 0.5);
        assert_eq!(by_samples.total_ms, by_hits.total_ms);

        let top = &by_samples.hotspots[0];
        assert_eq!(
            (top.function_name.as_str(), top.url.as_str(), top.line),
            ("render", APP, 10),
            "lineNumber 0 起，回执 1 起"
        );
        assert_eq!(top.self_ms, 1.5);
        assert_eq!(top.self_percent, 30.0);
        assert!(by_samples
            .hotspots
            .iter()
            .any(|spot| spot.function_name == "(anonymous)" && spot.line == 42));
    }

    #[test]
    fn samples_should_win_over_conflicting_hit_count() {
        let mut profile = consistent_profile();
        profile["nodes"][2]["hitCount"] = json!(999);
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert_eq!(summary.source, SampleSource::Samples);
        assert_eq!(summary.hotspots[0].self_ms, 1.5, "有 samples 时 hitCount 不参与");
    }

    #[test]
    fn interval_should_come_from_time_deltas_not_a_fixed_guess() {
        let profile = json!({
            "nodes": [node(1, "(root)", "", -1, 0), node(2, "work", APP, 0, 0)],
            "startTime": 0,
            "endTime": 99_999_999,
            "samples": [2, 2, 2, 2],
            "timeDeltas": [100, 300, 200, 400]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert_eq!(summary.sample_interval_ms, 0.25, "1000μs / 4 样本");
        assert_eq!(summary.hotspots[0].self_ms, 1.0);
        assert_eq!(summary.total_ms, 1.0);
    }

    #[test]
    fn same_function_at_different_call_sites_should_merge() {
        let profile = json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node(2, "onClick", APP, 4, 0),
                node(3, "onScroll", APP, 20, 0),
                node(4, "formatDate", APP, 70, 0),
                node(5, "formatDate", APP, 70, 0),
                node(6, "formatDate", "https://example.test/other.js", 70, 0),
            ],
            "samples": [4, 5, 5, 6, 2],
            "timeDeltas": [1000, 1000, 1000, 1000, 1000]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        let format_here: Vec<_> = summary
            .hotspots
            .iter()
            .filter(|spot| spot.function_name == "formatDate" && spot.url == APP)
            .collect();
        assert_eq!(format_here.len(), 1, "同函数不同调用点必须合并成一行");
        assert_eq!(format_here[0].self_ms, 3.0);
        assert_eq!(summary.hotspots[0].function_name, "formatDate");
        assert!(
            summary
                .hotspots
                .iter()
                .any(|spot| spot.url.ends_with("other.js")),
            "不同 URL 的同名函数不合并"
        );
        assert_eq!(summary.function_count, 3);
    }

    #[test]
    fn recursion_should_merge_into_one_function() {
        let profile = json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node(2, "walk", APP, 10, 0),
                node(3, "visit", APP, 30, 0),
                node(4, "walk", APP, 10, 0),
                node(5, "walk", APP, 10, 0),
            ],
            "samples": [2, 4, 5, 5, 3],
            "timeDeltas": [2000, 2000, 2000, 2000, 2000]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert_eq!(summary.hotspots.len(), 2);
        assert_eq!(summary.hotspots[0].function_name, "walk");
        assert_eq!(summary.hotspots[0].self_ms, 8.0, "递归各层 self 合并");
        assert_eq!(summary.hotspots[0].self_percent, 80.0);
    }

    #[test]
    fn internal_pseudo_functions_should_be_listed_separately() {
        let profile = json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node(2, "(program)", "", -1, 0),
                node(3, "(idle)", "", -1, 0),
                node(4, "(garbage collector)", "", -1, 0),
                node(5, "tick", APP, 1, 0),
                node(6, "", "", -1, 0),
            ],
            "samples": [3, 3, 3, 3, 2, 2, 4, 5, 6, 3],
            "timeDeltas": [1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        let internal: Vec<_> = summary
            .internal
            .iter()
            .map(|spot| spot.function_name.as_str())
            .collect();
        assert_eq!(internal, vec!["(idle)", "(program)", "(garbage collector)"]);
        assert!(summary
            .hotspots
            .iter()
            .all(|spot| !spot.function_name.starts_with("(idle)")
                && !spot.function_name.starts_with("(program)")));
        assert!(
            summary
                .hotspots
                .iter()
                .any(|spot| spot.function_name == "(anonymous)" && spot.url.is_empty()),
            "无名且无 URL 的是匿名函数，不是伪函数"
        );
        let tick = summary
            .hotspots
            .iter()
            .find(|spot| spot.function_name == "tick")
            .expect("业务函数应在热点里");
        assert_eq!(tick.self_percent, 10.0, "分母含伪函数样本");
    }

    #[test]
    fn same_line_different_column_should_not_merge() {
        // 打包产物整文件一行：同一行有多个匿名函数，行号相同、列号不同。
        let profile = json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node_at(2, "", APP, 0, 120),
                node_at(3, "", APP, 0, 460),
            ],
            "samples": [2, 2, 3, 3, 3],
            "timeDeltas": [1000, 1000, 1000, 1000, 1000]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert_eq!(summary.function_count, 2, "同行不同列是两个函数");
        let columns: Vec<i64> = summary.hotspots.iter().map(|spot| spot.column).collect();
        assert_eq!(columns, vec![461, 121], "列号为 1 起，按热度降序");
        assert_eq!(summary.hotspots[0].self_ms, 3.0);
        assert_eq!(summary.hotspots[1].self_ms, 2.0);
    }

    #[test]
    fn anonymous_named_function_with_url_is_not_internal() {
        // 引擎在某些上下文会把字面名 `(anonymous)` 原样发出，且带真实 url。
        let profile = json!({
            "nodes": [
                node(1, "(root)", "", -1, 0),
                node(2, "(anonymous)", APP, 12, 0),
                node(3, "(idle)", "", -1, 0),
            ],
            "samples": [2, 2, 2, 3],
            "timeDeltas": [1000, 1000, 1000, 1000]
        });
        let summary = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert!(
            summary
                .hotspots
                .iter()
                .any(|spot| spot.function_name == "(anonymous)" && spot.url == APP),
            "带 url 的 (anonymous) 是业务函数"
        );
        let internal: Vec<_> = summary
            .internal
            .iter()
            .map(|spot| spot.function_name.as_str())
            .collect();
        assert_eq!(internal, vec!["(idle)"]);
    }

    #[test]
    fn top_n_should_truncate_after_sorting() {
        let mut nodes = vec![node(1, "(root)", "", -1, 0)];
        let mut samples = Vec::new();
        for i in 0..60i64 {
            nodes.push(node(i + 2, &format!("fn{i:02}"), APP, i, 0));
            for _ in 0..=i {
                samples.push(i + 2);
            }
        }
        let deltas = vec![100; samples.len()];
        let profile = json!({ "nodes": nodes, "samples": samples, "timeDeltas": deltas });

        let default = summarize_cpu_profile(&profile, None).expect("应能摊平");
        assert_eq!(default.hotspots.len(), DEFAULT_TOP_N);
        assert_eq!(default.function_count, 60);
        assert_eq!(default.hotspots[0].function_name, "fn59");
        assert!(default
            .hotspots
            .windows(2)
            .all(|pair| pair[0].self_ms >= pair[1].self_ms));

        let capped = summarize_cpu_profile(&profile, Some(500)).expect("应能摊平");
        assert_eq!(capped.hotspots.len(), MAX_TOP_N);
        let floor = summarize_cpu_profile(&profile, Some(0)).expect("应能摊平");
        assert_eq!(floor.hotspots.len(), 1);
        assert_eq!(floor.hotspots[0].function_name, "fn59");
    }

    #[test]
    fn empty_profiles_should_not_panic() {
        for profile in [
            json!({ "nodes": [], "samples": [], "timeDeltas": [] }),
            json!({ "nodes": [node(1, "(root)", "", -1, 0)], "startTime": 5, "endTime": 5 }),
            json!({ "nodes": [node(1, "(root)", "", -1, 0)], "samples": [], "timeDeltas": [] }),
        ] {
            let summary = summarize_cpu_profile(&profile, None).expect("空采样也应能摊平");
            assert!(summary.hotspots.is_empty());
            assert!(summary.internal.is_empty());
            assert_eq!(summary.sample_count, 0);
            assert_eq!(summary.sample_interval_ms, 0.0);
            assert_eq!(summary.total_ms, 0.0);
        }
        let missing = summarize_cpu_profile(&json!({}), None).expect_err("缺 nodes 应报错");
        assert!(matches!(
            missing,
            BrowserError::Cdp { ref method, .. } if method == PROFILE_PARSE_METHOD
        ));
    }

    #[derive(Default)]
    struct FakeSurface {
        calls: StdMutex<Vec<String>>,
        failing: Vec<&'static str>,
        next_identifier: std::sync::atomic::AtomicU32,
    }

    impl FakeSurface {
        fn failing(methods: &[&'static str]) -> Self {
            Self {
                failing: methods.to_vec(),
                ..Self::default()
            }
        }

        fn take_calls(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock().expect("测试锁不应中毒"))
        }
    }

    impl CdpSurface for FakeSurface {
        fn cdp_call<'a>(&'a self, method: &'a str, _params: Value) -> CallFuture<'a> {
            self.calls
                .lock()
                .expect("测试锁不应中毒")
                .push(method.to_string());
            let result = if self.failing.iter().any(|failing| *failing == method) {
                Err(BrowserError::Closed)
            } else {
                Ok(match method {
                    "Profiler.stop" => json!({ "profile": { "nodes": [], "samples": [] } }),
                    "Page.addScriptToEvaluateOnNewDocument" => {
                        let id = self
                            .next_identifier
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        json!({ "identifier": id.to_string() })
                    }
                    _ => json!({}),
                })
            };
            Box::pin(async move { result })
        }
    }

    fn method_of(err: &BrowserError) -> &str {
        match err {
            BrowserError::Cdp { method, .. } => method,
            other => panic!("期望 Cdp 错误，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn profiler_should_reject_double_start_and_stop_without_start() {
        let surface = FakeSurface::default();
        let control = ProfilerControl::default();

        let err = control.stop(&surface).await.expect_err("未采样 stop 应报错");
        assert_eq!(method_of(&err), PROFILE_STOP_METHOD);
        assert!(surface.take_calls().is_empty(), "状态错误不发 CDP");

        control.start(&surface).await.expect("首次 start 应成功");
        assert_eq!(surface.take_calls(), vec!["Profiler.enable", "Profiler.start"]);
        let err = control.start(&surface).await.expect_err("重复 start 应报错");
        assert_eq!(method_of(&err), PROFILE_START_METHOD);
        assert!(surface.take_calls().is_empty());

        let (profile, _) = control.stop(&surface).await.expect("stop 应成功");
        assert!(profile.get("nodes").is_some(), "返回的是 profile 对象本身");
        assert_eq!(surface.take_calls(), vec!["Profiler.stop", "Profiler.disable"]);
        let err = control.stop(&surface).await.expect_err("stop 后再 stop 应报错");
        assert_eq!(method_of(&err), PROFILE_STOP_METHOD);
    }

    #[tokio::test]
    async fn profiler_failures_should_not_leave_running_state() {
        let surface = FakeSurface::failing(&["Profiler.start"]);
        let control = ProfilerControl::default();
        assert!(control.start(&surface).await.is_err());
        assert_eq!(
            surface.take_calls(),
            vec!["Profiler.enable", "Profiler.start", "Profiler.disable"],
            "start 失败要回滚 disable"
        );
        let err = control.stop(&surface).await.expect_err("start 失败后不算在采样");
        assert_eq!(method_of(&err), PROFILE_STOP_METHOD);

        let surface = FakeSurface::failing(&["Profiler.stop"]);
        control.start(&surface).await.expect("start 应成功");
        assert!(control.stop(&surface).await.is_err());
        control
            .start(&surface)
            .await
            .expect("stop 失败后本地已复位，可重新 start");
    }

    #[tokio::test]
    async fn abort_should_always_disable_and_reset() {
        let surface = FakeSurface::default();
        let control = ProfilerControl::default();
        assert!(!control.abort(&surface).await.expect("空闲 abort 也应成功"));
        assert_eq!(surface.take_calls(), vec!["Profiler.disable"]);

        control.start(&surface).await.expect("start 应成功");
        assert!(control.abort(&surface).await.expect("abort 应成功"));
        control.start(&surface).await.expect("abort 后可重新 start");

        let dead = FakeSurface::failing(&["Profiler.disable"]);
        assert!(control.abort(&dead).await.is_err(), "页面已死时如实报错");
        control.start(&surface).await.expect("abort 报错时本地也已复位");
    }

    #[tokio::test]
    async fn init_scripts_should_remember_identifiers_for_removal() {
        let surface = FakeSurface::default();
        let registry = InitScriptRegistry::default();
        let first = registry.add(&surface, "window.a = 1").await.expect("挂载应成功");
        let second = registry.add(&surface, "window.b = 2").await.expect("挂载应成功");
        assert_eq!(registry.snapshot(), vec![first.clone(), second.clone()]);

        let err = registry
            .remove(&surface, "nope")
            .await
            .expect_err("未登记标识应报错");
        assert_eq!(method_of(&err), INIT_SCRIPT_REMOVE_METHOD);

        registry.remove(&surface, &first).await.expect("移除应成功");
        assert_eq!(registry.snapshot(), vec![second]);
        assert_eq!(registry.remove_all(&surface).await.expect("全部移除应成功"), 1);
        assert!(registry.snapshot().is_empty());

        let dead = FakeSurface::failing(&["Page.removeScriptToEvaluateOnNewDocument"]);
        let kept = registry.add(&surface, "x").await.expect("挂载应成功");
        assert!(registry.remove_all(&dead).await.is_err());
        assert_eq!(registry.snapshot(), vec![kept], "移除失败的标识保留登记");
    }
}
