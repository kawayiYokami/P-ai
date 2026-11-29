// ==================== 模型健康度（24 小时成功率）====================
//
// 回答一个问题：这个模型最近靠不靠谱。
//
// 统计键是 `provider_key + model_name`，不是 api_config_id：同一个模型换过 key、换过
// base_url 之后，成功率应该还在同一条线上，否则「这个模型行不行」这个判断就被拆碎了。
// api_config 只是「能不能推」的载体，是另一件事，查询时再单独解析短 ID。
//
// 内存态是唯一实时源：24 个 UTC 小时桶，当前小时往前数 24 格，整桶过期即丢。
// 落盘只服务 7 天兜底，异步批量刷，不做启动回填——重启后窗口为空是允许的。
//
// 分类是这套东西能不能用的分水岭：鉴权错、参数错、上下文超长都不说明模型不可靠，
// 把它们算进成功率，用户填错一个 key 就能把好模型排到最后。所以这三类单独计数、
// 不进评分分母，只在结果里单列。

/// 24 小时窗口保留的小时桶数。
const MODEL_HEALTH_WINDOW_HOURS: i64 = 24;
/// 落盘兜底窗口：7 天。
const MODEL_HEALTH_RETENTION_HOURS: i64 = 24 * 7;
/// 批量刷盘的最小间隔：请求路径只碰内存，攒够这段时间再落一次。
const MODEL_HEALTH_FLUSH_INTERVAL_SECONDS: i64 = 30;

/// 失败类别。前四类里 `Auth` / `Param` / `ContextOverflow` 不进评分分母，`RateLimit`
/// 进——限流说明这条 key 打到额度了，但也确实是「此刻调不通」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelFailureKind {
    Auth,
    Param,
    ContextOverflow,
    RateLimit,
    Network,
    Timeout,
    Other,
}

impl ModelFailureKind {
    /// 这个类别算不算「模型不可靠」。只有 true 的类别进成功率分母。
    ///
    /// 只给测试用：生产侧评分不消费这个判据，删掉它会让分类口径失去唯一断言点。
    #[cfg(test)]
    fn counts_toward_score(self) -> bool {
        !matches!(
            self,
            ModelFailureKind::Auth | ModelFailureKind::Param | ModelFailureKind::ContextOverflow
        )
    }

    fn as_str(self) -> &'static str {
        match self {
            ModelFailureKind::Auth => "auth",
            ModelFailureKind::Param => "param",
            ModelFailureKind::ContextOverflow => "context_overflow",
            ModelFailureKind::RateLimit => "rate_limit",
            ModelFailureKind::Network => "network",
            ModelFailureKind::Timeout => "timeout",
            ModelFailureKind::Other => "other",
        }
    }
}

/// 分类规则的一条匹配项。
#[derive(Debug, Clone, Copy)]
enum FailurePattern {
    /// HTTP 状态码。按「非数字分隔出的整段 token」精确比对，避免把 token 计数里的数字认成状态码。
    StatusCode(&'static str),
    /// 错误文本里的子串（已转小写）。
    Contains(&'static str),
}

impl FailurePattern {
    fn hit(self, lower: &str) -> bool {
        match self {
            FailurePattern::StatusCode(code) => contains_status_code(lower, code),
            FailurePattern::Contains(needle) => lower.contains(needle),
        }
    }
}

/// 分类表：从上往下扫，第一条命中的胜出，都没命中归 `Other`。
///
/// 顺序不是随手排的，三条约束：
/// 1. `Auth` 必须在最前：401/403 的正文里常带 "invalid request" 一类字眼，放后面会被参数类抢走。
/// 2. `ContextOverflow` 必须排在 `Param` 前：上下文超长绝大多数是 400，先命中参数类就废了。
/// 3. `RateLimit` 排在 `Param` 前：429 的正文里也有 "invalid request"。
const MODEL_FAILURE_RULES: &[(ModelFailureKind, &[FailurePattern])] = &[
    (
        ModelFailureKind::Auth,
        &[
            FailurePattern::StatusCode("401"),
            FailurePattern::StatusCode("403"),
            FailurePattern::Contains("invalid api key"),
            FailurePattern::Contains("invalid_api_key"),
            FailurePattern::Contains("incorrect api key"),
            FailurePattern::Contains("api key not valid"),
            FailurePattern::Contains("unauthorized"),
            FailurePattern::Contains("authentication"),
            FailurePattern::Contains("permission denied"),
            FailurePattern::Contains("no auth"),
        ],
    ),
    (
        ModelFailureKind::ContextOverflow,
        &[
            FailurePattern::Contains("context_length_exceeded"),
            FailurePattern::Contains("maximum context length"),
            FailurePattern::Contains("context length exceeded"),
            FailurePattern::Contains("too many tokens"),
            FailurePattern::Contains("reduce the length"),
            FailurePattern::Contains("prompt is too long"),
            FailurePattern::Contains("input is too long"),
        ],
    ),
    (
        ModelFailureKind::RateLimit,
        &[
            FailurePattern::StatusCode("429"),
            FailurePattern::Contains("rate limit"),
            FailurePattern::Contains("rate_limit"),
            FailurePattern::Contains("too many requests"),
            FailurePattern::Contains("resource_exhausted"),
            FailurePattern::Contains("quota exceeded"),
        ],
    ),
    (
        ModelFailureKind::Timeout,
        &[
            FailurePattern::Contains("timeout"),
            FailurePattern::Contains("timed out"),
            FailurePattern::Contains("time out"),
            FailurePattern::Contains("etimedout"),
        ],
    ),
    (
        ModelFailureKind::Network,
        &[
            FailurePattern::Contains("connection reset"),
            FailurePattern::Contains("connection refused"),
            FailurePattern::Contains("connection lost"),
            FailurePattern::Contains("connection error"),
            FailurePattern::Contains("econnreset"),
            FailurePattern::Contains("econnrefused"),
            FailurePattern::Contains("socket hang up"),
            FailurePattern::Contains("fetch failed"),
            FailurePattern::Contains("failed to fetch"),
            FailurePattern::Contains("network error"),
            FailurePattern::Contains("upstream connect"),
            FailurePattern::Contains("broken pipe"),
            FailurePattern::Contains("unexpected eof"),
            FailurePattern::Contains("error sending request"),
        ],
    ),
    (
        ModelFailureKind::Param,
        &[
            FailurePattern::StatusCode("400"),
            FailurePattern::StatusCode("404"),
            FailurePattern::StatusCode("422"),
            FailurePattern::Contains("invalid request"),
            FailurePattern::Contains("invalid_request"),
            FailurePattern::Contains("bad request"),
            FailurePattern::Contains("invalid parameter"),
            FailurePattern::Contains("invalid_parameter"),
            FailurePattern::Contains("unsupported"),
        ],
    ),
];

/// 把一次请求失败的错误文本归到七类里。
///
/// 原始错误文本由调用方原样写进日志，这里只返回类别——分类规则将来一定会改，
/// 没有原文就改不动。
fn classify_model_failure_kind(err: &str) -> ModelFailureKind {
    let lower = err.to_ascii_lowercase();
    for (kind, patterns) in MODEL_FAILURE_RULES {
        if patterns.iter().any(|pattern| pattern.hit(&lower)) {
            return *kind;
        }
    }
    ModelFailureKind::Other
}

/// 一个模型的计数。所有字段都是累计值。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ModelHealthCounters {
    requests: u64,
    success: u64,
    auth: u64,
    param: u64,
    context_overflow: u64,
    rate_limit: u64,
    network: u64,
    timeout: u64,
    other: u64,
}

impl ModelHealthCounters {
    fn add_success(&mut self) {
        self.requests = self.requests.saturating_add(1);
        self.success = self.success.saturating_add(1);
    }

    fn add_failure(&mut self, kind: ModelFailureKind) {
        self.requests = self.requests.saturating_add(1);
        match kind {
            ModelFailureKind::Auth => self.auth = self.auth.saturating_add(1),
            ModelFailureKind::Param => self.param = self.param.saturating_add(1),
            ModelFailureKind::ContextOverflow => {
                self.context_overflow = self.context_overflow.saturating_add(1)
            }
            ModelFailureKind::RateLimit => self.rate_limit = self.rate_limit.saturating_add(1),
            ModelFailureKind::Network => self.network = self.network.saturating_add(1),
            ModelFailureKind::Timeout => self.timeout = self.timeout.saturating_add(1),
            ModelFailureKind::Other => self.other = self.other.saturating_add(1),
        }
    }

    /// `self - other`，逐字段饱和减。刷盘时用来算「上次刷过之后新增了多少」。
    fn saturating_sub(&self, other: &ModelHealthCounters) -> ModelHealthCounters {
        ModelHealthCounters {
            requests: self.requests.saturating_sub(other.requests),
            success: self.success.saturating_sub(other.success),
            auth: self.auth.saturating_sub(other.auth),
            param: self.param.saturating_sub(other.param),
            context_overflow: self.context_overflow.saturating_sub(other.context_overflow),
            rate_limit: self.rate_limit.saturating_sub(other.rate_limit),
            network: self.network.saturating_sub(other.network),
            timeout: self.timeout.saturating_sub(other.timeout),
            other: self.other.saturating_sub(other.other),
        }
    }

    fn saturating_add_assign(&mut self, other: &ModelHealthCounters) {
        self.requests = self.requests.saturating_add(other.requests);
        self.success = self.success.saturating_add(other.success);
        self.auth = self.auth.saturating_add(other.auth);
        self.param = self.param.saturating_add(other.param);
        self.context_overflow = self.context_overflow.saturating_add(other.context_overflow);
        self.rate_limit = self.rate_limit.saturating_add(other.rate_limit);
        self.network = self.network.saturating_add(other.network);
        self.timeout = self.timeout.saturating_add(other.timeout);
        self.other = self.other.saturating_add(other.other);
    }

    fn is_empty(&self) -> bool {
        self.requests == 0
    }

    /// 不计分的失败合计：鉴权 + 参数 + 上下文超长。
    fn excluded_failures(&self) -> u64 {
        self.auth
            .saturating_add(self.param)
            .saturating_add(self.context_overflow)
    }

    /// 进评分分母的请求数。分母为 0 时这条模型「没有有效样本」，排序排到最后。
    fn scored_requests(&self) -> u64 {
        self.requests.saturating_sub(self.excluded_failures())
    }

    /// 成功率。没有有效样本时返回 0.0，调用方要先用 `scored_requests()` 判断。
    fn success_rate(&self) -> f64 {
        let denominator = self.scored_requests();
        if denominator == 0 {
            return 0.0;
        }
        self.success as f64 / denominator as f64
    }
}

/// 统计键：供应商 + 模型名。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct ModelHealthKey {
    provider_key: String,
    model_name: String,
}

/// 一个小时桶。
#[derive(Debug, Clone)]
struct ModelHealthBucket {
    hour_index: i64,
    /// 累计计数。
    counters: ModelHealthCounters,
    /// 已经刷进库的累计水位。
    flushed: ModelHealthCounters,
}

/// 一个模型的桶队列，按小时递增排，最多 24 格。
#[derive(Debug, Clone, Default)]
struct ModelHealthEntry {
    buckets: std::collections::VecDeque<ModelHealthBucket>,
}

/// 待刷盘的一行。
#[derive(Debug, Clone)]
struct ModelHealthFlushRow {
    hour_index: i64,
    key: ModelHealthKey,
    /// 这次要写进去的增量。
    delta: ModelHealthCounters,
    /// 收集那一刻的累计值；回写水位时用来确认桶还是同一个状态。
    snapshot: ModelHealthCounters,
}

struct ModelHealthRegistry {
    entries: std::collections::HashMap<ModelHealthKey, ModelHealthEntry>,
    /// 已经超出 24 小时窗口、但还没刷进库的桶。留在窗口外不参与查询，只等刷盘。
    retired: Vec<(ModelHealthKey, ModelHealthBucket)>,
    last_flush_at: i64,
    flush_in_flight: bool,
}

impl ModelHealthRegistry {
    fn new() -> Self {
        ModelHealthRegistry {
            entries: std::collections::HashMap::new(),
            retired: Vec::new(),
            last_flush_at: 0,
            flush_in_flight: false,
        }
    }
}

/// 进程级单例：统计的是「这个进程里所有请求」，本来就不该按 AppState 实例分开。
/// 测试只需按唯一 key 造数据并调用 `model_health_clear_for_test()`，不需要跨模块加锁。
static MODEL_HEALTH_REGISTRY: std::sync::LazyLock<Mutex<ModelHealthRegistry>> =
    std::sync::LazyLock::new(|| Mutex::new(ModelHealthRegistry::new()));

/// 当前 UTC 小时序号。判据统一用它，桶的归属与过期都按它算。
fn model_health_hour_index(dt: time::OffsetDateTime) -> i64 {
    dt.unix_timestamp().div_euclid(3600)
}

fn model_health_with_registry<T>(operation: impl FnOnce(&mut ModelHealthRegistry) -> T) -> T {
    let mut guard = MODEL_HEALTH_REGISTRY
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    operation(&mut guard)
}

/// 把已经滚出 24 小时窗口的桶搬到 `retired`，等刷盘。
fn model_health_retire_expired(
    registry: &mut ModelHealthRegistry,
    key: &ModelHealthKey,
    hour_index: i64,
) {
    let oldest_allowed = hour_index - (MODEL_HEALTH_WINDOW_HOURS - 1);
    let mut expired = Vec::new();
    if let Some(entry) = registry.entries.get_mut(key) {
        while let Some(front) = entry.buckets.front() {
            if front.hour_index >= oldest_allowed {
                break;
            }
            if let Some(bucket) = entry.buckets.pop_front() {
                expired.push(bucket);
            }
        }
    }
    for bucket in expired {
        registry.retired.push((key.clone(), bucket));
    }
}

/// 取 current 小时的桶，没有就建一个。
fn model_health_bucket_mut<'a>(
    registry: &'a mut ModelHealthRegistry,
    key: &ModelHealthKey,
    hour_index: i64,
) -> &'a mut ModelHealthBucket {
    let entry = registry.entries.entry(key.clone()).or_default();
    if let Some(position) = entry
        .buckets
        .iter()
        .position(|bucket| bucket.hour_index == hour_index)
    {
        return &mut entry.buckets[position];
    }
    entry.buckets.push_back(ModelHealthBucket {
        hour_index,
        counters: ModelHealthCounters::default(),
        flushed: ModelHealthCounters::default(),
    });
    entry
        .buckets
        .back_mut()
        .expect("刚 push_back 过，队尾一定存在")
}

fn model_health_record_success(provider_key: &str, model_name: &str) {
    let key = ModelHealthKey {
        provider_key: provider_key.trim().to_string(),
        model_name: model_name.trim().to_string(),
    };
    if key.provider_key.is_empty() || key.model_name.is_empty() {
        return;
    }
    let hour_index = model_health_hour_index(now_utc());
    model_health_with_registry(|registry| {
        model_health_retire_expired(registry, &key, hour_index);
        model_health_bucket_mut(registry, &key, hour_index)
            .counters
            .add_success();
    });
}

fn model_health_record_failure(provider_key: &str, model_name: &str, err: &str) {
    let key = ModelHealthKey {
        provider_key: provider_key.trim().to_string(),
        model_name: model_name.trim().to_string(),
    };
    if key.provider_key.is_empty() || key.model_name.is_empty() {
        return;
    }
    let kind = classify_model_failure_kind(err);
    let hour_index = model_health_hour_index(now_utc());
    model_health_with_registry(|registry| {
        model_health_retire_expired(registry, &key, hour_index);
        model_health_bucket_mut(registry, &key, hour_index)
            .counters
            .add_failure(kind);
    });
    // 原始错误文本必须留在日志里：分类规则靠它才改得动。
    runtime_log_debug(format!(
        "[模型健康度] 记录 供应商={} 模型={} 类别={} 原文={err}",
        key.provider_key,
        key.model_name,
        kind.as_str()
    ));
}

/// 一条排好序的推荐项。
#[derive(Debug, Clone)]
struct ModelHealthRanking {
    provider_key: String,
    model_name: String,
    counters: ModelHealthCounters,
}

impl ModelHealthRanking {
    fn scored_requests(&self) -> u64 {
        self.counters.scored_requests()
    }

    fn success_rate(&self) -> f64 {
        self.counters.success_rate()
    }
}

/// 排序：成功率降序、请求次数降序，再按供应商 / 模型名定序保证结果稳定。
fn sort_model_health_rankings(rankings: &mut [ModelHealthRanking]) {
    rankings.sort_by(|left, right| {
        // 没有有效样本的排最后：它们不是「差」，是「没数据」。
        let left_has_sample = left.scored_requests() > 0;
        let right_has_sample = right.scored_requests() > 0;
        right_has_sample
            .cmp(&left_has_sample)
            .then_with(|| {
                right
                    .success_rate()
                    .partial_cmp(&left.success_rate())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| right.counters.requests.cmp(&left.counters.requests))
            .then_with(|| left.provider_key.cmp(&right.provider_key))
            .then_with(|| left.model_name.cmp(&right.model_name))
    });
}

/// 24 小时窗口快照。窗口内一个模型都没有时返回空列表，由调用方决定要不要查 7 天。
fn model_health_snapshot_24h() -> Vec<ModelHealthRanking> {
    let current_hour = model_health_hour_index(now_utc());
    let oldest_allowed = current_hour - (MODEL_HEALTH_WINDOW_HOURS - 1);
    let mut rankings = model_health_with_registry(|registry| {
        registry
            .entries
            .iter()
            .filter_map(|(key, entry)| {
                let mut counters = ModelHealthCounters::default();
                for bucket in &entry.buckets {
                    if bucket.hour_index >= oldest_allowed {
                        counters.saturating_add_assign(&bucket.counters);
                    }
                }
                if counters.is_empty() {
                    return None;
                }
                Some(ModelHealthRanking {
                    provider_key: key.provider_key.clone(),
                    model_name: key.model_name.clone(),
                    counters,
                })
            })
            .collect::<Vec<_>>()
    });
    sort_model_health_rankings(&mut rankings);
    rankings
}

/// 收集这一轮要刷进库的增量。没有增量时返回空。
fn model_health_collect_flush_rows() -> Vec<ModelHealthFlushRow> {
    let current_hour = model_health_hour_index(now_utc());
    let retention_floor = current_hour - MODEL_HEALTH_RETENTION_HOURS;
    model_health_with_registry(|registry| {
        let mut rows = Vec::new();
        for (key, entry) in registry.entries.iter() {
            for bucket in &entry.buckets {
                let delta = bucket.counters.saturating_sub(&bucket.flushed);
                if delta.is_empty() {
                    continue;
                }
                rows.push(ModelHealthFlushRow {
                    hour_index: bucket.hour_index,
                    key: key.clone(),
                    delta,
                    snapshot: bucket.counters,
                });
            }
        }
        // 过期但还没刷的桶也要刷，否则 7 天兜底会缺最后一截。
        for (key, bucket) in registry.retired.iter() {
            let delta = bucket.counters.saturating_sub(&bucket.flushed);
            if delta.is_empty() || bucket.hour_index < retention_floor {
                continue;
            }
            rows.push(ModelHealthFlushRow {
                hour_index: bucket.hour_index,
                key: key.clone(),
                delta,
                snapshot: bucket.counters,
            });
        }
        rows
    })
}

/// 刷盘成功后回写水位。只把「累计值仍是收集那一刻」的桶推进水位——
/// 期间又来了新请求的桶要留到下一轮再刷。
fn model_health_commit_flushed(rows: &[ModelHealthFlushRow]) {
    if rows.is_empty() {
        return;
    }
    model_health_with_registry(|registry| {
        let oldest_retain = model_health_hour_index(now_utc())
            - (MODEL_HEALTH_WINDOW_HOURS - 1)
            - MODEL_HEALTH_RETENTION_HOURS;
        for row in rows {
            if let Some(entry) = registry.entries.get_mut(&row.key) {
                if let Some(bucket) = entry
                    .buckets
                    .iter_mut()
                    .find(|bucket| bucket.hour_index == row.hour_index)
                {
                    if bucket.counters == row.snapshot {
                        bucket.flushed = row.snapshot;
                    }
                }
            }
            if let Some((_, bucket)) = registry
                .retired
                .iter_mut()
                .find(|(key, bucket)| {
                    key == &row.key && bucket.hour_index == row.hour_index
                })
            {
                if bucket.counters == row.snapshot {
                    bucket.flushed = row.snapshot;
                }
            }
        }
        // 7 天之外的过期桶连兜底都够不着了，直接丢。
        registry
            .retired
            .retain(|(_, bucket)| bucket.hour_index >= oldest_retain);
    });
}

/// 把内存里的增量刷进库。失败只记 warn：统计是旁路，不许影响请求。
fn model_health_flush_now(state: &AppState) {
    let rows = model_health_collect_flush_rows();
    if rows.is_empty() {
        model_health_with_registry(|registry| {
            registry.flush_in_flight = false;
        });
        return;
    }
    let stored = (|| -> Result<(), String> {
        for row in &rows {
            message_store::model_health_bucket_upsert(
                &state.data_path,
                row.hour_index,
                &row.key.provider_key,
                &row.key.model_name,
                &model_health_counters_to_store_fields(&row.delta),
            )?;
        }
        Ok(())
    })();
    match stored {
        Ok(()) => {
            model_health_commit_flushed(&rows);
            runtime_log_debug(format!("[模型健康度] 落盘 完成 行数={}", rows.len()));
        }
        Err(err) => runtime_log_warn(format!(
            "[模型健康度] 落盘 失败 行数={} 错误={err}",
            rows.len()
        )),
    }
    model_health_with_registry(|registry| {
        registry.flush_in_flight = false;
        registry.last_flush_at = now_utc().unix_timestamp();
    });
}

/// 请求结束后拍一下：距上次刷盘够久就起一个后台任务刷一次。
/// 请求路径只碰内存，落盘一律在后台跑。
fn model_health_maybe_schedule_flush(state: &AppState) {
    let now_seconds = now_utc().unix_timestamp();
    let should_start = model_health_with_registry(|registry| {
        if registry.flush_in_flight {
            return false;
        }
        if now_seconds - registry.last_flush_at < MODEL_HEALTH_FLUSH_INTERVAL_SECONDS {
            return false;
        }
        registry.flush_in_flight = true;
        true
    });
    if !should_start {
        return;
    }
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        model_health_flush_now(&state);
    });
}

/// 内存计数 → 落盘列。顺序与 `MODEL_HEALTH_STORE_FIELD_COUNT` 的注释一致。
fn model_health_counters_to_store_fields(
    counters: &ModelHealthCounters,
) -> [u64; message_store::MODEL_HEALTH_STORE_FIELD_COUNT] {
    [
        counters.requests,
        counters.success,
        counters.auth,
        counters.param,
        counters.context_overflow,
        counters.rate_limit,
        counters.network,
        counters.timeout,
        counters.other,
    ]
}

/// 落盘列 → 内存计数。
fn model_health_counters_from_store_fields(
    fields: &[u64; message_store::MODEL_HEALTH_STORE_FIELD_COUNT],
) -> ModelHealthCounters {
    ModelHealthCounters {
        requests: fields[0],
        success: fields[1],
        auth: fields[2],
        param: fields[3],
        context_overflow: fields[4],
        rate_limit: fields[5],
        network: fields[6],
        timeout: fields[7],
        other: fields[8],
    }
}

/// 7 天兜底快照：24 小时窗口全空时才查它。
fn model_health_snapshot_7d(state: &AppState) -> Result<Vec<ModelHealthRanking>, String> {
    let since_hour = model_health_hour_index(now_utc()) - MODEL_HEALTH_RETENTION_HOURS;
    let rows = message_store::model_health_bucket_totals(&state.data_path, since_hour)?;
    let mut rankings = rows
        .into_iter()
        .filter_map(|row| {
            let counters = model_health_counters_from_store_fields(&row.counters);
            if counters.is_empty() {
                return None;
            }
            Some(ModelHealthRanking {
                provider_key: row.provider_key,
                model_name: row.model_name,
                counters,
            })
        })
        .collect::<Vec<_>>();
    sort_model_health_rankings(&mut rankings);
    Ok(rankings)
}

#[cfg(test)]
mod model_health_registry_tests {
    use super::*;

    /// 每条测试用自己独有的键，互不干扰——注册表是进程级的，
    /// 用唯一键隔离比加一把全局锁更省事，也不会把并发测试拖成串行。
    fn test_key(label: &str) -> ModelHealthKey {
        ModelHealthKey {
            provider_key: format!("provider-test-{label}"),
            model_name: format!("model-test-{label}"),
        }
    }

    fn find_row(key: &ModelHealthKey) -> Option<ModelHealthRanking> {
        model_health_snapshot_24h()
            .into_iter()
            .find(|row| row.provider_key == key.provider_key && row.model_name == key.model_name)
    }

    /// 一次成功记成功 +1、次数 +1；失败按类别分别计数。
    #[test]
    fn record_should_count_success_and_failure_by_kind() {
        let key = test_key("count");
        model_health_record_success(&key.provider_key, &key.model_name);
        model_health_record_failure(&key.provider_key, &key.model_name, "401 Unauthorized");
        model_health_record_failure(&key.provider_key, &key.model_name, "429 rate limit exceeded");

        let row = find_row(&key).expect("24 小时窗口里应该能看到这条模型");
        assert_eq!(row.counters.requests, 3);
        assert_eq!(row.counters.success, 1);
        assert_eq!(row.counters.auth, 1);
        assert_eq!(row.counters.rate_limit, 1);
        // 鉴权不进分母：3 次请求里 1 次是配置错，有效样本 2 次、成功 1 次。
        assert_eq!(row.counters.scored_requests(), 2);
        assert!((row.success_rate() - 0.5).abs() < f64::EPSILON);
    }

    /// 24 小时窗口外的桶整格丢弃，不进快照。
    #[test]
    fn buckets_outside_window_should_be_dropped() {
        let key = test_key("window");
        let current_hour = model_health_hour_index(now_utc());
        model_health_with_registry(|registry| {
            let stale = model_health_bucket_mut(registry, &key, current_hour - 25);
            stale.counters.add_success();
            stale.counters.add_success();
            let fresh = model_health_bucket_mut(registry, &key, current_hour);
            fresh.counters.add_success();
        });

        let row = find_row(&key).expect("当前小时有记录");
        assert_eq!(row.counters.success, 1, "25 小时前的两次成功必须被丢掉");
        assert_eq!(row.counters.requests, 1);

        // 再写一次当前小时，过期的桶会被搬到 retired 等刷盘，但不会回到窗口里。
        model_health_record_success(&key.provider_key, &key.model_name);
        let row = find_row(&key).expect("当前小时还有记录");
        assert_eq!(row.counters.requests, 2);
    }

    /// 鉴权 / 参数 / 上下文超长不进评分分母。
    #[test]
    fn config_failures_should_not_enter_score() {
        let key = test_key("exclude");
        model_health_record_success(&key.provider_key, &key.model_name);
        model_health_record_failure(&key.provider_key, &key.model_name, "400 invalid request");
        model_health_record_failure(
            &key.provider_key,
            &key.model_name,
            "context_length_exceeded: too many tokens",
        );

        let row = find_row(&key).expect("窗口里应该有记录");
        assert_eq!(row.counters.requests, 3);
        assert_eq!(row.counters.excluded_failures(), 2);
        assert_eq!(row.counters.scored_requests(), 1);
        assert!(
            (row.success_rate() - 1.0).abs() < f64::EPSILON,
            "配置错不该把成功率拖下来"
        );
    }

    /// 排序：成功率降序，没有有效样本的排最后。
    #[test]
    fn snapshot_should_sort_by_success_rate() {
        let best = test_key("sort-best");
        let worse = test_key("sort-worse");
        let blank = test_key("sort-blank");
        for _ in 0..2 {
            model_health_record_success(&best.provider_key, &best.model_name);
        }
        model_health_record_success(&worse.provider_key, &worse.model_name);
        model_health_record_failure(&worse.provider_key, &worse.model_name, "connection reset");
        // 只有配置错：没有有效样本。
        model_health_record_failure(&blank.provider_key, &blank.model_name, "401 Unauthorized");

        let snapshot = model_health_snapshot_24h();
        let position = |key: &ModelHealthKey| {
            snapshot
                .iter()
                .position(|row| {
                    row.provider_key == key.provider_key && row.model_name == key.model_name
                })
                .expect("三个键都该在快照里")
        };
        assert!(position(&best) < position(&worse), "成功率高的排前面");
        assert!(
            position(&worse) < position(&blank),
            "没有有效样本的排最后，不是排最前"
        );
    }
}

#[cfg(test)]
mod model_health_classify_tests {
    use super::*;

    /// 七类各一条：分类表顺序错了这里会立刻红。
    #[test]
    fn classify_model_failure_kind_should_cover_every_kind() {
        assert_eq!(
            classify_model_failure_kind("请求失败：401 Unauthorized"),
            ModelFailureKind::Auth
        );
        assert_eq!(
            classify_model_failure_kind("HTTP 400 invalid request: missing field"),
            ModelFailureKind::Param
        );
        assert_eq!(
            classify_model_failure_kind("400 context_length_exceeded: maximum context length 128000"),
            ModelFailureKind::ContextOverflow
        );
        assert_eq!(
            classify_model_failure_kind("429 rate limit exceeded"),
            ModelFailureKind::RateLimit
        );
        assert_eq!(
            classify_model_failure_kind("connection reset by peer"),
            ModelFailureKind::Network
        );
        assert_eq!(
            classify_model_failure_kind("request timed out after 60s"),
            ModelFailureKind::Timeout
        );
        assert_eq!(
            classify_model_failure_kind("something totally unexpected"),
            ModelFailureKind::Other
        );
    }

    /// 分类表顺序的三条硬约束，写死防回退。
    #[test]
    fn classify_order_should_keep_overflow_ahead_of_param() {
        // 上下文超长常常同时带 400 与 invalid request，必须归到溢出而不是参数。
        assert_eq!(
            classify_model_failure_kind("400 invalid request: context length exceeded"),
            ModelFailureKind::ContextOverflow
        );
        // 401 的正文里可能带 invalid request，必须归鉴权。
        assert_eq!(
            classify_model_failure_kind("401 invalid request: invalid api key"),
            ModelFailureKind::Auth
        );
        // 429 的正文里也可能带 invalid request，必须归限流。
        assert_eq!(
            classify_model_failure_kind("429 invalid request: too many requests"),
            ModelFailureKind::RateLimit
        );
    }

    /// 只有鉴权 / 参数 / 上下文超长不进评分分母。
    #[test]
    fn only_config_failures_should_be_excluded_from_score() {
        assert!(!ModelFailureKind::Auth.counts_toward_score());
        assert!(!ModelFailureKind::Param.counts_toward_score());
        assert!(!ModelFailureKind::ContextOverflow.counts_toward_score());
        assert!(ModelFailureKind::RateLimit.counts_toward_score());
        assert!(ModelFailureKind::Network.counts_toward_score());
        assert!(ModelFailureKind::Timeout.counts_toward_score());
        assert!(ModelFailureKind::Other.counts_toward_score());
    }
}
